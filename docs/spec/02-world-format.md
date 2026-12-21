# Spec 02 -- World Format and Storage

**Status**: Draft
**Date**: 2026-03-03
**Addendum**: `_audit-2026-04-18.md` — falling blocks is now a pure free
function (`falling_blocks.rs`) gated at 5 Hz per player, radius 16 blocks.
**Depends on**: ADR-001, ADR-002, Platform Overview

> **AS-BUILT (audit 2026-10-04).** The shipped world format differs from the production design below: chunks are a **flat `u16` array** (`chunk.rs`, no palette compression), saved one file per non-empty chunk under `worlds/<folder>/chunks/` plus a bincode `world.dat` (`save.rs`). There are **no region files and no CRC-32C**. The built Y range is **0..95 (`MAX_CHUNK_Y = 5`, six 16-block sections; `World::set_block` ignores `y < 0`)**, not -64..383. `WorldSave` has **52 fields** (`save.rs`; append-only invariant). Treat §2, §3.1, §4 and the integrity paragraphs as design targets, not description.

---

## 0. Scope

This specification defines how Axe'n'Stax represents, stores, generates, and manages
voxel world data. It covers the block registry, chunk binary format, world dimensions,
region-based disk I/O, world generation pipeline, lighting system, chunk lifecycle,
persistence strategy, and world metadata.

The target audience is engine implementors. Every byte layout, algorithm, and data
structure is specified precisely enough to write code against without guessing.

---

## 1. Block Registry

### 1.1 Namespaced Identifiers

Every block type has a unique **namespaced string ID** of the form:

```
namespace:path
```

Examples:

```
genesis:air
genesis:stone
genesis:oak_log
genesis:redstone_lamp
myplugin:rainbow_brick
```

Rules:
- `namespace` and `path` are lowercase ASCII `[a-z0-9_]`.
- Maximum combined length: 255 bytes (including the colon).
- The `genesis` namespace is reserved for built-in blocks.
- Plugin namespaces are derived from the plugin manifest name.

Namespaced IDs are the **canonical** identity of a block type. They are used in
configuration files, world generation templates, commands, and plugin APIs.

### 1.2 Numeric Block IDs

At runtime, each namespaced ID is assigned a **numeric block ID** for compact storage.

- **Type**: `u16` (0..65535).
- **Rationale**: 65536 block types is sufficient for any practical game. Minecraft
  survives with roughly ~900 block states mapped into a palette; even with aggressive
  modding, exceeding 65k distinct *types* is unrealistic. `u16` halves per-block memory
  compared to `u32` and is critical for chunk compactness.
- **ID 0** is permanently reserved for `genesis:air`.
- IDs 1..1023 are reserved for built-in `genesis:*` blocks.
- IDs 1024..65535 are available for plugins, assigned at world load time.

**As-built id ranges (2026-10-24; 373 to 385 added since).** The shipped engine mints its built-in ids by
appending to one registry (`BlockRegistry::new`, `game/engine/src/block.rs`); a minted id
is never renumbered or reused, because a saved chunk stores the bare `u16`. Today:

| Range | What |
|---|---|
| `0` | `genesis:air` |
| `1..=282` | Terrain, wood families, workstations, economy blocks, electricity (`electricity:*`), signals and sensors |
| `283..=319` | F1 shaped blocks (`STONE_SLAB` 283, `STONE_STAIRS` 284, `OAK_FENCE_GATE` 285, `OAK_TRAPDOOR` 286, `GLASS_PANE` 287, `IRON_BARS` 288, `OAK_DOOR` 289, `COBBLESTONE_WALL` 290, sign, frame), Spec 49 explosives, pistons, saplings, snow layer, pet bed, water wheel, wind turbine (`WINDMILL` 318 / `WINDMILL_TURNING` 319; the Windmill before 2026-12) |
| `320..=372` | **Building variants** (53 ids): the slab, stairs, door, trapdoor, fence gate and wall of every wood and stone that did not have one. Generated from one table (`game/engine/src/building_variants.rs`); see Spec 05 §1.4 |
| `373..=380` | Living world blocks (Feast Table 373 to Site Board 379) and the hand Lantern 380 |
| `381..=384` | **Held for the Tier 3 branch** (Hearth 381, Sawmill 382, Stone Mill 383, Bloomery 384), registered as plain stone-looking stand-ins (`genesis:reserved_381` to `_384`) so 385 can follow; `block::is_reserved` keeps them out of the creative list, the pick, the recipes and a joiner's edits (refused as malformed). Replaced by the real blocks when the branches merge |
| `385` | `COBBLED_DEEPSLATE` (pt1124): what mining pure deepslate drops. Drawn with the cobblestone layer darkened by the shader (`mesh::DARK_FLAG`, Spec 03), because the 512-layer atlas is full |
| `386`, `387` | `GATE_ARCH` and `SIGNAL_LAMP` (Tier 3 S12a, layout revision 15) |
| `388` | `GAS_WORKS` (Tier 3 S8a, layout revision 16): the Works block of the Air rung, existing atlas layers (iron-block sides, furnace top, cobblestone bottom) |
| `389` | `WORK_STONE` (Tier 3 S9-1, `genesis:cornerstone`, shown as the Cornerstone): a Great Work's Foundation Stone; solid, pickaxe, hardness 2.0, drops itself; keyed by its cell (`works::is_work_keyed`); 4 cobblestone round a Blueprint Paper (`crafting::WORK_STONE_PATTERN`); existing layers (Architect Plaque top, stone sides, cobblestone bottom) |
| `390` | `WORK_KEYSTONE` (Tier 3 S9-1, `genesis:keystone`): set in a Work's sockets; solid, pickaxe, hardness 2.0, drops itself; keyed by its cell; 4 cobblestone, any dye and a diamond, amethyst or copper ingot (`crafting::WORK_KEYSTONE_PATTERN`, `KEYSTONE_CORES`); sandstone layers |
| `391` | `WORK_PLAQUE` (Tier 3 S9-1, `genesis:work_plaque`): written by the authority when a Work is raised; solid, keyed by its cell, drops nothing and is never an item (`works::never_an_item`); the Architect Plaque's layers |
| `392` | `RIBBON` (Tier 3 S9-1, `genesis:ribbon`): a thanks hung by the authority; not solid, transparent (drawn as a cross like bunting), drops nothing, never an item, not keyed (a keg takes it); the red banner layer |

The variants table is **append-only**: a variant's id is its position, so a new material
is a new row at the END of the table (new ids after 372), and a new shape for a family is
a new entry at the end of that family's shape list only if the ids it shifts are all
unminted. The six variants that predate the table keep their original ids. The world
generator places none of these 53 ids (the v2 worldgen golden pins it); a world holds one
only if a player crafted, `/give`n or imported it.

An id the running build does not know reads back as AIR (`BlockRegistry::get` falls back
to id 0), and a later save writes the hole back. Introducing ids therefore bumps the save
footer version, so builds that lack them refuse the world (§8.4, "Forward compatibility").

The mapping from namespaced ID to numeric ID is stored in the **Block ID Table** within
the world metadata (Section 9). This table is written on every save and read on every
load, so the numeric IDs can be reassigned if plugins change between sessions.

### 1.3 Block Properties (Static)

Each registered block type carries a fixed property record:

```rust
#[repr(C)]
struct BlockProperties {
    /// Namespaced string ID (index into string table).
    name_id: u32,

    /// Bit flags for boolean properties.
    flags: BlockFlags,

    /// Light emitted by this block (0..15).
    light_emission: u8,

    /// Light absorbed when light passes through (0..15, 15 = fully opaque).
    light_absorption: u8,

    /// Hardness for mining calculations (0 = instant break, u16::MAX = unbreakable).
    hardness: u16,

    /// Tool type required for efficient harvesting (enum index).
    preferred_tool: ToolType,

    /// Blast resistance for explosions.
    blast_resistance: u16,

    /// Walk speed multiplier when on top of this block (fixed-point 8.8, 256 = 1.0x).
    walk_speed_modifier: u16,

    /// Sound group for step/place/break sounds (index into sound table).
    sound_group: u16,

    /// Render model (enum: full_cube, cross, slab, stairs, fluid, custom, etc).
    render_model: RenderModel,
}

bitflags! {
    struct BlockFlags: u32 {
        const SOLID           = 1 << 0;   // Has collision geometry
        const TRANSPARENT     = 1 << 1;   // Allows light and visibility through
        const FLUID           = 1 << 2;   // Water, lava, etc. -- uses fluid simulation
        const HARVESTABLE     = 1 << 3;   // Can be broken and drops items
        const GRAVITY         = 1 << 4;   // Falls like sand/gravel
        const FLAMMABLE       = 1 << 5;   // Can catch fire
        const REPLACEABLE     = 1 << 6;   // Tall grass, flowers -- overwritten on place
        const TICKS_RANDOMLY  = 1 << 7;   // Receives random tick (crop growth, decay)
        const BLOCKS_MOVEMENT = 1 << 8;   // Blocks entity movement even if not solid
        const WATERLOGGABLE   = 1 << 9;   // Can coexist with water
        const CONNECTS_REDSTONE = 1 << 10; // Participates in signal network
        const HAS_BLOCK_ENTITY  = 1 << 11; // Associated data beyond state (chests, signs)
    }
}
```

Block properties are **immutable** after registration. They are loaded once at startup
from block definition files (TOML or plugin API) and indexed by numeric ID for O(1) lookup.

**Support (pt1124, 2026-11-25).** A few blocks are *attached*: they need a neighbour to hold them and
drop as their item when it goes. The table is `BlockRegistry::attachment(id, meta)`, one row per block:

| Block | Needs |
|---|---|
| Torch (23), placed against a face | the solid block it was placed against (meta: state 0b11, aux 0b101, facing = the direction of that block; `support::torch_meta`, stamped by `placement_meta`) |
| Torch (23), no face recorded (meta not that mark: every torch placed before pt1124 review 11, a structure's, a `/we` write's, one put against a non-solid block) | any solid neighbour, on any of the six sides |
| Lantern (380), standing | the cell below solid |
| Lantern (380), hanging (state bit 0) | the cell above solid, or a lantern (a lantern hangs under a lantern) |
| Ladder (261), placed on a wall (playtest 2026-12-01) | the solid block it was placed on: the torch's mark (state 0b11, aux 0b101) with facing = the direction of that wall, always North, South, West or East (`support::ladder_meta`, stamped by `placement_meta`; read by `support::ladder_wall_dir`). The panel is drawn against that wall (`mesh::ladder_box`) |
| Ladder (261), no wall recorded (meta not that mark, or a mark facing up or down: world-gen and structure ladders, every ladder from before) | nothing: it stands on its own, drawn as the old panel on the cell's north side |

Everything else stands on its own (paper lanterns are solid cubes; signs, rails, levers, buttons,
crops and flowers are not in the table yet). *Solid* is `BlockDef.solid`, so glass, leaves, slabs, fences,
walls and fence posts all hold. The rule runs in one place, `support::tick_support` (which judges each cell by its real meta, so a ladder with no recorded wall is never a candidate): every block change
outside world-gen passes `World::set_block`, which logs the cell (at most `MAX_SUPPORT_LOG` 8192 between
passes, runtime only; past that the change marks its 16-cube section instead, and a pass that has drained the
cell log below `MAX_CELLS_PER_PASS` rescans up to `MAX_SECTIONS_PER_PASS` (4) such sections, each with a one-cell
ring round it, so no change is lost, review 9); the pass checks each logged cell and its six neighbours, decides every drop against
the world as it stood at the start of the pass, then sets each to AIR (meta 0, not player-placed), takes its
light out and returns the block's mining drop. A cleared cell is logged in turn, so a chain falls one link per
pass. A neighbour in a column the world holds nothing of counts as holding (unknown is never a reason to drop).
The pass runs beside the falling blocks (every 4th tick) on the side that owns the world: a standalone client,
a lending host's server, a dedicated server; the server sends each AIR change and spawns the item in its ECS,
and a joined client discards its own log. A lantern placed on a block's side
face is stamped standing: with nothing below it, it drops on the first pass. **Saving and loading** (0.2.42, review 3
items 6 and 7; replaces review 10's settle-at-save): the log is runtime-only and **no save settles it or keeps it**
(no save-layout change). A save between two passes writes the links still hanging. **A load queues each
player-placed torch and lantern in a section it brings in from a save for one support check** (`World::note_loaded_for_support`
into `support_rechecks`, checked by `support::tick_support` in the room the cell log leaves, each cell itself; called by
every chunk load into the authority's world: `save::load_chunk_dir` for a folder load, autosave recovery, a Keep restore
and a dedicated server's load, `world_archive` for an archive/cloud/web load; and `World::restore_column` for a section
back from the evicted store, where a Keep load can put a column straight back). So a Save and Quit mid-collapse keeps
its hanging links, and after the reload they fall, one link a pass, each as one item (an item on the ground is not
saved, so the one that fell before the save is lost with the session as any dropped item is). **Placed only:** the
placed bit (which every player placement sets and the save keeps) picks them; world-gen torches carry none and are
never queued, because some bundled village plans hang a torch in mid-air with nothing beside it (the town hall's four,
a multi-room cabin's one; the legacy village house's wall torch, workshop floor torch and the brigand hideout's four
palisade-corner torches do stand on blocks world-gen put beside them; world-gen places no lanterns). A first cut
(rescanning whole loaded sections) would have dropped those plan torches at the first load of any saved village
column. A pushed chunk is a joined client's, which runs no support pass. So a player's torch already floating in an
old saved world falls at its next load; a world-gen one stays until something beside it changes. **Light on other machines** (review 12): a joined client relights a received change
when the old or new block gives light, or the two let different amounts of light through (§6.2.2 has the exact rule)
(`lighting::relight_received_change`; the second since playtest 2026-12-01, §6.2.2) and redraws the sections round it; a
lending host does the same for a joiner's edit and queues the sections round a dropped torch for redraw. Before,
any torch another player broke (not only a support drop) left its light on a joined client.

**Two-cell blocks (playtest 2026-12-01, P3).** A door and a bed stand in two cells of the same block id; the meta
byte says which half a cell is, and ONE companion rule (`two_cell::companion`) finds the other half for every
seat's break arm, the server's joiner break (`HostedServer::clear_pair`), the Commons / guest / plot preflight
of the other half and a refused edit's send-back:

| Block | Halves | Meta |
|---|---|---|
| Door (`block_shape::is_door`) | bottom, top (the cell above) | facing = the wall it closes on; state bit 1 = top half; state bit 0 open; aux bit 0 hinge (`block_shape`) |
| Bed (15) | FOOT (the clicked cell), HEAD (one cell toward the facing) | facing = N/S/W/E, the direction from foot to head (the way the player looked); state bit 0 (0b0000_1000) = FOOT, clear = HEAD (`bed::part`, `bed::foot_meta`, `bed::head_meta`) |
| Bed (15), facing Down or Up (meta 0: every bed placed before 2026-12-01, and every BED written without meta: worldedit, a Plan build, a village) | one cell, a **single** bed | none: it keeps the old full-cube look and works as a bed; nothing is migrated (no save change) |

The other half must be the matching one (a door: any door with the other top bit; a bed: a bed with the same
facing and the other part); a half with no matching companion (a lone bed half a blast left, a stamped door) breaks
alone and drops its own item. Breaking either half of a pair removes both and yields what the broken half yields
(one door, one bed); the companion is cleared with its meta and placed bit and drops nothing. A bed cell's meta is
written only by its placement: the authority refuses any edit of a bed cell to a bed (a second bed onto a half, a
re-facing), since re-facing one half would leave two lone halves that each drop a bed (S11b G3a, Spec 05 §6.4). Plans
(`CapturedCell` carries no meta), worldedit and schematics copy no meta, so a bed (like a door's facing) comes
out of them as single beds, one bed item per cell. A bed half is a 9/16-tall mattress box for collision and
render (`BlockShape::Bed`), a single bed a full cube; BED is `transparent: true` like every shaped solid, so its
neighbours keep their faces.

### 1.4 Block States

Beyond the static type, individual block instances can have **state**. Block state is
encoded as a small integer that packs multiple orthogonal fields.

Each block type declares its state schema at registration:

```rust
struct BlockStateSchema {
    /// Total number of distinct states for this block type.
    state_count: u16,

    /// Ordered list of state fields.
    fields: Vec<StateField>,
}

struct StateField {
    name: &'static str,        // e.g. "facing", "open", "waterlogged"
    variant_count: u8,         // Number of possible values (2..=16)
}
```

The state is packed into a **`u16` state index**. The combined `(block_type_id: u16,
state_index: u16)` forms a 32-bit **block state ID**:

```
Block State ID (u32):
  [15..0]  block_type_id  (u16)
  [31..16] state_index    (u16)
```

This gives us up to 65536 distinct states *per block type*, which is more than enough.
Most blocks have 0 additional state (state_index = 0).

Example: `genesis:oak_log` has states for axis (`x`, `y`, `z`) and stripped (`true`,
`false`):
- axis: 3 variants
- stripped: 2 variants
- Total: 6 states, stored as state_index 0..5.

Encoding order is defined by the field list, packed densely:

```
state_index = stripped * 3 + axis
```

The **global block state ID** is what actually gets stored in chunk data. The palette
(Section 2) maps palette indices to these 32-bit block state IDs.

> **⚠ Implementation status (2026-06-16): block state is the destination, NOT yet built.**
> The engine currently stores a **bare `BlockId` (u16) per cell** (`chunk.rs`
> `blocks: [BlockId; CHUNK_VOLUME]`) — there is no `state_index`, no `BlockStateSchema`,
> no parallel state array. Logs render axis-agnostically as a workaround (no stored axis).
> This `(type, state)` system is the **gate** for orientation-bearing building blocks —
> doors, trapdoors, stairs, **slabs (incl. vertical, #27)**, fence gates, walls, panes —
> which is why the 2026-06-16 building-detail-blocks pass (#30) shipped only the
> **foundation-free** blocks (`LADDER` 261, climbable; `CARPET` 262, decorative — both
> non-solid, rendered via the `mesh.rs` small-cube path, needing no per-block state) and
> deferred the rest to the block-shape foundation goal. Full finding +
> phasing: `docs/foundations/2026-06-16-building-detail-blocks.md`. Pairs with the
> matching gaps in collision (binary `solid` only) and meshing (greedy cube + single
> small-cube fallback, no sub-cube geometry).

### 1.5 Block Entities

Some blocks need more data than a state index can hold (e.g., chest inventories, sign
text, command block scripts). These blocks set the `HAS_BLOCK_ENTITY` flag.

Block entity data is stored **outside** the chunk's block array, in a
`HashMap<LocalBlockPos, BlockEntityData>` per chunk. `LocalBlockPos` is a packed
`(u8, u8, u8)` for the position within the chunk.

```rust
struct BlockEntityData {
    /// Type discriminant (matches block type).
    kind: u16,

    /// Opaque serialized payload. Each block entity type defines its own schema.
    data: Vec<u8>,
}
```

Block entities are serialized with the chunk but are NOT part of the palette-compressed
block array. This keeps the hot path (block lookups) fast and cache-friendly.

> **Implemented block-entity set (engine):** the engine stores block entities in a
> world-level `block_entities: AHashMap<(i32,i32,i32), BlockEntityData>` (an enum, not the
> opaque `kind`/`data` blob above — same effect, type-safe), each variant persisted as its
> own `Vec<Saved*>` in `WorldSave`. Variants: Campfire, Furnace, Vendor, Hive, Chest, TipJar,
> Auction, LatentPrint, and **Grave** (#47, 2026-06-16 — block id 263; holds a 37-slot (36 bag + the off-hand from 2026-11-15; a 36-slot grave still loads)
> inventory snapshot index-aligned to the dead player's inventory; persisted as
> `WorldSave.graves: Vec<SavedGrave>`, append-only + serde-default). The **`keep_inventory`
> world option** (`WorldMeta.keep_inventory`, serde-default false; `true` for blank-canvas
> worlds) suppresses graves and keeps the inventory on death — runtime-mirrored on `World`
> like `mobs_enabled`. Spec: `docs/foundations/2026-06-15-graves-and-keep-inventory.md`.

> **Spec 48 (Electricity) — meta byte + power persistence (Phase 1 delivered 2026-06-17):**
> two world-format additions, both append-only / serde-default so old saves load clean.
> (1) A **sparse per-block meta byte** — `World.block_meta: AHashMap<(i32,i32,i32), u8>`,
> packed facing (low 3 bits) / state (2 bits) / aux (3 bits) via `meta.rs`; persisted as
> — **AUX carries the WATER depth level 0–7 since 2026-07-04** (0 = source/full; worldgen
> water stays meta-free ⇒ level 0; see Spec 05 §7.2), **and the LAVA flow level 1–3 since
> 2026-11-09; STATE 1 marks falling water or lava** (level 0 but flow, not a source) — and otherwise
> `WorldSave.block_meta: Vec<(i32,i32,i32,u8)>`. Not derivable from the block id (lever
> latch, gate op, powered-rail bit), so it must be saved. (2) A new block-entity variant
> **`BlockEntityData::PowerDevice`** (`PowerDeviceData`: kind, facing, on-latch, charge,
> Steam-Generator fuel `FurnaceData`, gate op), persisted as `WorldSave.power_devices:
> Vec<SavedPowerDevice>`. The transient power flood (`World.power.energised`) is **NOT**
> saved — it's rederived on load by `power::reseed_on_load` (enqueue every device → the next
> `power_tick` recomputes lit cables/lamps). Full design: `docs/foundations/2026-06-17-electricity-power-logic.md`.

> **Log axes (0.11.0).** The existing sparse byte stores 0 for an upright trunk,
> `0xd5` for an east–west beam and `0xd3` for north–south. Only those two exact
> values on logs indicate horizontal timber. The tag keeps ordinary old facing,
> wall-support and fluid bytes upright. A tap and its cooldown preserve a rubber
> beam's axis. Removing the log clears its axis. The same byte travels in the
> chunk push, `BlockChange.meta` and version 3 Plan cells. No new field is needed.

> **F1 block-shape foundation (2026-06-19):** the meta byte above is now also the
> orientation/variant store for **shaped blocks**. `block_shape::shape_of(id)` maps a block
> to its geometry (`FullCube` is the default — the ~280 existing blocks are untouched;
> the full building-detail family — `Slab`, `Stairs`, `FenceGate`, `Trapdoor`, `Door`,
> `Pane`, `Wall`, `Sign`, `ItemFrame`, plus flush `Button`/`Lever`/`PressurePlate` — all
> shipped 2026-06-19). Shaped blocks reuse the existing meta **facing** (3 bits) +
> **state** (2 bits) fields — slab half / vertical-slab side, stair facing + upside-down —
> so there is **no new world-format field**: orientation rides the meta byte already saved
> as `WorldSave.block_meta`. New block ids: `STONE_SLAB` (283), `STONE_STAIRS` (284).
> Collision is per-box (Spec 05 §1.4); rendering emits sub-cuboids (Spec 03). The
> building-detail family (doors/trapdoors/fence-gates/walls/panes/signs/frames) is built
> on top. Spec: `docs/foundations/2026-06-19-block-shape-foundation.md` (finding:
> `docs/foundations/2026-06-16-building-detail-blocks.md`); build:
> `docs/goals/2026-06-19-solo-buildout-wave-2.md`.
>
> **Wave 2c additions (2026-06-19).** The building-detail family landed:
> - **Connecting shapes (`Wall`, `Pane`).** Geometry is derived from a block's **live
>   cardinal neighbours**, NOT stored meta: `World::connection_mask(x,y,z,shape,registry)`
>   returns a 4-bit `block_shape::CONN_*` mask each query, so a wall/pane grows an arm the
>   moment a neighbour is placed and drops it on break — **zero persisted side-state** (no
>   migration, no scheduler). Walls join walls + full-cube solids; panes/bars join panes +
>   full-cube solids. New id `COBBLESTONE_WALL` (290); `GLASS_PANE`/`IRON_BARS` upgraded
>   from the flat v1 sheet to post + arms.
> - **Signal-input shapes.** The existing Electricity power blocks `LEVER` (272) / `BUTTON`
>   (273) / `PRESSURE_PLATE` (274) gained flush F1 shapes (was: chunky near-cubes);
>   pass-through, facing from the clicked face. Power behaviour unchanged; a lever mirrors
>   its on-state into meta state bit 0 so its handle visibly flips.
> - **Block-entity shapes (new world-format fields, append-only).** `OAK_SIGN` (291) and
>   `ITEM_FRAME` (292) carry per-instance state in `BlockEntityData::{Sign,ItemFrame}`,
>   persisted as **`WorldSave.signs` then `WorldSave.item_frames`, appended LAST** in the
>   bincode wire order (positional → append-only invariant) and read last by the tolerant
>   decoder; pre-Wave-2c saves default them empty. Signs hold capped free-form text; frames
>   hold one item + rotation. Both shapes are pass-through.
> - **Creator Gallery exhibits (new world-format field, append-only — Phase 1 delivered 2026-06-19).**
>   An **Exhibit** is a placed, sized 2D art surface — either flush on a wall or a standing
>   Y-axis billboard on a pedestal — carrying `presentation` (`Wall`|`Standing`), an anchor
>   `(x,y,z)`, artist-set `width`/`height`/`yaw`, an `image_ref` (filename), a `label`, and
>   reserved payload fields (`link`/`sku`/`price`, consumed in later phases). Defined in the
>   pure `exhibit` module. Placements persist as **`WorldSave.exhibits: Vec<Exhibit>`, appended
>   LAST** in the bincode wire order (after `rigs`; positional → append-only invariant) and
>   read last via `read_tail(...).unwrap_or_default()`; pre-gallery saves default it empty.
>   They ride `world.dat`, so they travel in `.axeworld` automatically. Exhibit **image bytes**
>   are NOT in the save — they live in `worlds/<name>/exhibits/<image_ref>` on disk (native) and
>   are served same-origin (`/exhibits/<ref>`) for web; `image_ref` is sanitised to a flat
>   filename (keeps the extension; rejects traversal). Packing `exhibits/` images into
>   `.axeworld` is a deferred follow-up (only needed for Phase 3 portability). The live list is
>   `World.exhibits` (mirrors `waypoints`): snapshotted on save, restored on load. Authored
>   in-world via `/exhibit` (Spec 05). Spec: `docs/superpowers/specs/2026-06-19-creator-gallery-showcase-design.md`.

### 1.6 Plugin Extension

Plugins register new block types through the Block Registry API:

```rust
impl BlockRegistry {
    /// Register a new block type. Returns the assigned numeric ID.
    /// Called during the plugin initialization phase, before world load.
    fn register(
        &mut self,
        namespaced_id: &str,
        properties: BlockProperties,
        state_schema: Option<BlockStateSchema>,
    ) -> Result<u16, RegistryError>;
}
```

Constraints:
- Registration is only permitted during the initialization phase.
- Duplicate namespaced IDs are rejected.
- The registry is frozen after initialization. Runtime block creation is not supported
  (it would invalidate every chunk's palette).

---

## 2. Chunk Format

### 2.1 Chunk Dimensions: 16x16x16

Each chunk is a cube of **16 x 16 x 16** blocks = **4096 blocks**.

**Justification**:
- 16-wide matches the platform's texture grid (16x16 default textures, world coordinates
  align cleanly with texture-space).
- 4096 blocks fit entirely in L1 cache when packed (details below).
- 16x16x16 is the sweet spot for meshing: small enough that re-meshing a single chunk
  after a block edit is fast (~0.5ms target), large enough that the per-chunk overhead
  (metadata, palette, pointers) is amortized across meaningful volume.
- 32x32x32 = 32768 blocks would make re-meshing 8x slower per chunk, and dirty-flagging
  granularity would be too coarse.
- Aligns with GPU instancing / indirect draw call batching: one draw call per chunk
  section is standard practice.

A **column** of chunks sharing the same (X, Z) is called a **chunk column**. The number
of chunks in a column depends on world height (Section 3).

### 2.2 Palette-Based Compression

Storing a raw `u32` block state ID per block would cost 4096 * 4 = 16 KiB per chunk.
Most chunks contain only a handful of distinct block states (air + stone + dirt + grass =
4 states in a typical surface chunk). Palette-based compression exploits this:

```
Chunk Block Storage:
  palette:   Vec<u32>          -- maps palette_index -> block_state_id
  bit_width: u8                -- bits per entry (ceil(log2(palette.len())), min 1)
  data:      [u64; N]          -- packed bit array, N = ceil(4096 * bit_width / 64)
```

**Bit width scaling**:

| Palette size | Bits per block | Data array size | Total (approx)  |
|-------------|---------------|-----------------|------------------|
| 1           | 0 (special)   | 0 bytes         | 4 bytes          |
| 2           | 1             | 512 bytes       | 520 bytes        |
| 3..4        | 2             | 1024 bytes      | 1040 bytes       |
| 5..8        | 3             | 1536 bytes      | 1568 bytes       |
| 9..16       | 4             | 2048 bytes      | 2112 bytes       |
| 17..256     | 8             | 4096 bytes      | 4608+ bytes      |
| 257..65536  | 16 (direct)   | 8192 bytes      | 8192 bytes       |

**Special case**: When `palette.len() == 1`, the entire chunk is a single block state.
Store only the palette entry (4 bytes), no data array. This is extremely common (air-only
chunks in the sky, stone-only chunks deep underground).

**Bit packing layout**:
- Entries are packed into `u64` words in little-endian order.
- Entries do NOT span word boundaries. Each `u64` holds `floor(64 / bit_width)` entries,
  with unused high bits set to zero.
- Block at local position `(x, y, z)` has array index `y * 256 + z * 16 + x` (Y-major
  for vertical locality during meshing).

**Rationale for Y-major order**: Meshing iterates layer-by-layer (bottom to top) for
greedy meshing. Y-major order means each horizontal slice is contiguous in memory,
maximizing cache hits during the most performance-critical operation.

### 2.3 Accessing a Block

```rust
fn get_block_state(chunk: &ChunkSection, x: u8, y: u8, z: u8) -> u32 {
    if chunk.palette.len() == 1 {
        return chunk.palette[0];
    }
    let index = (y as usize) * 256 + (z as usize) * 16 + (x as usize);
    let entries_per_word = 64 / chunk.bit_width as usize;
    let word_index = index / entries_per_word;
    let bit_offset = (index % entries_per_word) * chunk.bit_width as usize;
    let mask = (1u64 << chunk.bit_width) - 1;
    let palette_index = ((chunk.data[word_index] >> bit_offset) & mask) as usize;
    chunk.palette[palette_index]
}
```

### 2.4 Light Data

Light is stored in a separate parallel array per chunk section, NOT interleaved with
block data (different access patterns: block data is read during meshing, light data is
read during meshing AND during light propagation updates).

```
Light Storage (per chunk section):
  sky_light:   [u8; 2048]    -- 4 bits per block, packed 2 per byte
  block_light: [u8; 2048]    -- 4 bits per block, packed 2 per byte
```

Total: 4096 bytes per chunk section for lighting.

Packing: block at index `i = y*256 + z*16 + x`.
- Even index: low nibble of `light[i / 2]`.
- Odd index: high nibble of `light[i / 2]`.

Light values range 0..15, matching the 4-bit storage.

### 2.5 Biome Data

Biomes are stored at **4x4x4 resolution** (one biome sample per 4x4x4 block volume),
matching the granularity needed for 3D biome blending.

```
Biome Storage (per chunk section):
  biomes: [u16; 64]    -- 4*4*4 = 64 entries, each a biome registry ID (u16)
```

Total: 128 bytes per chunk section. Negligible compared to block and light data.

If palette compression is desired (most chunks have 1-2 biomes), the same palette scheme
from Section 2.2 can be applied, but the savings are small (128 bytes to ~10 bytes).
Recommended: use palette compression for biomes only in the serialized (on-disk) format,
not in-memory.

### 2.6 Chunk Section In-Memory Layout

```rust
struct ChunkSection {
    /// Y index of this section within the chunk column (-4..=23 for default height).
    y_index: i8,

    /// Palette-compressed block states.
    blocks: PalettedContainer<u32>,

    /// Sky light, 4 bits per block, 2048 bytes.
    sky_light: Box<[u8; 2048]>,

    /// Block light, 4 bits per block, 2048 bytes.
    block_light: Box<[u8; 2048]>,

    /// Biome data at 4x4x4 resolution.
    biomes: [u16; 64],

    /// Block entities in this section.
    block_entities: HashMap<u16, BlockEntityData>,  // key = y<<8 | z<<4 | x

    /// Dirty flag: set when any block is modified, cleared after mesh rebuild + save.
    dirty: bool,

    /// Tick timestamp of last modification (for dirty ordering).
    last_modified_tick: u64,
}

struct ChunkColumn {
    /// Chunk coordinate (world-space, in chunk units).
    cx: i32,
    cz: i32,

    /// Sections indexed by (y_index - Y_MIN_SECTION).
    sections: Vec<Option<Box<ChunkSection>>>,

    /// Heightmap: highest non-air block Y for each (x, z). Used for sky light
    /// and fast surface queries.
    heightmap_motion_blocking: [i16; 256],
    heightmap_world_surface: [i16; 256],

    /// Entity list (non-block entities: mobs, items, etc).
    entities: Vec<EntityId>,

    /// Pending block ticks (scheduled updates).
    pending_ticks: Vec<ScheduledTick>,

    /// Column-level dirty flag.
    dirty: bool,

    /// Current lifecycle state.
    state: ChunkLifecycleState,
}
```

**Memory budget per loaded chunk section** (typical surface chunk, ~8 palette entries):
- PalettedContainer: ~1600 bytes (data) + ~32 bytes (palette) = ~1632 bytes
- Sky light: 2048 bytes
- Block light: 2048 bytes
- Biomes: 128 bytes
- Overhead (HashMap, flags, etc.): ~100 bytes
- **Total: ~6.0 KiB per section**

For a full chunk column (28 sections for 448-block height), most sections above the
surface are `None` (all-air sections are not allocated). A typical column with 10 active
sections costs ~60 KiB.

---

## 3. World Dimensions

### 3.1 Y-Axis Range

**AS-BUILT (2026-10-23, terrain T1).** The engine's world is **Y 0..=255**: 16 sections, `cy`
0..=15 (`world::MAX_CHUNK_Y = 15`, `world::WORLD_HEIGHT = 256`; was 0..=95 / 6 sections). The
height is global, not per world: an old world just gains sky and players can build higher.
**Sea level stays 62** (`biome::SEA_LEVEL`), bedrock is one layer at Y 0, and there is **no
negative Y** (signed-`cy` assumptions in lighting, physics and saves; out of scope). `set_block`
drops writes outside 0..=255. The design below (-64..383, 28 sections) is not built.

What the raise costs an old world — nothing, by construction:

- **Absent sections are never stored, filled, lit, meshed, saved or scanned.** Each generator has
  a maximum height (`BiomeGenerator::max_generated_height`; v2: 95 = `world::V2_WORLD_TOP`) and the
  fill never visits sections above it. World-gen block writes above it are dropped
  (`World::worldgen_top`), so a v2 tree or village piece running off the old roof is clipped there
  exactly as before. Top-down column scans (surface, spawn, fluid / fire source
  registration, `highest_block`) start at `World::column_top_y`, the top of the column's highest
  section that holds a block. The falling-block pass reads only sections whose counter says they
  hold a block that falls (Spec 05 §7.2).
- **Sky light.** The initial sky pass covers Y 0..=`World::light_top`: the top of the column's
  highest live section, never below 95 — so a v2 column gets exactly the six lit sections it always
  did and only a column built higher pays for more. An absent section reads as open sky
  (`sky_light_at` = 15). A section a write conjures *above* a column's existing sections outside
  world-gen starts as open sky (`Chunk::new_open_sky`), so a torch or glass placed in the air above
  the terrain is not in a dark box (a non-opaque block runs no sky pass); every other new section
  starts dark, as before. Known gap (for terrain above 95, lane T2): an absent section of one
  column does not seed sky light sideways into a neighbour's overhang beside it.
- **Multiplayer.** A pushed column is 16 chunks (`chunk_push::CHUNK_WINDOW_PACKETS` scaled to 176 so
  as many columns are in flight as before; the empty ones are a few bytes). A joiner leaves a pushed
  all-air chunk's section absent rather than storing it empty (and drops its old mesh).

- **Minimum Y**: -64 (block coordinate)
- **Maximum Y**: 383 (block coordinate)
- **Total height**: 448 blocks = **28 chunk sections** (each 16 blocks tall)
- **Section Y indices**: -4 to +23 (28 sections)

**Rationale**: 448 blocks provides ample underground depth (64 blocks, 4 sections) for
caves, ores, and bedrock layers, plus 384 blocks of above-ground height for mountains,
tall builds, and sky islands. This is slightly larger than Minecraft's 384-block range
and evenly divisible by 16.

### 3.2 Horizontal Extent

- **Coordinate type**: `i32` for both X and Z, measured in blocks.
- **Theoretical range**: -2,147,483,648 to +2,147,483,647 on each axis.
- **Practical world border**: configurable per world, default +/- 30,000,000 blocks
  (60 million blocks diameter = 3,750,000 chunks per axis).

Chunk coordinates are derived by arithmetic right shift: `chunk_x = block_x >> 4`.

Region coordinates (Section 4): `region_x = chunk_x >> 5` (each region = 32x32 chunks).

### 3.3 Coordinate Systems

```
Block coordinates:   (x: i32, y: i32, z: i32)       -- global, Y up
Chunk coordinates:   (cx: i32, cy: i8, cz: i32)     -- cy is the section Y index
Column coordinates:  (cx: i32, cz: i32)              -- identifies a full column
Region coordinates:  (rx: i32, rz: i32)              -- groups of 32x32 columns
Local coordinates:   (lx: u8, ly: u8, lz: u8)       -- 0..15 within a section
```

Conversion:

```
cx = x >> 4          (arithmetic shift, works correctly for negative values)
lx = x & 0xF        (bitwise AND)
cy = (y + 64) >> 4 - 4   (offset to account for Y_MIN = -64)
```

### 3.4 Coordinate Diagram

```
Y = 383 ┌─────────────────────┐  Section index +23
        │   Sky / build limit  │
        │                     │
Y = 256 ├─────────────────────┤  Section index +16
        │   Upper mountains    │
        │                     │
Y = 128 ├─────────────────────┤  Section index +8
        │   Surface / terrain  │
        │                     │
Y =   0 ├─────────────────────┤  Section index  0  (sea level ~Y=62)
        │   Underground        │
        │                     │
Y = -64 └─────────────────────┘  Section index -4
```

---

## 4. Region Storage

### 4.1 Region Dimensions

A region groups **32 x 32 chunk columns** = **1024 columns** for batch I/O.

Region file name format: `r.{rx}.{rz}.gbr` (Axe'n'Stax Region).

Example: `r.0.0.gbr`, `r.-1.3.gbr`.

### 4.2 Region File Format

The region file uses a fixed-size header followed by variable-length compressed chunk
payloads. This design supports O(1) random access to any chunk within the region.

```
Region File Layout:
  ┌──────────────────────────────────────┐
  │  File Header (16 bytes)              │
  ├──────────────────────────────────────┤
  │  Chunk Offset Table (1024 * 8 bytes) │   = 8192 bytes
  ├──────────────────────────────────────┤
  │  Chunk Timestamp Table (1024*4 bytes)│   = 4096 bytes
  ├──────────────────────────────────────┤
  │  Chunk Data Payloads (variable)      │
  │  ...                                 │
  └──────────────────────────────────────┘
```

**File Header** (16 bytes):

```
Offset  Size  Field
0       4     Magic number: 0x47425246 ("GBRF" in ASCII)
4       2     Format version (u16, starting at 1)
6       2     Compression method (u16): 0=none, 1=zstd, 2=lz4
8       4     Region X coordinate (i32, little-endian)
12      4     Region Z coordinate (i32, little-endian)
```

**Chunk Offset Table** (8192 bytes):
- 1024 entries, 8 bytes each.
- Entry for chunk at local (lx, lz) where lx, lz in 0..31:
  `table_index = lz * 32 + lx`.

```
Offset  Size  Field
0       4     Payload offset in file (u32, in units of 4096-byte sectors)
4       3     Payload length in bytes (u24, little-endian)
7       1     Compression override (u8): 0 = use file default, 1..N = per-chunk override
```

A payload offset of 0 means the chunk has never been saved (not generated or empty).

**Chunk Timestamp Table** (4096 bytes):
- 1024 entries, 4 bytes each.
- Each entry is a Unix timestamp (u32, seconds since epoch) of last save.

**Payload sector alignment**: Payloads are aligned to 4096-byte sectors. This aligns
with filesystem and SSD page boundaries, enabling efficient direct I/O. Wasted bytes
within the last sector of each payload are zero-padded.

### 4.3 Chunk Payload Format

Each chunk column is serialized as a single payload:

```
Chunk Payload:
  ┌────────────────────────────────────┐
  │ Payload Header (8 bytes)           │
  ├────────────────────────────────────┤
  │ Compressed Data (variable)         │
  └────────────────────────────────────┘

Payload Header:
  Offset  Size  Field
  0       4     Uncompressed length (u32)
  4       4     CRC-32C of uncompressed data
```

The compressed data, once decompressed, contains the full serialized ChunkColumn.

> **Implementation note (current engine — 2026-06-08).** The alpha engine uses a
> simpler per-sub-chunk byte format (`Chunk::wire_bytes` / `from_wire_bytes`, renamed from `as_bytes` / `from_bytes` in Tier 3 S3; a chunk FILE is `chunk_record`: these bytes, then, only when the chunk has a free cell, its 512-byte free mask, 9,216 bytes in all, and a reader accepts 8,192, 8,704 and 9,216) ahead of the
> rkyv ChunkColumn above: the `CHUNK_VOLUME` block IDs as little-endian `u16`
> (8192 bytes) **followed by the per-voxel "player-placed" mask** — 4096 bits =
> `PLACED_MASK_BYTES` (512 bytes) of little-endian `u64` words (Spec 6 §2.2
> anti-farming). Light is not persisted (recomputed on load). `from_bytes` is
> **length-tolerant**: a legacy 8192-byte blob (no mask) decodes as all-natural,
> preserving the append-only save invariant; any other length is rejected rather
> than truncated. When the rkyv ChunkColumn lands, the placed mask becomes a
> field on it.

### 4.4 Serialization Format

**Primary format**: `rkyv` (zero-copy deserialization).

**Rationale**:
- **Zero-copy read path**: When loading a chunk from disk, `rkyv` allows accessing the
  deserialized structures directly from the memory-mapped / read buffer without a full
  parse-and-copy step. This is critical for fast chunk streaming.
- **Speed**: rkyv is 10-50x faster than bincode/serde for deserialization in benchmarks.
- **Deterministic layout**: rkyv produces identical bytes for identical input, important
  for checksums and deduplication.

**Fallback format**: `bincode` via serde, used for:
- World metadata (Section 9) where zero-copy is not critical.
- Network serialization (chunks sent to clients).
- Debug / human-inspection tooling (with a `--json` conversion flag).

Format version is stored in the region file header. Deserializers check the version and
dispatch to the appropriate reader.

### 4.5 Compression

**Primary algorithm**: **zstd** at level 3.

**Rationale**:
- zstd level 3 offers an excellent compression-ratio-to-speed balance for real-time game
  data. Typical voxel chunk compression ratios: 5:1 to 20:1.
- Decompression is faster than lz4 at equivalent ratios for our data patterns (palette
  data is highly compressible).
- zstd dictionaries can be pre-trained on typical world data for even better ratios on
  small payloads.

**Alternative**: **lz4** for hot-path scenarios where decompression speed is more
important than ratio (e.g., chunk data sent over the network to clients with limited CPU).
The compression method byte in the offset table allows per-chunk override.

Benchmark targets:
- Compression: < 1ms per chunk column on a single core.
- Decompression: < 0.3ms per chunk column.
- Compressed size of typical surface column: < 8 KiB.

### 4.6 Storage Backends

The region I/O layer abstracts behind a `StorageBackend` trait:

```rust
#[async_trait]
trait StorageBackend: Send + Sync {
    /// Read a chunk column from storage.
    async fn load_chunk(&self, cx: i32, cz: i32) -> Result<Option<Vec<u8>>>;

    /// Write a chunk column to storage.
    async fn save_chunk(&self, cx: i32, cz: i32, data: &[u8]) -> Result<()>;

    /// Atomically snapshot the entire world to a new location.
    async fn snapshot(&self, dest: &str) -> Result<SnapshotHandle>;

    /// List all chunk coordinates that exist in storage.
    async fn list_chunks(&self) -> Result<Vec<(i32, i32)>>;

    /// Flush all pending writes.
    async fn flush(&self) -> Result<()>;
}
```

**Implementations**:

| Backend | Use case | Details |
|---------|----------|---------|
| `FilesystemBackend` | Personal tier, self-hosted | Region files on local disk. Standard `open`/`pread`/`pwrite` with `O_DIRECT` where supported. |
| `S3Backend` | Production tier (cloud) | Region files stored as S3 objects. Chunk reads use range requests. Writes are batched and uploaded on flush. |
| `MemoryBackend` | Testing, ephemeral worlds | In-memory `HashMap`. |

For the `S3Backend`, the region file is the natural unit of S3 object storage. Reading a
single chunk within a region uses an HTTP Range request against the appropriate sector
offset. Write-behind caching ensures that multiple chunk saves within the same region are
coalesced into a single S3 PUT.

---

## 5. World Generation

### 5.1 Pipeline Architecture

World generation is a deterministic, multi-stage pipeline. Each stage operates on a
**generation context** containing the world seed and chunk coordinates. Stages are
executed in strict order, but independent chunks can be generated in parallel.

```
Pipeline stages (executed per chunk column):

  ┌─────────────┐
  │  1. Shape    │  Density field / height map generation
  └──────┬──────┘
         v
  ┌─────────────┐
  │  2. Biome   │  Biome assignment (climate + continental + erosion noise)
  └──────┬──────┘
         v
  ┌─────────────┐
  │  3. Surface  │  Surface decoration (grass, sand, snow based on biome)
  └──────┬──────┘
         v
  ┌─────────────┐
  │  4. Carve   │  Caves, ravines, overhangs
  └──────┬──────┘
         v
  ┌─────────────┐
  │  5. Feature  │  Ores, trees, flowers, boulders, small structures
  └──────┬──────┘
         v
  ┌─────────────┐
  │  6. Struct   │  Large structures (villages, temples, strongholds)
  └──────┬──────┘
         v
  ┌─────────────┐
  │  7. Light    │  Initial sky light propagation
  └──────┬──────┘
         v
  ┌─────────────┐
  │  8. Finalize │  Heightmap calculation, validation
  └──────┘
```

### 5.2 Seed and Determinism

- **World seed**: `u64`, set at world creation. Derived from user input string via
  SipHash, or randomly generated.
- All noise functions and RNG instances are seeded deterministically from the world seed
  combined with the chunk coordinates. This means generating chunk (10, 20) always
  produces the exact same result regardless of what other chunks exist.
- **Per-stage salt**: Each pipeline stage adds a unique salt to prevent noise correlation
  between stages.

```rust
fn stage_seed(world_seed: u64, stage_salt: u64, cx: i32, cz: i32) -> u64 {
    let mut hasher = SipHasher::new();
    hasher.write_u64(world_seed);
    hasher.write_u64(stage_salt);
    hasher.write_i32(cx);
    hasher.write_i32(cz);
    hasher.finish()
}
```

**As built (2026-10-06, gap-audit T2-9 + Phase B0) — `WORLDGEN_VERSION` and the worldgen
fingerprint.** The shipped seed is a `u32` (`WorldMeta.seed`; text seeds hash via FNV-1a,
`save::seed_from_text`). A multiplayer joiner regenerates the host's untouched terrain locally
from the seed plus the world flags in `JoinAcceptPacket.world_rules` (Spec 04 v65), so generator
output is a wire contract. `world::WORLDGEN_VERSION` (currently **2**) names the generator code.
**Bump it whenever generation output for a given seed + flags changes** — anything reached from
`World::generate_column`: terrain shape, biomes, caves, ore, trees, vegetation, villages,
hideouts, ravines, mineshafts, or the flat / water / Workshop-void presets.

What host and joiner actually exchange (`JoinAccept.worldgen_version` /
`JoinRequest.worldgen_version`, still a `u32`) is `world::worldgen_fingerprint()`: the first four
bytes of SHA-256 over `WORLDGEN_VERSION` and the content hash of the bundled plan registry villages
are built from (`PlanRegistry::bundled().content_hash()` — every entry's parsed `PlanData` via
bincode plus its category, in registry order; parsed content, so a CRLF checkout hashes the same).
So a bundled-plan edit changes the fingerprint with no version bump. 0 maps to 1, because a peer
that sent no value decodes as 0 and must read as a mismatch. On a mismatch the joiner gets a toast
("Some terrain may look different until you update") and the host flags the player
(`ServerPlayer::worldgen_mismatch`) so a later pass can push real chunks instead.

**Generation output is frozen per generator (rule, 2026-11-09).** Since §7.5.1 a client save
no longer stores explored-but-untouched land, so every existing world regenerates it from its
pinned generator at each load: from now on any change to generation OUTPUT (bundled plans,
decorations, loot, side-table seeding) ships as a new generator version kept alongside the old
ones, never as an edit to an existing one (a version bump alone does not keep old worlds' output).

**Generation is a pure function of (seed, world flags, fingerprint)** (Phase B0, 2026-10-06):
independent of the order columns are generated in and of platform float maths. The rules that
keep it so (break one and joiners desync silently):

- **Deepslate variants bake a constant.** `base_rock_at` picks the deepslate visual variant with
  `biome::WORLDGEN_RESERVE_RICHNESS = 0.75` (what single-player always baked), never the live
  Reserve richness. *Bug fixed:* the client used to copy `reserve.richness` into
  `BiomeGenerator` every tick while `GameServer.biome_gen` kept 0.5, so the same seed baked
  different deepslate block ids on the host client, the server and a joiner. Richness-driven
  visuals move to render time when the reward layer lands (`game_loop.rs` BRIDGE;
  `docs/foundations/2026-05-17-deepslate-reserve.md`).
- **Decoration passes write only inside the column being generated, and read neighbour columns
  only through pure functions of `biome_gen`** — `tree_at_column_cell`, `terrain_block_at`,
  `village_gen::village_site` — never `World::get_block` on a column that may not exist yet (it
  reads AIR). *Bug fixed:* papyrus checked `is_water` on the neighbour cell, which at a column edge
  is another column, so reeds depended on generation order; it now asks `terrain_block_at`.
- **Structure gates use sites, not generated state.** The Brigand Hideout village-distance gate
  (no hideout within 128 blocks of a village) asks `village_gen::village_site_within`, built on the
  same `village_site` (cell roll, biome gate, sea-level gate) villages are placed from. *Bug fixed:*
  it read `World::village_anchors`, which only fills as village columns generate, so a hideout
  appeared or not depending on whether the nearby village's columns had generated first.
- **Villages sample `PlanRegistry::bundled()`** (immutable, parsed once per process), never
  `World::plan_registry`, which also holds runtime additions (`/importschem`; `add` bypasses the
  licence filter and replaces a same-named bundled plan). A test world (`World::new()`) therefore
  generates the same plan-built villages as production.
- **No platform transcendental functions.** Layout trig (village and hideout rings, ravine
  projection and wobble) is the pure-Rust `libm` crate (`sinf` / `cosf` / `sincosf`): platform
  libms (glibc, Android bionic, macOS, the WASM build) may differ by an ULP, enough to flip a
  `.round()`ed cell. Squares are `t * t`, not `powi`. Everything else is IEEE-exact
  (`+ - * / sqrt floor round`, int↔float casts). The `noise` crate's OpenSimplex uses only those
  plus `t.powi(4)`, which both LLVM's lowering and compiler-rt's `__powidf2` compute as `(t²)²` —
  not patched, noted as the one unpinned dependency-internal.
- **No hash-map iteration order reaches a block write.** The per-column village anchor set is a
  `BTreeMap`; the hideout's `AHashMap` village snapshot is gone.

The golden test `test_integration/worldgen_golden.rs` covers two column sets: terrain (seed
`20261006`: caves, ore, trees, vegetation across two biomes, plus flat grass, flat water and the
Workshop void) and structures (seed `2042`: village V, a hideout H that places, and a hideout
candidate R 108 blocks from V that the gate must reject). Each set is generated in row-major,
reversed and scattered column order into fresh `World`s and compared cell by cell (block id +
meta) plus every side table generation writes (`block_meta`, `block_entities` incl. chest loot,
`architect_plaques`, `procgen_plaque_sources`, `brigand_hideouts`, `village_anchors`). The golden
hash (blocks + meta of every set, plus structure side-table positions) is pinned together with
the bundled-plans hash: if only the plans changed the test says "update GOLDEN_PLANS and GOLDEN,
no version bump"; if the output changed with the same plans it says "bump WORLDGEN_VERSION". The
B0 order test failed on version-1 code with 183 cells differing (hideout R placed when its columns
generated before V's).

**Tier 3 S6a moved the hash with no version bump, once.** S6a's rule that a plaque's row and
generated flag go when its block goes (Tier 3 build plan, S6 decision 4) also runs on generation
writes. In the structure set one house of village V writes oak planks over another house's plaque
at (299, 65, -234), so that row no longer stays behind at a plank cell. Every generated block is
the same: with the rule switched off the test returns the old hash. The fingerprint guards the
blocks a joiner generates, so it does not change. The rule runs only in a world that keeps (not in
a joined client's world), so in that rare overlap a joiner's Village Bell can still list the
covered house, as both sides did before S6a.

| Worldgen version | Date | Change |
|---|---|---|
| 1 | 2026-10-06 | Baseline: output as of protocol v65. |
| 2 | 2026-10-06 | Phase B0 purity: deepslate baked at fixed richness 0.75 (server-generated worlds used 0.5); hideout village gate from pure village sites (some hideouts near villages no longer place); papyrus water check pure; villages always from the bundled plans; `libm` trig in village / hideout / ravine layouts (a few cells may shift). Wire value becomes `worldgen_fingerprint()`. |
| 3 | 2026-10-23 | **A separate generator, not a bump of v2** (`biome::Generator::V3`, "dramatic terrain", `docs/foundations/2026-10-23-terrain-overhaul.md`). Shape, surface and biome labels landed 2026-10-24 (§5.3.8); its caves are v2's flooded noise caves and its decoration v2's passes, **permanently** (v3 was frozen as shipped 2026-10-24 at `V3_REVISION` 1; the v3 golden pins it). **v2 is frozen**: old worlds keep it forever, byte-identical (the v2 golden). |
| 4 | 2026-10-24 | **`biome::Generator::V4` = v3 + the dry caves of design §7** (§5.3.8), revision 0 (`biome::V4_REVISION`). **Unfrozen and unreleased**: it is not stamped on new worlds (`NEW_WORLD_GENERATOR` is still 3), and v4 will also take the v3 trees and spawn (§9–§10) before it ships; any change to v4 output bumps `V4_REVISION` and regenerates the v4 golden (`test_integration/worldgen_v4_golden.rs`). Its fingerprint folds `V4_REVISION` and differs from v2's and v3's. The selector is already a `u32` in `WorldMeta`, `WorldSave` and the join handshake, so no protocol or save-format bump. |
| 4 (rev 1) | 2026-12-11 | v4 only: the sea-floor seal (§5.3.9). Ravines and mineshafts leave a cell that holds or touches water as the fill made it, so no dry pocket opens under the sea or a river bed. `V4_REVISION` 1, v4 golden re-pinned; v2 and v3 unchanged. |
| 4 (rev 2) | 2026-12-11 | v4 only: the trees and structures of design §9 and §10 (§5.3.10). Jittered-grid trees with groves and clearings, no tree within 36 blocks of a village; village and hideout sites must pass a flatness test, and every building stands on a levelled pad; hideout posts stand on their own ground. `V4_REVISION` 2, v4 golden re-pinned; v2 and v3 unchanged. |
| 4 (rev 3) | 2026-12-11 | v4 only: the seal covers every mineshaft write (§5.3.9). The walkway, the posts and beams and the loot chest with its record leave a cell the seal keeps as it was, as the hollowing already did (a post could fill a kept cell after the hollowing spared it). `V4_REVISION` 3. The v4 golden's hash did not move (its patch holds no shaft write that meets water, as at revision 1; reproduced before and after), and `worldgen_v3::seal_tests::mineshaft_fittings_keep_the_seal_in_v4` pins the change where it shows; v2 and v3 unchanged. |
| 4 (stamped) | 2026-12-11 | **v4 is stamped on every new world** (`NEW_WORLD_GENERATOR` 4) and **frozen as shipped at `V4_REVISION` 3**: like v2 and v3 its output never changes again (the v4 golden pins it); a later terrain change is a new generator. Worlds made before keep v3 (or v2) for ever. |

**Per-world generator (2026-10-23, terrain T1).** A world records the generator that made it and
keeps it forever, so its unvisited terrain is generated by the same code as its visited terrain —
no seams, and the v2 golden above never moves. `WorldMeta.worldgen_version: u32` (serde default
**2**) and `WorldSave.worldgen_version: Option<u32>` (appended last; `None` = a save written
before it = 2; field 55, so older builds refuse the new saves), the latter so a torn meta's rebuild
(`save::recovered_meta`) keeps it. Every new world is stamped `biome::NEW_WORLD_GENERATOR` (4 since 2026-12-11; 3 before):
the menu's Create, a dedicated server's first run, the Workshop (void, so moot). Exceptions: an
experience arena with a fixed `arena_seed` (Hash Dash, Satori Rush, the scavenger hunt) is stamped
2, so its map stays the one it was tuned on; a folder with no `world_meta.json` takes the generator
`world.dat` recorded, else it is legacy (2); a
`TestHost` stays seed-42 v2 (opt in with `TestConfig.generator`). **A version this build does not
have refuses the world at load** — `save::read_world_meta` (so `peek_world_meta`, `load_world` and
the lobby), `world_archive::unpack_world` (web / cloud / `.axeworld`) and a joiner's `JoinAccept`
(`remote_client::join_generator_refusal`) — never a fall-back to another generator.

**A newer build's world is read-only in the lobby (review S1).** A meta that parses but names a
generator this build lacks must never be overwritten or copied under placeholder defaults (seed 42,
v2, no PoP secret). So `save::meta_write_blocked` refuses any `save_world_meta` over it;
`fork_world` reads its source with the strict `peek_world_meta` (an unreadable or unrunnable source
is refused, not forked from `load_world_meta`'s defaults); and `save::world_open_refusal` — the one
lobby gate — reports it, so the card's Play, Host, Edit, Fork and Stash all stop with the reason
(`menu::handle_card_action`). The card keeps the world's real info and is labelled "needs a newer
version", not "(world info damaged)". Tests: a rename, a Stash toggle and a fork of a
`worldgen_version: 4` world leave `world_meta.json` byte-identical and create no fork.

`BiomeGenerator::new(seed, generator)` carries the selector, so every `&BiomeGenerator` consumer
(terrain height, biome, caves, structures, spawn, snowfall, mob scatter) dispatches inside it, and
`World::generate_column` dispatches its fill and decoration stages on it. The game state builds it
in `GameState::apply_world_seed` (every world entry, joined sessions too); a `GameServer` rebuilds
it from the world meta in `load_meta_rules` (both initial loads). `World::generator` mirrors it for
saves.

**Fingerprint rule.** `world::worldgen_fingerprint_for(generator)` folds the generator's version
(v2: `WORLDGEN_VERSION` = 2) with the bundled-plans hash, so **v2's wire value is exactly the
pre-v95 value** (pinned by `v3_fingerprint_hashes_its_revision_and_v2_is_unchanged`) and v3's
differs (a v2 and a v3 world never agree by accident). **v3 carries its own output revision,
`biome::V3_REVISION` = 1, matching the v3 golden's `V3_GOLDEN_REVISION` by test. **v3 is frozen as
shipped (2026-10-24)**: like v2, its output never changes again, because worlds created with it would
otherwise get seams where newly generated chunks meet old ones. Any later terrain change (the dry caves
of the design's §7, the v3 trees and spawn of §9–§10) is a NEW generator with its own selector value and
golden, not a revision bump. Revision 0 (pre-release builds whose v3 was the v2 bridge) stays told apart. It is hashed in as `(V3_REVISION << 8) | 3` (`world::v3_output_version`; unchanged value
at revision 0), so a build with different v3 output reads as a fingerprint mismatch and its joiner
is pushed real chunks instead of being trusted to regenerate seam-free terrain. v2 keeps its own
counter, `WORLDGEN_VERSION`, and its golden. `NEW_WORLD_GENERATOR` is 4 (v4, frozen at
`V4_REVISION` 3 the same way, its revision hashed in as `(V4_REVISION << 8) | 4`).
`worldgen_fingerprint()` is v2's. Protocol v95 (Spec 04): `JoinAccept` carries `generator` and the
host's fingerprint *for that generator*; `JoinRequest.worldgen_version` stays the joiner's v2
fingerprint (it announces before it knows the world) and `generator_fingerprints` lists its
fingerprint for every later generator. The host compares the joiner's value for its world's
generator (`hosted_server::joiner_worldgen_fingerprint`); one the joiner didn't announce is a
mismatch (pushed real chunks). The v2 golden hashes Y 0..=95 (the v2 generator's whole height) and
`v2_writes_nothing_above_the_old_roof` pins that no v2 section exists above `cy` 5.

### 5.3 Stage Details

#### 5.3.1 Shape (Density / Height)

Generates the 3D terrain shape using layered noise:

- **Continental noise** (very low frequency): Determines landmass vs ocean.
- **Erosion noise** (low frequency): Determines terrain roughness.
- **Terrain height noise** (medium frequency): Base height variation.
- **3D density noise** (high frequency): Overhangs, floating islands, cave systems.

The density function outputs a value per block position. Blocks with density > threshold
become solid (initially `genesis:stone`). The threshold varies with Y to produce a
natural surface.

Noise implementation: **OpenSimplex2** via the `noise` crate. Octave-based fractal noise
(typically 4-6 octaves for terrain shape).

Performance target: < 2ms per chunk column for shape generation on a single core.

#### 5.3.1a Deepslate Replacement

After the shape stage produces stone, a deepslate-replacement pass converts stone to **pure deepslate** below a configurable threshold `Y_dp` (the deepslate horizon). Deepslate is mechanically a stronger stone variant with its own hardness profile and one critical property: it is the only block type eligible to host **Satori veins** (Spec 5 §3.8, Spec 6 §2.2c).

**Replacement rule:**

```
for each stone block at (x, y, z):
    if y < (Y_dp - transition_depth):
        # Below the transition zone: pure deepslate
        block <- PURE_DEEPSLATE
    else if y < Y_dp:
        # Transition zone: probabilistic mix, weighted toward deepslate with depth
        p = (Y_dp - y) / transition_depth   # 0.0 at Y_dp, 1.0 at floor of zone
        h = position_hash(seed, x, y, z)
        if h_to_unit_float(h) < p:
            block <- PURE_DEEPSLATE
        # else stay STONE
```

**Default parameters:**

| Parameter | Canonical default (Y=-64..383 spec) | Alpha-engine default (Y=0..96, see Spec 1 §X) | Notes |
|---|---|---|---|
| `Y_dp` | 0 | 30 | Where pure deepslate begins replacing stone. Defaults aligned with sea-level-relative-depth in each world configuration. |
| `transition_depth` | 8 | 8 | Vertical thickness of the stone↔deepslate transition zone. Below `Y_dp - transition_depth` the world is fully deepslate. |

**Ore variants in deepslate:**

When the feature-placement stage (§5.3.5) places an ore block, it checks the surrounding terrain context. If the placement position is in pure deepslate, the **deepslate-tier ore variant** is used:

| Stone-tier ore | Deepslate-tier ore | Notes |
|---|---|---|
| `genesis:coal_ore` | `genesis:deepslate_coal_ore` | Same drop (coal); slightly higher hardness; same tool requirement. |
| `genesis:iron_ore` | `genesis:deepslate_iron_ore` | Same drop (raw iron); same tool requirement. |
| `genesis:diamond_ore` | `genesis:deepslate_diamond_ore` | Same drop (diamond); same tool requirement (iron+ pickaxe). |

Deepslate ore variants are **distinct block types** in the registry (§1.2). They participate in the same anti-X-ray chunk-stream obfuscation as their stone counterparts (Spec 8 §5.2.2).

**Diamond is deepslate-only at the alpha defaults.** The alpha-engine diamond
roll band is `y < 15`, which lies entirely below the fully-deepslate floor
(`Y_dp - transition_depth = 30 - 8 = 22`). So every naturally-generated diamond
is `genesis:deepslate_diamond_ore`; the plain `genesis:diamond_ore` block **does
not generate naturally** (it remains registered for the diamond storage-block
recipe + `mine_drop`). The engine's `ore_at` conditional still handles both
arms defensively, so widening the diamond band above y=22 (or lowering `Y_dp`)
would start producing the plain variant — a deliberate change locked by
`biome::diamond_band_is_all_deepslate_never_plain_diamond_ore` (engine audit
2026-06-04, E: the original "spec mismatch" was the spec under-documenting this,
not a code bug).

**Ore depth bands (alpha engine, `biome::ore_at`):** Diamond/Iron/Coal share
one position hash (different bit-slices); Magnesium takes a different slice
of the same hash. Brimstone, Nitre and Copper each roll their own hash with a
distinct `seed.wrapping_add(N)` offset so they never bias the shared-hash
bands at the same position. Checked in priority order — the first band a
position falls in and rolls under wins:

| Ore | Depth band | Rarity | Deepslate variant? |
|---|---|---|---|
| Diamond | `y < 15` | ~0.4% | Yes (`deepslate_diamond_ore`) — see above, effectively always this variant at alpha defaults |
| Iron | `y < 50` | ~3% | Yes (`deepslate_iron_ore`) |
| Magnesium | `Y_dp..48` (30..48) | ~2% | No — stone-only |
| Brimstone | `Y_dp..48` (30..48) | ~3% | No — stone-only |
| Nitre | `Y_dp..SEA_LEVEL` (30..62) | ~2.8% | No — stone-only |
| **Copper** | `Y_dp..(SEA_LEVEL+8)` (30..70) | ~3% | No — stone-only |
| Coal | anywhere in stone | ~6% | Yes (`deepslate_coal_ore`) |

**Copper Ore** (Wind, Copper & Electricity wave, 2026-09-07, `docs/superpowers/specs/2026-09-07-wind-copper-electricity-wave-design.md` §1) closes the
"Electricity is a Survival dead end" gap: Copper Ore previously had no natural
generation path at all (creative-only placement). Its band sits entirely
above the deepslate threshold (like Magnesium/Brimstone/Nitre), so it has no
deepslate-tier variant and the ore↔substrate invariant holds. Buried Copper
Ore disguises as `genesis:stone` under anti-X-ray (Spec 8 §5.2.2), same as
Coal/Iron/Diamond.

**Gem-vein eligibility:**

Pure deepslate (NOT deepslate-ore variants) is the substrate for Satori veins:

- A block is eligible for vein membership iff its block type is exactly `genesis:pure_deepslate`. Deepslate-coal-ore, deepslate-iron-ore, deepslate-diamond-ore, polished deepslate, etc., are **not eligible**. The block has one identity; ore-bearing deepslate cannot also bear a gem.
- The vein-eligible depth gate is `y <= Y_dp - 21` (gem veins begin 21 blocks below where pure deepslate starts replacing stone). With the canonical-default `Y_dp = 0`, gate is `y <= -21`. With the alpha-default `Y_dp = 30`, gate is `y <= 9`.
- Vein generation algorithm and parameters: Spec 6 §2.2c.

**Why a separate stage:**

The deepslate replacement runs *between* shape (5.3.1) and feature placement (5.3.5) so that ore placement can correctly select the deepslate-tier variant where applicable. Surface decoration (5.3.3) and carving (5.3.4) run after deepslate replacement; caves carved into deepslate expose pure deepslate walls, which is the expected mining surface for the gem-vein mechanic + exposure-decay model (Spec 6 §2.2c.3).

#### 5.3.2 Biome Assignment

Biomes are determined by a multi-parameter lookup:

```
Biome = f(temperature, humidity, continentalness, erosion, depth, weirdness)
```

Each parameter is a separate noise field sampled at 4-block resolution (matching the
biome storage granularity from Section 2.5).

The biome lookup table maps parameter ranges to biome IDs:

```rust
struct BiomeParameters {
    temperature: f32,      // -1.0 (frozen) to 1.0 (hot)
    humidity: f32,         // -1.0 (dry) to 1.0 (wet)
    continentalness: f32,  // -1.0 (ocean) to 1.0 (inland)
    erosion: f32,          // -1.0 (flat) to 1.0 (mountainous)
    depth: f32,            // 0.0 (surface) to 1.0 (deep underground)
    weirdness: f32,        // -1.0 to 1.0 (unusual terrain features)
}
```

Biome selection uses a **nearest-neighbor search** in this 6D parameter space against a
table of registered biome definitions. This naturally produces smooth biome transitions
and allows plugins to inject new biomes by adding entries to the table.

**Alpha implementation (2026-05-27, `BiomeGenerator::biome_at`).** The shipped
classifier is a 2-step reduction of the above (Spec 28a). First a broad
**continentalness** noise (`height_noise` at scale 0.0015) picks the terrain-shape
biomes: `< -0.45` → Ocean, `> 0.45` → Mountains. The mid band is classified by
**climate** — temperature + humidity (OpenSimplex at scale 0.003) fed into the tested
`classify_whittaker` 4×3 grid → the 8 climate biomes. Decoupling Mountains from
temperature (it was previously `temp < -0.3`) is what lets the cold band resolve to
Taiga / Snowy Tundra. Thresholds are playtest-tunable. The full 6D nearest-neighbour
model above remains the destination.

#### 5.3.3 Surface Decoration

Replaces the top N blocks of solid terrain based on biome rules:

- Plains: 1 block grass, 3 blocks dirt, then stone.
- Desert: 4 blocks sand, 2 blocks sandstone, then stone.
- Ocean floor: 2 blocks gravel or sand, then stone.
- Mountains: Bare stone above Y=180, snow above Y=220.

Each biome registers a `SurfaceRule` that describes the replacement pattern.

#### 5.3.4 Carving

Caves and ravines are carved using noise-based worm algorithms:

- **Spaghetti caves**: 3D noise-based tunnels.
- **Cheese caves**: Large open caverns from inverted density noise.
- **Ravines**: 2D path with vertical extent.
- **Aquifers**: Water-filled cave systems below a configurable water table.

Carvers run AFTER surface decoration so they correctly cut through surface blocks.

#### 5.3.5 Feature Placement

Small decorations placed via scatter:

| Feature | Placement strategy |
|---------|-------------------|
| Trees | Biome-specific, surface scatter with spacing jitter |
| Ores | Y-range-limited random scatter, per-ore frequency table |
| Flowers | Surface scatter, biome-specific species |
| Boulders | Rare surface scatter in mountain biomes |
| Vegetation | Seagrass, kelp, lily pads in water biomes |

Features are placed using a deterministic position hash to ensure consistent output.
Features that cross chunk boundaries use a **feature placement region** that extends
1 chunk beyond the current chunk, with deduplication ensuring each feature is placed
exactly once.

**Alpha implementation (2026-05-27, `World::place_trees` + `World::place_vegetation`).**
Trees scatter per biome from `biome_properties(biome).tree_species` with a per-biome
threshold gate. Ground vegetation (`place_vegetation`, runs after trees, keyed by
`veg_hash(wx, wz, seed)`): **tall grass** (~12%) and **berry bushes** (~1%, placed
mature) on GRASS surfaces; **papyrus reeds** (mature, ~35%) on the shoreline cell one
block above sea level when an orthogonal neighbour is water. Single-block plants, so no
cross-chunk clipping. Flower species for dyes (Cornflower/Field Poppy/Buttercup) hook
into this same pass — see `docs/foundations/2026-05-27-flowers-dyes-colour-mixing.md`.

#### 5.3.6 Structure Generation

Large structures (spanning multiple chunks) use a two-phase approach:

1. **Structure start placement**: Deterministic hash check per structure region
   (configurable grid, e.g., one village attempt per 32x32 chunk area). If the hash
   passes the probability check, a structure start is recorded.
2. **Structure piece generation**: When a chunk is generated, it queries for any structure
   starts whose bounding boxes overlap. The structure's piece generator produces the
   blocks for the intersection of the structure and the current chunk.

This allows structures to span arbitrary numbers of chunks without requiring all chunks
to be generated simultaneously.

**Shipped (Spec 19 phase 4):** the first concrete structure generator is `village_gen`
(`game/engine/src/village_gen.rs`). One village per `VILLAGE_GRID = 32`-chunk cell, deterministic
on `hash(world_seed, grid_x, grid_z)`. ~80 % of cells host a village (rejected
20 % keeps the world feeling like it has wilderness between settlements).
Anchor world position is offset within the cell, biome-gated to Plains or
Forest. Each village places 3–6 cobblestone-walled houses with planks
floor/roof + a bed + a ceiling torch + an inward-facing door, plus a cobblestone
well around a water source, plus a Spec 17 lit campfire on a cross-shaped
cobblestone hearth. Generation is column-aware — the partial-build pattern
(`apply_layout_to_column`) writes only the blocks that fall inside the
calling column, so the structure straddles chunk boundaries without a global
pre-pass. The `StructureGenerator` trait below is the destination shape;
`village_gen` doesn't yet implement it (it's hooked directly into
`world::generate_column`) — folding the trait around it is mechanical and
lands when a second structure type joins.

**Bugfix 2026-06-23 — "void columns" / floor full of grid holes.** Symptom:
fresh worlds showed a grid of bottomless gaps ("a block city where the roads
are the void") — drop in and you fall forever and respawn. Root cause: a
`World::set_block` (including AIR carves from structure generation) into a
column that has *not* yet been through `generate_column` does
`chunks.entry(..).or_insert_with(Chunk::new)`, creating an **empty phantom
chunk** at that `cy`. `generate_column` then skipped any `cy` whose chunk
already existed (`contains_key`), so the phantom's `cy` — and, for `cy=0`, the
**unconditional bedrock floor** (`biome_block_at(y==0) == BEDROCK`) — was never
laid. The column rendered as void and had no collision floor. **Correct
approach:** `generate_column` must skip a `cy` only when its existing chunk is
**non-empty** (`chunks.get(..).is_some_and(|c| !c.is_empty())`); an empty
phantom is (re)filled. Real-block structure pre-writes (non-empty) are still
preserved — the surrounding `cy`s fill around them. Defense-in-depth: the
client streamer (`stream_chunks`) self-heals any column marked loaded that
lacks a `y=0` bedrock floor (normal worlds only), and a one-shot
`repair_void_columns_after_load` at the Loading→Playing handoff logs + repairs
any void column within render distance. Invariant test:
`generate_column_refills_empty_phantom_chunk_lays_bedrock`, plus the wide-grid
`generate_column_floors_and_surfaces_every_column`.

```rust
trait StructureGenerator: Send + Sync {
    /// Determine if a structure starts in this region.
    fn try_start(
        &self,
        seed: u64,
        region_x: i32,
        region_z: i32,
    ) -> Option<StructureStart>;

    /// Generate the portion of this structure that falls within the given chunk.
    fn generate_chunk(
        &self,
        start: &StructureStart,
        chunk: &mut ChunkBuildContext,
    );
}
```

#### 5.3.7 Initial Lighting

After all blocks are placed, the initial lighting pass runs:

1. Set sky light to 15 for all air blocks above the heightmap.
2. Propagate sky light downward through transparent blocks.
3. Compute block light from all light-emitting blocks (lava, glowstone, etc.).
4. Run the BFS flood fill (Section 6) for both light types.

Initial lighting is the most expensive generation stage (~40% of total gen time) because
it requires reading neighbor chunk data. It is deferred until all four cardinal neighbor
chunks have completed stages 1-6.

#### 5.3.8 AS-BUILT: terrain generator v3 (2026-10-24)

The as-built v3 generator (`game/engine/src/worldgen_v3/`, design
`docs/foundations/2026-10-23-terrain-overhaul.md`). Selected per world by `biome::Generator::V3`;
**v2 is frozen** for every world that recorded it (§5.2) and none of this code runs for it. The
sections above (5.3.1–5.3.7) describe the aspirational pipeline; this is what v3 does.

**Determinism.** f64 only; only `+ - * /`, `sqrt`, `abs`, `floor`/`ceil`, `min`/`max`, comparisons
(smoothstep is `t²(3 − 2t)`). Two thread-local direct-mapped memos (2D lattice points, keyed by
seed + lattice coords; 3D noise points likewise) are lookup-only and never iterated; a collision
recomputes. Every pure query (`height2d`, `biome_at`, `solid_at`, `surface_y`,
`world::terrain_block_at`) goes through the same functions as the column fill, so they agree
bit-for-bit (`worldgen_v3::tests::pure_block_at_equals_the_column_fill`).

**Climate fields** (`climate.rs`). Hand-summed fBm of one `noise::OpenSimplex` each (lacunarity 2,
gain 0.5, per-octave offsets), scaled to std ≈ 0.35 by a measured per-octave-count constant
(`NORM` = 1.539 / 1.378 / 1.345 / 1.336 for 1–4 octaves) and clamped to [-1, 1]. Seeds are the
world seed + salt (salts 31 001.. so no v2 permutation table is shared).

| field | salt | octaves | base wavelength |
|---|---|---|---|
| C continentalness | 31 001 | 4 | 2048 |
| E erosion | 31 002 | 3 | 1024 |
| W weirdness → PV = 1 − \|3·\|W\| − 2\| | 31 003 | 3 | 512 |
| T temperature | 31 004 | 2 | 1536 |
| H humidity | 31 005 | 2 | 1536 |
| R river | 31 006 | 2 | 768 |
| S escarpment | 31 008 | 2 | 256 |

**Lattice and height** (`lattice.rs`). Every field and the derived height are computed at x, z
multiples of 4 (globally aligned) and bilinearly interpolated between (`Lattice::sample`).
At a lattice point:

- `inland = smoothstep(−0.12, 0.05, C)`;
- `base(C)` knots: −1 → 28, −0.6 → 32, −0.5 → 37, −0.45 → 44, −0.25 → 52, −0.15 → 58,
  −0.08 → 62, −0.02 → 65, 0.2 → 67, 0.6 → 72, 1 → 78;
- `A(E)` knots: −1 → 160, −0.6 → 140, −0.3 → 70, 0 → 28, 0.4 → 9, 1 → 4;
- `shape(PV)` = `PV·√PV` for PV ≥ 0, `0.35·PV` below;
- escarpment `scarp = 44 · clamp01((0.3 − E)/0.5) · smoothstep(−0.008, 0.008, S)` — a cliff line
  along S's zero contour, up to 44 blocks, none on eroded plains (E ≥ 0.3). Added in tuning: smooth
  splines on a 4-block lattice never give §11's 1.5 % of land at slope ≥ 6 (a 2D slope of 6 needs
  a 24-block step between neighbouring lattice points);
- `h = clamp(base(C) + inland · (A(E) · shape(PV) + scarp), 6, 240)`;
- jaggedness `J = inland · (18 · clamp01((−E − 0.2)/0.5) · clamp01(PV) + 2)`;
- rivers: `r = |R|`, `width = 0.06 · clamp01((110 − h)/15)` (full below 95, none above 110);
  where `inland > 0` and `r < width`: `s = smoothstep(0, 1, r/width)`, `h = min(h, lerp(57, h, s))`,
  `J *= s`. The river mask `width − r` is kept for the labels.

`terrain_height` (v3) = `ceil(height2d) − 1`, the top solid y of the 2D height alone.

**3D density** (`density.rs`). Solid where `(h − y) + J · n3 > 0`, `n3` one OpenSimplex 3D
(salt 31 101) at `(x/32, y/24, z/32)`, ×2.6, clamped to [-1, 1], on a 4×8×4 lattice (globally
aligned) trilinearly interpolated. Since `|n3| ≤ 1`, `y < h − J` is solid and `y ≥ h + J` air
without sampling (`density::is_solid`, the one decision both paths make). Nothing is solid above
y 240 (`HEIGHT_CAP`). `BiomeGenerator::surface_y` is the real top solid with the noise
(overhangs, no caves); trees and vegetation root on it.

**Surface rules** (`surface.rs`). Per solid cell, `depth` = solid cells above it up to the first
non-solid one (so a ledge under an overhang gets its own top); `top` = that local surface's y. In
order, for `depth < 6`: (1) `top ≥ 165 + 8·n` (2D detail noise) → SNOW at depth 0, rock below;
(2) `top ≥ 140` or 2D slope ≥ 3 → rock (GRAVEL at depth 0 on a noise patch); (3) beach band →
SAND ×3 over SANDSTONE ×3, or GRAVEL ×3 if `T < −0.45`; (4) `top < 62` → SAND ×3 (GRAVEL
patches); (5) Desert / water labels / Beach: SAND ×3 over SANDSTONE ×3; SnowyTundra: SNOW over
3–4 DIRT; others GRASS over 3–4 DIRT. Everything deeper is `ore_at` / `base_rock_with`
(the v2 ore, deepslate and rock-salt rules, with the column's biome and `terrain_height` computed
once). Bedrock at y 0; a non-solid cell is WATER at y ≤ 62, else AIR. No CLAY (no such block).

**Biome labels** (`labels.rs`), in order: C < −0.5 → DeepOcean; C < −0.15 → Ocean; river mask
> 0 and top < 63 → River; beach band (−0.12 ≤ C ≤ −0.08, top 59..=65, not mountainous) →
Beach; top > 120 or (inland, E < −0.35, PV > 0.4) → Mountains; else the climate table — T edges
−0.32 / 0.02 / 0.27; cold: SnowyTundra if H < −0.20 else Taiga; cool: Plains < −0.13 ≤ Forest
< 0.22 ≤ BirchForest; warm: Savanna < −0.25 ≤ Plains < 0.07 ≤ Forest < 0.40 ≤ Jungle; hot:
Desert < 0 ≤ Savanna < 0.30 ≤ Jungle. DeepOcean, River and Beach are appended to `Biome`
(index-stable); v2 never produces them. Mobs: DeepOcean = Ocean's table, River = Ocean's minus
the Shark, Beach = Plains' minus Cow / Horse / Donkey / Mule plus Crab; no trees in any of them.

**Measured** (`worldgen_v3::metrics`, 8192×8192 blocks every 8, seeds 1 / 42 / 1337 pooled): dry
land p50 75, p99 178, max 239; ocean + deep ocean 31.6 % (per seed 34.5 / 29.2 / 31.3); deep floor
p90 36; slope ≥ 6 on 1.78 % of land; mountains 6.5 % of land; of land excluding mountains Plains
19.5, Forest 15.9, Savanna 12.3, Desert 10.3, Taiga 10.4, SnowyTundra 7.0, BirchForest 6.6,
Jungle 6.8, River 6.1, Beach 5.1 %. A fast sparse version of these bounds runs in `check.sh`.

**Frozen with v2's caves and decoration.** Caves: v2's flooded noise caves
(`BiomeGenerator::is_cave`). Decoration (trees, vegetation, villages, hideouts, ravines,
mineshafts): v2's passes, with trees and vegetation on `surface_y`. These are permanent for v3; the
design's dry caves (§7) and v3 trees (§9) belong to the next generator. `max_generated_height` is 255 (terrain
stops at 240; the rest is room for trees on peaks).

**World spawn (as built, design §10; no terrain output changes).** The old ±6-block search round the origin
(`chunk_stream::find_surface_spawn`) put the player on the sea or lake floor in a large share of v3 worlds: the
origin's climate fields are all near zero (the first octave of every field is zero there, so it sits in the deepest
valley), and the fallback was `terrain_height + 1`. For every generator that is not v2 (v3 and v4 alike), `spawn_search`
spirals outward from the origin (square rings, a candidate every 8 blocks, up to 64 chunks) to the first column
that is dry, not Ocean / DeepOcean / River / Beach, with `terrain_height` in 63..=110, real `surface_y` in 63..=118,
and lattice slope < 2, decided on pure queries only. `world_spawn_point` and `GameServer::world_spawn` then
generate that column's 3×3 chunks (`chunk_stream::spawn_pregen_columns`) and run the ±6-block
`ground_with_headroom` search there; its scan now starts at `surface_y + 32`. If no column qualifies the nearest dry
non-river column is used, else the origin (both logged). The result is cached per generator and deterministic for a
seed. A v2 world keeps its exact spawn (±6 round the origin, scan start `terrain_height + 24`). Spawn preferences
(`spawn_pref`) skip wet columns on v3, estimate y from `surface_y`, and `snap_spawn_to_ground` settles the player on
the generated blocks (v2 untouched); "At origin" uses the world-spawn column. A saved world keeps its saved player
position and spawn point: the search runs only for a fresh world and for a dedicated server's new joiner.
A fresh world also saves that start as the player's respawn point (`PlayerSlot::spawn_pos`, `PlayerSaveData.spawn_pos`, same
field and format as before; it used to be left at the fresh slot's default (0.5, 80, 0.5), the sky over the origin). A
saved spawn point that is exactly (0.5, 80, 0.5) is that legacy default and is read as unset on load: it becomes the world
spawn, saved next time (`spawn_safety::restored_spawn`; a bed or `/spawnpoint` is any other value and is never changed).
A respawn stands the body on dry ground through `spawn_safety::safe_respawn_point` (Spec 05 §6.7 item 5).

**v4: the dry caves (`worldgen_v3/caves.rs`, `Generator::V4`, revision 0, unreleased; revisions 1 and 2 since, §5.3.9 and §5.3.10).** At revision 0, v4 was
exactly v3 (shape, surface, labels, height 256, v2's decoration, structures, spawn, snowfall, mobs,
ravines, mineshafts) except that a *solid* cell is carved by the §7 caves instead of v2's flooded
noise caves; v3 keeps `fill::solid_block` and builds no cave noise (`Terrain::caves()` is `None`).
Three OpenSimplex fields (cheese `c`: two octaves at (x/96, y/64, z/96) and twice that, weights
1 and ½; tunnel pair `a`, `b` at (x/48, y/32, z/48)) live on a globally aligned 4×4×4 lattice and
are trilinearly interpolated. A solid cell is carved where `c > 0.58` (y 8 ..= min(top − 10, 120))
or `a² + b² < 0.014` (y ≥ 6). Carved y ≤ 10 is LAVA, otherwise AIR; caves hold no water.
§7's 0.62 / 0.012 measured 4.63 % of the underground carved, under the 5 % floor, hence 0.58 / 0.014.
A wet column (top < 63) is never carved within 6 blocks below its top (tunnels stop at top − 7);
a tunnel reaches the surface only where top ≥ 65 and a 2D mouth mask (x/64, z/64 noise above 0.8)
allows it, else it stays 4 below the top; and every cell at y ≤ 62 stays two below the lowest
density-empty cell of its own column and of each 4-neighbour (`caves::water_cap`), so no carved
cell can touch the sea. Fill and pure query read the same eight lattice corners
(`caves::carve`), so `terrain_block_at` agrees with the column fill; `BiomeGenerator::is_cave` for
v4 is `caves::is_carved`. **Measured** (`worldgen_v3::cave_metrics`, seeds 1 / 42 / 1337, nine
256×256-block areas each): carved 5.25 / 5.79 / 6.39 % of the underground (5.86 % pooled), 0 carved
cells touching water, mouths 0.67 / 13.3 / 5.0 per area (6.33 pooled). A fast subset runs in
`check.sh`; the full table is the `#[ignore]`d `cave_metrics_full_region`.

#### 5.3.9 The sea-floor seal (v4 revision 1, 2026-12-11)

**The bug (playtest 2026-12-10, "water physics doesn't work").** Dry air pockets in crevices
under the seabed. The cause is the two carvers that run *after* the terrain fill, in
`World::decorate_column_v2`: a **ravine** gates only its anchor on dry land
(`ravine_gen::layout_for_ravine_cell`: surface ≥ sea level + 2), but its body runs 28 to 56 blocks
from the anchor and `carve_column` writes AIR (or floor LAVA) from its floor up to the *local*
2D top wherever it goes, so a ravine that passes under a river or the sea writes air into the
cells under (and into) the water; and a **mineshaft** gates only its junction (`ceiling =
min(surface − 12, 40)`), so a corridor arm (18 to 38 blocks, y 16 to 41) that runs under a sea floor
or beside v3's flooded caves hollows air next to water. Freshly generated water is not flowing
(the fluid sim moves water only when a block beside it changes), so the pocket stays dry. The
v3 fill itself never does this (every empty cell at or below sea level is water, and v3's
flooded caves are water at y ≤ 62), and the v4 caves keep `caves::water_cap`.

**The rule (Minecraft-like: carvers keep a seal under water).** A carver that runs after the
fill leaves a cell exactly as the fill made it when the cell holds water or has water on one of
its six faces in the fill: `BiomeGenerator::carver_keeps` → `worldgen_v3::Terrain::touches_water`
→ `Terrain::water_at` (y 1 ..= 62, at or above the column's noisy band, density-empty). Pure, so
it is the same in any column order and on every machine; it costs nothing above y 63 or under
the noisy band. The ravine skips such cells (rock stays, one cell thick at least, so the water
keeps its bed); the mineshaft skips every write to them: the hollowing, the plank walkway, the
fence posts and plank beams, and the loot chest with its record (none is placed in a kept cell).
Before v4 revision 3 only the hollowing asked, so a support post or a walkway plank could replace a
kept cell's block (`seal_tests::mineshaft_fittings_keep_the_seal_in_v4`). Invariant: **no air cell at or below sea level has water on a face** in a ravine,
a shaft or a sea, deep-sea or river floor (`worldgen_v3::seal_tests`; `water_at` is checked
against `terrain_block_at`).

**Versioning.** v2 and v3 are frozen, so `carver_keeps` answers `false` for them and their
output (and goldens) are unchanged; the seal tests show the old breach still in v3, on the same
chunks where v4 has none. The first seal changed `biome::V4_REVISION` to 1 and the v4 golden was
re-pinned. Worlds already made keep their generator: a v3 world (every world made before v4
was stamped on new worlds) keeps the pockets in its unvisited chunks too, because a v3 change
would seam it and break a joiner's regeneration. New worlds are v4 (frozen at revision 3, with the
§9 to §10 trees and structures, §5.3.10), so they have the seal.

**Lighting above the old roof.** `lighting::initial_sky_light_for_column` also seeds sky light
across a column border above y 95 from a generated neighbour (its absent or full-sky cells, and
our own absent cells into it), so an overhang facing a lower neighbour is lit in either lighting
order; at or below y 95 nothing changed (v2 columns light exactly as before).

#### 5.3.10 v4 trees and structures (v4 revision 2, 2026-12-11)

**v4 is frozen as shipped at revision 3** (revision 2 added what this section describes; revision 3
made every mineshaft write keep the seal, §5.3.9) and is the generator of every new world
(`NEW_WORLD_GENERATOR` 4). Nothing below may change again for v4; the next terrain change is a
new generator with its own golden.

Design §9 and §10 (`docs/foundations/2026-10-23-terrain-overhaul.md`), in v4 only. v2 and v3
are frozen and run none of this (`tree_at_column_cell` keeps the per-column dice for them;
`village_gen::levels` is false); their goldens are unchanged.

**Trees (`worldgen_v3/trees.rs`).** Jittered-grid candidates replace the per-column dice. Each
treed biome has a cell size `S` and an acceptance `p`: Jungle 5 / 0.9, Forest and BirchForest
5 / 1.1 (tuned: §9's 6 / 0.8 gave 3.1 trees a Forest chunk, under §11's 4 to 9; `p · clump`
saturates at 1 in a grove), Taiga 7 / 0.75, Savanna 12 / 0.25 (acacia), Plains 12 / 0.12, SnowyTundra 12 / 0.08,
Mountains 9 / 0.15 (spruce); Desert, Ocean, DeepOcean, River and Beach none. For every size in
{5, 6, 7, 9, 12} the world is split into square cells of that size; each cell has one candidate at
a hash-jittered spot (splitmix64 of seed, size and cell; jitter from the low bits, the roll from the
top 24). A candidate of size `S` is considered only where the biome at its spot uses `S` (one grid
per biome, so no spot gets two trees), and is a tree when its roll is under `p · clump`, with
`clump = 2 · smoothstep(−0.3, 0.5, fbm2(x/96, z/96))` (one `Fbm`, 2 octaves, wavelength 96, salt
31 301; `Terrain::clump`, built for v4 only). Then the ground rules: the real top (`surface_y`) is
at or above sea level, below y 135 in Mountains, the 2D slope is under 3, and the top block (pure,
`terrain_block_at`) is GRASS, or SNOW in SnowyTundra (the tundra's own ground; the peaks' snow cap
is not tundra, and a cave mouth reads as air). Species: the biome's pool (`biome_properties`,
`species_pick_for`), spruce in Mountains. No tree roots within 36 blocks (Chebyshev) of a village
anchor (`trees::VILLAGE_CLEARING`, through the pure `village_site_within`), so a village stands in a
clearing instead of under a forest canopy. Pure, so `place_trees`' 3×3 neighbour window and the
order independence are unchanged; the wild hive (1 tree in 12) and ground flora are unchanged.

**Villages and hideouts (`village_gen`, `brigand_hideout_gen`).** A site must also pass the
flatness test (`village_gen::flat_site`): `terrain_height` at the anchor and at 8 points on a
circle (radius 24 for a village, 12 for a hideout; diagonals at radius·0.707 rounded) varies by
at most 5 and none is under 64. A failing site has no village (or hideout); everything that asks
for sites (`village_site`, `village_site_within`, the hideout gate, raids, spawn preferences)
sees the same answer. Each building's floor is `terrain_height` at its slot's centre (house slot
8×8, workshop 10×10, hut 3×3); before anything is built, every pad of the village is levelled
(`village_gen::level_pad`): inside the building's real footprint (the sampled Plan's width and
depth), DIRT from the real ground (`surface_y`) up to floor − 1 and AIR from floor + 1 to floor
+ Plan height + 2 (air written only over a non-air cell, so no empty chunk is made). The well and
the campfire get a 3×3 pad, a hideout its 5×3 hearth-and-chest strip and each hut a 3×3 pad.
Palisade posts, their torches and the banner stand on their own cell's ground (`surface_y`)
instead of the anchor's height. All column-clipped and pure in its reads.

**Spawn (§10)** was already built for every generator that is not v2 (§5.3.8 "World spawn").

**Measured** (`worldgen_v3::v4_decor_tests`; the ignored `v4_tree_metrics_full_region` counts
every chunk of 4096² blocks per seed whose centre and corners share a biome), trees per chunk for
seeds 1 / 42 / 1337 (v3's frozen dice in brackets, seed 42): Forest 5.22 / 4.54 / 4.91 (10.46), with
40.8 / 48.0 / 43.7 % of Forest chunks holding 2 or fewer (15.6); BirchForest 5.29 / 4.39 / 5.33;
Jungle 5.30 / 4.14 / 4.32 (20.95); Taiga 1.76 / 2.40 / 2.59 (15.11); Plains 0.14 / 0.14 / 0.15
(3.99); Savanna 0.29 / 0.33 / 0.31 (2.76); SnowyTundra 0.10 / 0.11 / 0.10; Mountains 0.18 / 0.15
/ 0.11 (0). §11 asks Forest 4 to 9, Plains ≤ 1.5, Savanna ≤ 2.5 and ≥ 15 % Forest clearings: met
on each seed. A fast version (every third chunk of 3072² blocks) runs with the lib tests. The
flatness test keeps about a third of v3's village sites (73 of 220 over 24 × 24 grid cells and 3
seeds). Spawn: every one of 40 seeds finds a preferred column within 64 chunks
(`v4_spawn_is_found_within_64_chunks_for_many_seeds`). Order independence: a village area
generated in row-major and reversed column order is identical, every house floor has solid ground
under it and no tree stands within 30 blocks of the anchor.

**Maps and shots.** `worldgen_v3::v4_maps` (ignored) writes v3 and v4 side by side round the
spawn (`V4_MAPS_OUT=<dir>`); the GPU harness `game_harness_terrain_v4_shots`
(`TERRAIN_SHOTS_OUT=<dir>`) shoots both at noon from above the start.

#### 5.3.11 Millrace Crossing, an optional start after generation

**Create.** The local Survival choice in Spec 05 §16.14 selects v4 seed 5, a wooded bank with the natural surface at (200, 67, −200). The saved meta is an ordinary `normal` Survival world with the player's pace and command setting, cycling time, mobs enabled, ordinary deaths and no Satoshi onboarding. The choice overrides the spawn dropdown for this entry. It travels only in memory as `SpawnPref::Millrace`, absent from the dropdown itself. Neither the seed nor the world name requests a site.

**First load.** `GameState::begin_load` consumes the choice once, even on a refused load. Only a genuinely fresh local Survival start can install the crossing. After the usual nine spawn columns are generated and before they are lit, `millrace::install` checks the seed, generator, spawn, columns, natural support under the Stone Mill and absence of block entities in the edited area. A failed check leaves the generated landscape alone. On success, two grass terraces put the player’s feet at y = 70 on that same column through the usual surface search. The terrain generator, its frozen outputs and the protocol fingerprint are unchanged.

**Foreshore.** Torn Sail uses the two existing spawn columns (11, −12) and (11, −13). Its edits are above sea level at y = 63 to 74. The pier meets an existing v4 beach. The sand below the hatch, the water at y = 62 and the sea floor are untouched. Only tests sample the more distant ocean. The top-mounted oak hatch uses the ordinary facing and state bits. The sailmaker’s beds beside the path occupy five by six cells at y = 63 and 64 in (11, −13). Four ordinary water sources fill the channel. The grey stem is a Blighted Crop with the existing hemp kind byte. Its neighbours, the sign and any later repairs use the usual block and block entity records.

**Later loads.** The site uses ordinary block edits, including the sections' persistence marks, block entities, the Works machine record and a saved cart. Nothing identifies the Crossing as a special case in the save or on the wire. The normal column load registers the pool and the spring. Export and import use the existing archive rules. A joined player receives the owner's edited chunks. Resuming, importing, forking or joining never installs the site or replaces a broken block, a moved cart or a taken item.

### 5.4 Parallelization

```
                    Independent chunks                Neighbor-dependent
                ┌─────────┐  ┌─────────┐
 Stages 1-6:    │ Chunk A │  │ Chunk B │  ...        (fully parallel)
                └────┬────┘  └────┬────┘
                     v            v
 Stage 7 (light):   ─────── barrier ──────            (requires neighbors)
                     v            v
 Stage 8 (final):   │ Chunk A │  │ Chunk B │          (parallel again)
```

Stages 1 through 6 are embarrassingly parallel per chunk column. The world generation
thread pool processes a queue of requested chunk columns, each running through stages 1-6
independently.

Stage 7 (lighting) requires neighbor data and is scheduled after a chunk and its
neighbors have all completed stages 1-6. A dependency tracker counts neighbor completion
and triggers the lighting pass when all four cardinal neighbors are ready.

### 5.5 Plugin Extension for World Generation

Plugins can register:

- **Custom biomes**: via `BiomeRegistry::register(BiomeDefinition)`.
- **Custom surface rules**: via `SurfaceRuleRegistry::register(biome_id, SurfaceRule)`.
- **Custom features**: via `FeatureRegistry::register(FeatureDefinition)`.
- **Custom structures**: via `StructureRegistry::register(Box<dyn StructureGenerator>)`.
- **Custom carvers**: via `CarverRegistry::register(Box<dyn Carver>)`.

All registrations happen during initialization. The pipeline queries registries at
generation time, so plugin content is seamlessly integrated.

---

## 6. Lighting System

### 6.1 Overview

Axe'n'Stax uses a dual-channel light model:

- **Sky light**: Sunlight propagating from above. Maximum value 15 at full exposure.
  Reduced by 1 per block of non-transparent material traversed. Time-of-day dimming is
  applied at render time, NOT stored in the light map.
- **Block light**: Light emitted by blocks (torches, lava, glowstone, etc.). Maximum
  value 15. Reduced by 1 per block of distance plus any absorption from transparent
  blocks.

Both channels are stored as 4-bit values (0..15) per block, packed as described in
Section 2.4. Total lighting storage: 1 byte per block (4 bits sky + 4 bits block).

### 6.2 Light Propagation Algorithm

Light propagation uses **BFS flood fill** from light sources. Two queues are maintained:
one for sky light, one for block light. The algorithm is identical for both channels.

#### 6.2.1 Light Increase (Placement / Generation)

When a light source is added (block placed, chunk generated):

```
PROCEDURE propagate_light_increase(queue: &mut VecDeque<(BlockPos, u8)>):
    WHILE queue is not empty:
        (pos, light_level) = queue.pop_front()
        FOR EACH neighbor in pos.six_neighbors():
            absorption = block_properties[get_block(neighbor)].light_absorption
            new_level = light_level - 1 - absorption
            IF new_level > 0 AND new_level > get_light(neighbor):
                set_light(neighbor, new_level)
                queue.push_back((neighbor, new_level))
```

#### 6.2.2 Light Decrease (Removal)

When a light source is removed (block broken, torch destroyed):

```
PROCEDURE propagate_light_decrease(
    decrease_queue: &mut VecDeque<(BlockPos, u8)>,
    increase_queue: &mut VecDeque<(BlockPos, u8)>,
):
    WHILE decrease_queue is not empty:
        (pos, old_level) = decrease_queue.pop_front()
        FOR EACH neighbor in pos.six_neighbors():
            neighbor_level = get_light(neighbor)
            IF neighbor_level != 0 AND neighbor_level < old_level:
                set_light(neighbor, 0)
                decrease_queue.push_back((neighbor, neighbor_level))
                IF emission(block_at(neighbor)) > 0:
                    surviving_emitters.push(neighbor)
            ELSE IF neighbor_level >= old_level:
                increase_queue.push_back((neighbor, neighbor_level))
    FOR EACH e in surviving_emitters:
        set_light(e, emission(block_at(e)))
        increase_queue.push_back((e, emission(block_at(e))))
    propagate_light_increase(increase_queue)
```

The decrease pass zeroes out all light values that were dependent on the removed source,
then the increase pass re-fills from surviving adjacent sources. **A surviving emitter the
decrease pass darkens is reseeded at its own emission before the refill** (as built in
`lighting::remove_block_light_at`, the one removal routine every caller shares; fixed 0.2.42,
review 3 item 8: a level-14 torch beside a removed level-15 lantern was darkened with the
rest and, being dimmer, never refilled, so it stood unlit until a full relight).

**A non-emitting block that changes how much light it lets through relights too** (as built
in `lighting::update_for_block_change`; playtest 2026-12-01, "breaking blocks near a torch
left the newly exposed area dark"). Before, block light was touched only when the old or new
block was an emitter, so a stone broken beside a torch kept the 0 an opaque cell holds and the
torch's light never flowed into or past it; and a block placed in a lit corridor left the light
behind it standing. Now, in this order: the old emitter's light is removed (6.2.2); then, if
the new block's absorption is **lower** than the old one's (a cell opened), the six neighbours'
block light is queued at their current levels and the increase pass runs, so the light flows in
and on (in world cells, so across a chunk border as anywhere); if it is **higher** (a cell
closed) and the old block gave no light, the decrease pass runs from the cell at the level it
held, then the refill, so light no longer leaks past a new wall; then the new emitter's light
spreads (6.2.1). `World::set_block` leaves a cell's light as it was, which is what lets the
closing case read the level the cell held. The callers already redraw the 3x3x3 chunks round the
change. A received change (a joined client's, or a joiner's edit on a lent world) relights when
the old or new block gives light, **or** the change flips opacity (the sky re-pass, as a local
edit), **or** the two absorb differently and the cell or a neighbour holds block light
(`lighting::relight_received_change`; so water flowing through the dark is not relit or redrawn
on every cell it fills). Not changed: the sky-light re-pass on an opacity flip
still covers only the changed cell's own chunk column (6.2.3's re-pass, not the block-light
rule above), so sky light that reached a cell from the neighbouring column is not restored by
it, and sky light that passed through a newly closed cell into the next column stays there.

#### 6.2.3 Sky Light Special Case

Sky light propagates **downward without attenuation** through air blocks. When sky light
at level 15 enters an air block from directly above, it remains 15 (not 14). This models
sunlight streaming straight down. Horizontal and upward propagation of sky light follows
the standard -1-per-block rule.

```rust
fn sky_light_attenuation(from: BlockPos, to: BlockPos, current_level: u8) -> u8 {
    if from.y > to.y && current_level == 15 && is_air(to) {
        15  // Sunlight streams straight down without loss
    } else {
        current_level.saturating_sub(1)
    }
}
```

### 6.3 Cross-Chunk Boundary Propagation

Light propagation naturally crosses chunk boundaries. The BFS queue contains absolute
world positions, and `get_light` / `set_light` resolve to the correct chunk section
through a chunk lookup cache.

To avoid locking multiple chunks simultaneously:

1. The light engine processes one chunk's worth of updates at a time.
2. When propagation reaches a chunk boundary, the update is placed in a **boundary queue**
   for the neighboring chunk.
3. Neighboring chunks process their boundary queues on their next light update tick.
4. Convergence is guaranteed within `ceil(15 / 1) = 15` cross-chunk propagation steps
   in the worst case, but typically converges in 1-2 steps because most light sources
   are localized.

### 6.4 Batch Updates

When multiple blocks change in rapid succession (e.g., explosions, world generation,
pasting a schematic), the light engine batches updates:

1. Collect all changed positions into a pending set.
2. After the batch is complete, run the decrease pass for all removals, then the
   increase pass for all additions.
3. Dirty-flag affected chunks for re-meshing.

This avoids redundant propagation when intermediate states are immediately overwritten.

### 6.5 Performance Targets

| Operation | Target | Notes |
|-----------|--------|-------|
| Single block light update | < 50us | Typical torch placement |
| Chunk initial lighting | < 1ms | During world generation |
| Explosion (100 blocks) | < 2ms | Batched update |
| Full sky light recalculation (column) | < 5ms | Rare, e.g., large roof removal |

---

## 7. Chunk Lifecycle

### 7.1 States

```
            load()
  ┌──────┐ ────────> ┌──────────┐
  │ UNLOADED │       │  LOADING  │
  └──────┘ <──────── └────┬─────┘
            unload()      │ loaded
                          v
                    ┌──────────┐    modify()    ┌──────────┐
                    │  ACTIVE  │ ──────────>    │  DIRTY   │
                    └──────────┘ <──────────    └────┬─────┘
                          ^       save_complete()    │ save()
                          │                          v
                          │                    ┌──────────┐
                          └────────────────────│  SAVING  │
                                               └──────────┘
```

- **UNLOADED**: Chunk exists only on disk (or not at all).
- **LOADING**: Async I/O in progress (disk read or world generation).
- **ACTIVE**: In memory, up to date, no unsaved changes.
- **DIRTY**: In memory, has unsaved modifications.
- **SAVING**: Async write in progress. The chunk remains readable but new modifications
  create a copy-on-write shadow. When the save completes, the shadow (if any) becomes the
  new DIRTY state; otherwise the chunk transitions to ACTIVE.

### 7.2 Loading Priority

Chunk loading is prioritized by distance from requesting players, with tie-breaking by
request type:

```
Priority (lower = loaded first):
  1. Chunk containing the player (must be loaded before spawn)
  2. Chunks within 2-chunk radius of player (immediate visibility)
  3. Chunks within tick distance (simulation needed)
  4. Chunks within view distance (rendering only)
  5. Pre-generation requests (worldgen background work)
```

The chunk loader maintains a priority queue sorted by these criteria. When a player moves,
priorities are recalculated. The loader processes up to N chunks per tick (configurable,
default 4 loads per tick + 2 generations per tick).

### 7.3 Tick Radius vs View Distance

Two separate distances control chunk behavior:

- **Tick distance** (default: 8 chunks = 128 blocks): Chunks within this radius of any
  player receive full simulation (mob AI, scheduled ticks, random ticks, redstone/signal
  updates, fluid flow, fire spread, crop growth).
- **View distance** (default: 12 chunks = 192 blocks): Chunks within this radius are
  loaded and sent to the client for rendering but do NOT simulate. Entities in these
  chunks are frozen.

```
  View distance ring:
  ┌─────────────────────────────────────┐
  │  Loaded, rendered, NOT ticked       │
  │  ┌─────────────────────────────┐    │
  │  │  Tick distance ring:        │    │
  │  │  Loaded, rendered, TICKED   │    │
  │  │  ┌─────────────────────┐    │    │
  │  │  │  Player's chunk     │    │    │
  │  │  └─────────────────────┘    │    │
  │  └─────────────────────────────┘    │
  └─────────────────────────────────────┘
```

The tick distance is server-side only. The view distance is configurable per client
(within server-imposed limits).

### 7.4 Lazy Loading

Chunks are loaded on demand, never speculatively loaded beyond the view distance. When
a player connects or teleports:

1. The server immediately queues the player's current chunk (priority 1).
2. A spiral-out pattern queues surrounding chunks at decreasing priority.
3. The client receives chunks as they become available, building the world progressively.
4. The client renders a loading screen until the player's chunk + a 2-chunk radius are
   ready.

### 7.5 Unloading

A chunk is eligible for unloading when:
- No player has it within their view distance.
- It is not within any player's tick distance.
- It has no pending scheduled ticks within the next 200 game ticks.
- It is in ACTIVE state (not DIRTY or SAVING).

DIRTY chunks are saved before unloading. The unload process:

1. Mark chunk as unloading (reject new modifications).
2. If DIRTY, trigger async save.
3. On save completion, remove from memory, release all heap allocations.
4. Entities in the chunk are serialized and stored with the chunk data.

#### 7.5.1 Current engine: the evicted-chunk store (2026-09-27)

The engine has no async per-chunk save yet, so "save before unload" is met by
**keeping** a chunk that must survive instead of dropping it.

**Bug this fixes (audit CRITICAL).** `chunk_stream::stream_chunks` unloaded any
column more than `render_distance + 2` chunks from every player by deleting its
chunks outright, with no save. Re-entry ran `World::generate_column` (pure
world-gen), so the next save or autosave overwrote the edited `.chunk` file with
regenerated terrain. `begin_load` loads every saved chunk at entry, and the far
ones were dropped on the first Playing frame, so a base far from spawn was wiped
by the next save.

**`Chunk::persist`** (runtime-only, not serialised; the `.chunk` byte layout is
unchanged) means "this chunk differs from pure world-gen, or came from a save".
It is set:
- by `World::set_block` when the block ID actually changes, and by
  `World::set_placed` when the placed bit actually flips, **outside world-gen**.
  `generate_column` holds a `worldgen_depth` guard, so terrain, trees, villages
  and structures (including spill into a neighbour's chunks) never set it, and a
  neighbour's existing flag is left alone.
- by `chunk_record::decode` (which calls `Chunk::from_wire_bytes`), i.e. every chunk from a save or an archive
  import, and by `Chunk::from_wire_bytes` directly for a chunk pushed over the network (a joiner's pushed chunk carries
  no free mask: free provenance is the authority's and never goes on the wire).
- never by light writes (`set_block_light_at`, `set_sky_light_at`, the lighting
  BFS).

**Edited columns** (Phase B2b, 2026-10-07; runtime-only). `persist` cannot
say "edited": a chunk from a save carries it too. A world a hosted server
pushes from also records which **columns** were written outside world-gen
(`World::track_edited_columns` / `take_edited_columns`): the same two
`persist` sites, plus `set_meta` on a change, every block-entity insert and
removal, every `*_at_mut` block-entity accessor, and face-attachment set and
removal — never `generate_column`, `insert_chunk` or a save restore
(`World::without_edit_tracking`). The server turns each into a permanent
"touched" verdict for the chunk push (Spec 04 §4.1 "Touched columns").

**Whole-column eviction.** `World::evict_column(cx, cz)` replaces the old
per-chunk remove. If any chunk in the column has `persist`, all of the column's
chunks move to `World::evicted`. Otherwise they are dropped, because pristine
world-gen regenerates the same. Whole columns stop a restore from mixing
regenerated and restored slices. Side tables (`block_entities` and so on) stay
in `World` as before.

**Restore before generate.** Every re-entry path calls
`World::restore_column(cx, cz)` first and runs `generate_column` only when it
returns false: the `stream_chunks` load branch (which also covers its void-column
self-heal), `step_load`, the spawn-pref pre-generation in `begin_load`, and
`repair_void_columns_after_load`. After a restore, the column goes through the
same steps as a column read from disk: light pass, water/lava/fire rescan, mob
scatter, then mesh. `generate_column` must never run on a restored column,
because it refills chunks that were dug down to all air. An evicted chunk
overwrites any world-gen spill a neighbour left at its position.

**Saves.** `World::persistable_chunks()` yields the loaded chunks plus the
evicted ones, with the evicted copy winning on a duplicate position. The
client's writers take the part of it a save keeps, `World::saved_chunks()`:
every chunk of a column that differs from generation, meaning a column holding
at least one `persist` section (an empty, mined-out one counts) or sitting in
the evicted store. A column with no `persist` section is pristine world-gen and
is **not written**: explored but untouched land is regenerated from the world's
frozen generator (`WorldMeta.worldgen_version`, §5.2) at the next load, not
stored. Those writers are `partition_chunks_for_save` (so the native save and
the autosave), `write_world_folder` (its first save too, `write_first_save`) and
`world_archive::pack_world` (the WASM IndexedDB save, which packs the live
world). A world read from a folder or an archive is all `persist`, so an
`.axeworld` export, a publish or an import still carries every saved chunk.

*Column granularity, never per section.* Every loader leaves a column with any
saved section ungenerated (`step_load` passes `regen_present = false`), so a
column written in part would load with holes, the bug §8.4's staged first save
fixed. A column with one edited section retains all its non-empty sections.
For example, if the player mines a section out to air, a manual save keeps
its pristine siblings. Their presence prevents generation on reload, so the
section stays air. A native autosave also records known removals (§8.2).

*A column with only empty chunks is ungenerated (review fix 2026-11-09).* A
loader generates a column unless it holds a NON-EMPTY chunk
(`World::column_holds_blocks`, the test `is_column_present_at` uses), and the
flat and Workshop floors, like the terrain fills, skip only a non-empty
section. The load queue runs nearest first and lights each column as it goes,
so an emitter near a column edge lights into the next, unsaved column before
its turn, and light writes conjure empty sections there (as do
`set_block(AIR)` and `set_placed`). The loader used to read any chunk as "read
from disk": that neighbour was never generated, and in a flat world or the
Workshop (which `is_void_column` never heals) it had no floor; once the player
built there, its save made the hole permanent. A saved column normally holds
at least one real block. The break handler refuses bedrock, blasts leave it
and pistons cannot push it. A Creative `/we set air` can empty a whole column,
bedrock included. That column still regenerates on load, even if a native
autosave records its emptied sections. Test:
`save_pristine_columns::a_lit_edit_at_a_column_edge_never_stops_the_untouched_neighbour_generating`.
A web resume (the IndexedDB record unpacked before `begin_load`) marks every
unpacked column loaded, as the folder load does: one outside the first load
circle was otherwise streamed in later with `regen_present` and generated
over (mined-out sections refilled, felled trees regrown; review 2026-11-09).

*Why it can be skipped.* The same rule `evict_column` already relies on in a
session: a pristine column regenerates block for block. Generation is a pure
function of the column, the seed and the generator, writes only inside its own
column, side-table records included (an Architect Plaque's records are written
only by the column holding the plaque cell; review fix 2026-11-09: every
column of the village wrote them, so regenerating a pristine neighbour put a
broken plaque's record back), and runs in any order to the same blocks and side
tables (`worldgen_golden::assert_order_independent`, the v2/v3/v4 golden tests). The
side tables it writes into are restored from `world.dat` before any column is
generated (`load_world`: chunks, then `apply_world_save_state`; `step_load`
later), and generation does not overwrite their state: a mineshaft or hideout
chest, a wild hive and a hideout record are only inserted when absent; village
anchors and Architect Plaques are put back with the same seed-derived value.
"Frozen generator" pins the generator's code path, not every input it reads:
villages sample the bundled plan registry, and v2/v3/v4 share the decoration
passes. So from now on any change to generation OUTPUT (plans, decorations,
loot, side-table seeding) must ship as a new generator version kept alongside
the old ones, never as an edit to an existing one (§5.2): explored-but-untouched
land of every existing world is regenerated at each load.

*Before (bug fixed 2026-11-09).* Every writer took every non-empty chunk, so the
first autosave wrote every pristine section in render distance, those files
loaded back as `persist`, every saved column was loaded, lit and meshed at each
world open and then held in the evicted store all session, and every autosave
(6,000 ticks, on the main thread) re-encoded and rewrote all of it. The save,
the load and the session's memory grew with every column the player had walked
past. Old worlds keep the pristine files they already have (they load as
`persist`); only land explored from now on stops being added. Tests:
`test_integration::save_pristine_columns`.

*The dedicated server writes every held chunk.* `GameServer::try_save` (and its
first save) still iterates `persistable_chunks()`, pristine columns included:
the Keep authority checkpoint binds each held non-empty section to its file
(`authority_checkpoint::manifest::entries`), records every loaded column in its
layout, and its restore generates nothing, so a pristine column left unwritten
would come back loaded with no terrain. Moving the server to the same rule
needs a restore that regenerates the layout's pristine columns first. A server
opening a folder a client saved generates the absent columns like any other
missing column.

The all-air delete rule (§8.4: read or written this session, and `persist`)
applies to evicted chunks too, on `GameServer::try_save` as well since its
review follow-up: an evicted, edited column is written, never deleted, and a
pristine column dropped on stream-out is in neither set, so its file stays.
`World::clear` empties the store, so nothing leaks between worlds.

**The dedicated server uses the same store (Phase B1, 2026-10-06).**
`GameServer::stream_columns` (Spec 01 §4.1.2) streams columns in and out around
every connected player through the same `chunk_stream::ColumnSims::stream_in` /
`stream_out` the client streamer uses, so a server-side unload is an
`evict_column` too, and `GameServer::try_save` writes the evicted chunks.
The streamer has no disk path: boot loads the whole save through `world_open`
(§8.4 — all or nothing, a torn chunk file kept aside), and streaming restores
from the in-memory store else generates, so it never generates over a column
file it failed to read (it reads none) and never writes or deletes one. Test:
`streaming_a_column_in_and_out_never_touches_a_chunk_file_on_disk`. Paging
evicted columns to disk, when it lands, must treat an unreadable column file as
unloadable (skip, log, leave the file) rather than generate over it.

**An evicted column is a light barrier (bug fixed 2026-10-06).** Light writes
into an evicted column are dropped and its light reads as 0 (block light) from
`World::chunks`. `lighting::bfs_propagate` used to enter it anyway: every cell
it reached still read dark, so it re-queued its neighbours without end, an
exponential blow-up (an 8 GiB allocation, found when the dedicated server
restored a column next to a still-evicted one holding lava; the client could
hit it the same way walking back into an edited area). The BFS now skips
neighbours where `World::is_evicted_at` is true, as the water, lava and fire
sims already did. Restore runs the column's own light pass. Regression test:
`lighting::tests::block_light_stops_at_an_evicted_column`.

**Memory bound.** Only edited or saved columns are kept: the columns a player
changed, plus every column loaded from the save. Pristine columns are still
dropped, and since 2026-11-09 a client save no longer writes them, so the saved
set is the changed set and does not grow with exploration alone. It still grows
with natural writes: snowfall, lava rims, fire and farm growth set `persist` on
the columns they touch. The store is in memory and not paged to disk, so native and WASM behave
the same (WASM has no per-chunk file reads). A future option is to page evicted
columns to disk on native and to IndexedDB on WASM, restoring them from there
through the same `restore_column` hook.

**Read-through and write-through.** `World` tracks `evicted_columns`. For an
evicted column, `get_block` and `is_placed` read the evicted chunk, and
`set_block` and `set_placed` write into it (creating an absent cy there) and set
`persist`, so no stray chunk appears in `chunks`. This covers a LAN host
applying a joiner's edit more than rd+2 chunks from every host player. Light
writes to an evicted column are dropped. A column with no loaded or evicted
chunks keeps the old behaviour: it reads as air, and a write creates a chunk.

**Sims stop at a column that is not present (widened 2026-10-06, Phase B1
review).** Water, lava, fire, sapling growth, entity physics and mob AI check
`World::is_column_present_at(x, z)`: true only if one of the column's chunks
in `World::chunks` holds a real block. That excludes an evicted column (its
chunks sit in the store; reads go through to its real blocks), a dropped one,
and one never loaded. An empty chunk does not count, because block-light BFS
leaves light-only chunks in a never-loaded neighbour and `generate_column`
refills those. They treat such a column as a barrier: they don't spread,
ignite, grow a canopy or retract into it. Queue entries and fire cells inside
it are dropped when next processed, and the FIRE and fluid blocks stay in the
chunk. Entities there are frozen (Spec 05 §9.4).

*Cost.* The check runs per entity per tick on client and server, and per fluid,
fire and sapling spread step, so it must be O(1) per chunk. `Chunk` keeps a
non-air cell count, updated by `set` and counted once in `from_bytes` (the only
two places its block array can change), and `Chunk::is_empty` reads it. The
first version scanned cells for a block: about 3,800 reads for a flat world's
floor, which sits in the top layer of its chunk. Measured on a flat world:
about 675 ns per call before, about 52 ns after (a half present, half absent
mix, optimised test profile). The `non_air_count_*` and `chunk_counts_*` tests
pin the count against a full recount through random edits, worldgen, byte
loads, decompression, eviction and restore.

*Bug this fixes.* The barrier used to be `is_evicted_at` only. Cave lava
(y 2-10) at the edge of the loaded area flowed into a never-loaded neighbour,
whose reads are air; `set_block` created a cy 0 chunk there; when that column
streamed in, `generate_column` skipped the non-empty cy 0 (no bedrock or stone
in y 0-15), the void self-heal could not repair it (the same skip), and saves
kept it. A sapling growing at the edge did the same at canopy height. Tests:
`chunk_stream::tests::fluids_never_flow_into_a_never_loaded_column`,
`growth::tests::a_tree_never_grows_into_a_column_that_is_not_loaded`.

*Sources follow the column.* `ColumnSims::stream_out` forgets the column's
water and lava sources (`WaterSystem` / `LavaSystem::forget_column`; sources
are indexed by column in `fluids::SourceSet`), so the sets no longer grow with
every column ever loaded. `stream_in`'s `register_column_sources` re-adds them.
Water reads a neighbouring evicted cell's saved level when checking the
live side of a border. Lava's `can_reach_source` treats an evicted lava cell
as fed. Neither system changes dormant cells. On restore,
`register_column_sources` and `register_column_fires`
re-adopt the column's fluids and fires.

*What is a source (review fix 2026-11-09).* Registration (world open, stream-in,
a pushed or repaired column; the same function on a dedicated server, a lending
host and a joined client) takes a WATER or LAVA cell as a source only when its
meta byte reads as one (`fluids::is_source_meta`): no AUX flow level and no
falling mark (STATE 1). What is saved is the block and that byte
(`WorldSave.block_meta`, already persisted; no format change): a source's byte is
0 (a placed bucket or block clears whatever the cell held: every placer of a
source, a hand's bucket, a dispenser's and an arena build, goes through
`fluids::place_source`, and a placed fluid block through
`fluids::reset_source_meta`; a dispenser and an arena kept a broken block's
stale byte until the review fix), worldgen fluid has
none, a sideways flow carries its level (water 1–7, lava 1–3, written by
`tick_spread` / `lava::place_flow`), a falling cell the mark. Before, every water
and lava cell registered, so after any reload or walk-away a poured water sheet
never drained and its edges re-spread 7, and a lava rim crept 3 blocks further
every load. From 0.11.0, a rescan also queues water flow missing its feed
for a check on the next fluid tick (Spec 05 §7.2). This resumes drainage
after saving during a bucket collection or restoring an evicted downstream
column. A saved level-one edge with an absent neighbour waits for its
possible upstream column to load. A joined client only indexes sources
and receives level changes from its host. Registration itself changes no
blocks. The level and falling mark
already survive a save, and authority checkpoints keep the exact queues.
Old worlds: water flows saved with a level are flow again. Water that fell,
and every lava cell, saved before the 2026-11-09 fix read as
sources, so an old lava rim beside air flows up to 3 blocks once more on the
first load after the fix, writing levels, and then keeps its extent. The
authority checkpoint's source rescan (`SourceSet::delta_from_rescan`) stays every
fluid cell: it is a stored encoding, not the registration rule. Tests:
`chunk_stream::tests::a_poured_water_sheet_stays_flow_across_a_reload_and_drains`,
`a_poured_waterfall_drains_the_same_after_a_reload`,
`poured_lava_keeps_its_extent_across_reloads`,
`a_natural_lava_pool_flows_once_and_then_keeps_its_extent`,
`lava_over_a_shaft_does_not_spread_sideways_after_a_reload`.

*Which lava wakes (Keep slice 2b, 2026-11-02).* Every lava source of a column
registers, but its load queues only the sources a wake can do something
for: those touching water, over air, or with air on a side (not a source over
its own falling lava: it already fell, and the sim spreads sideways only where it
can't fall, 2026-11-09). A neighbouring column
that isn't there reads as air, so seam cells wake as before. Air above doesn't
count, so neither a pool's middle nor its flat top queues. The end shape doesn't
change. Natural rims flow, and can light fires, within minutes of the land first
loading instead of waiting behind every useless wake for up to an hour, and only
then: their flows carry a level, so later loads leave them.

**Testing.** The world side of streaming is split into renderer-free helpers in
`chunk_stream.rs`: `columns_outside_anchors` (via the planner,
`plan_stream_step_for`), `unload_column_blocks` and `load_column_blocks`. `stream_chunks`, `step_load`, the spawn-pref path and the
void repair all call them, and unit tests cover them.

**Remote changes for columns a client does not hold (2026-10-06).** A server
block change lands in a client's world only if the column is loaded or evicted
(`chunk_stream::remote_change_is_loaded`; an evicted one takes it by
write-through). A joiner drops the rest (Spec 04 §4.1). A LAN host keeps them,
because its world is the save of record: `apply_remote_change_to_unloaded_column`
generates the column, applies the change and evicts it, so it streams back in
whole. Before, both wrote the change into a stray chunk that their own
generation later skipped, leaving a 16³ hole.

**Pushed columns are never evicted (Phase B2a, 2026-10-07).** A joined client
generates columns locally, but the server pushes the real chunks round it
(Spec 04 §4.1 "As built"), and a pushed chunk replaces the local one. Pushed
chunks are read with `Chunk::from_wire_bytes` (no mask: a joiner's pushed chunk carries none), so they carry `persist`; left to the
streamer they would sit in the evicted store and a later restore would bring
back a stale copy. So a joiner never evicts a pushed column: when it unloads
one it drops it outright (`World::discard_column`, its side data too) and tells
the server, which pushes it afresh when it is back in range. A push into a
column the joiner had evicted (its own edits, kept while away) restores the
column first, so no block write lands in the stored copy. A pushed column is
never void-healed or regenerated (its all-air chunks stay air), and is exempt
from `repair_void_columns_after_load`. A column the joiner did not already hold
counts as loaded only once all six of its chunks are in; until then neither the
streamer nor `step_load` generates over it, and one that leaves the joiner's
range half-pushed is dropped the same way (B2a review LOW-2/3).

**Known gaps.** A joined client still generates the columns beyond the server's
push radius itself (and briefly the ones the push has not reached) — unless its
terrain generator differs from the host's: such a joiner generates nothing and
shows only pushed columns (Spec 04 §4.1). The writers that still do not
check `is_column_present_at` can create a stray chunk in a dropped or
never-loaded column at the loaded edge: pistons, dispensers (placed fluid or
fire), `FireSystem::ignite` (flint and steel) and keg blasts. A blast writes
air, which leaves an empty chunk that `generate_column` refills. A save that
already holds a stray chunk keeps its hole: restore never regenerates an evicted
column. Block light from an emitter in a loaded column is not re-propagated into
a neighbour that streams in later, so a torch at a column border leaves a dark
seam on the newcomer's side (a generated column and a restored one alike).

---

## 8. Persistence and Snapshots

### WASM Local Storage (Phase 1α PWA Alpha)

**Status**: Active for Phase 1α. Single-player only, no cloud sync.

Rust calls the IndexedDB bridge in `tools/sites/game/static/world_store.js` via
`wasm-bindgen`. Database `axenstax_worlds` version 2 has one store, `worlds`.
Records contain `key` (`<pubkey>:<world_name>`), `pubkey` (`local` for guests),
`name`, `blob` (a tar + gzip archive as a `Uint8Array`), `meta` (world metadata),
`size` in bytes, a local `revision` for new writes and `last_saved` in Unix seconds. The `by_pubkey` index scopes
the list to one namespace. Records are unencrypted on this device.

The browser exposes these methods on `window`. The engine requires
`axenstax_store_version = 2`. A cached bridge predating conditional writes
cannot safely accept a save. The game checks the bridge before starting
and again at the point of use.

- `axenstax_save_world(pubkey, name, bytes, meta_json, base) → Promise<{name, card, revision}>`
- `axenstax_create_world(pubkey, name, bytes, meta_json) → Promise<boolean>`
- `axenstax_load_world(pubkey, name) → Promise<Uint8Array | null>`
- `axenstax_load_world(pubkey, name, true) → Promise<{blob, card, revision} | null>`
- `axenstax_edit_world(pubkey, name, title, description, stamp) → Promise<void>`
- `axenstax_list_worlds(pubkey) → Promise<LocalWorldEntry[]>`
- `axenstax_delete_world(pubkey, name, stamp) → Promise<void>`

**Updating from 0.5.5.** Save and close older tabs before opening the new
game, including any unsaved first visit. A populated version 1 database
requires an explicit **Update and play**. The initial check counts rows
under the upgrade lock and aborts before prompting. **Not now** or Escape
leaves it at version 1. A blocked upgrade refuses and aborts even if the
blocking tab releases its handle later. Empty and new databases start
directly. The change advances the database version only. Every stored
record, metadata field, index and namespace stays in place.

Before confirming, **Back up to a file** opens version 1 for read-only
guest listing and loading. It uses the same sanitised Rust profile export
as **Your worlds → Save everything to a file**, including Trials and the
usual Plan, privacy and size checks. Player writing in books and signs is
removed from this file. The upgrade backup uses the same strict chunk
decoder as play. One unreadable chunk or world refuses the entire
download with a count of affected worlds. Check the downloaded file before
proceeding. Restore it in desktop 0.6 or later. This is a guest export,
excluding other namespaces, secrets and unsaved play. It does not hold a
snapshot across tabs, so finish saving in older tabs first.

The version applies to the entire game origin in this browser profile.
Afterwards 0.5.5 cannot read or modify any world there, even after a site
downgrade. Its explicit version 1 opens fail with `VersionError`, including
an old tab's unconditional writes and deletes. Already running tabs cannot
be patched. They may report a storage failure and unsaved changes there
cannot be transferred by the update. Reopen a compatible game online.
Clearing site data can destroy the only copy.

**Offline launch.** The server stamps script and stylesheet URLs and their
integrity hashes on the page itself, including the first new page served
through an older worker. A worker installs a single verified set of page,
scripts, Trunk glue and WASM, loading tips, manifest and icons atomically.
A failed installation leaves the active worker in place. An update waits
for the last game window to close and never reloads a running game.
For an offline restart, allow installation to finish first. The worker
uses only its own game cache. For the exact stamped engine JS and WASM
URLs, a same-site CORS load carrying the site's own Origin can reuse the
verified installation made without an Origin header. Other origins, URL
queries and mismatched response variants cannot use this fallback.
Optional local texture packs are cached on
demand. API, login and skin lookups stay out of these caches. A missing
installation needs a connection to repair. This does not recover deleted
IndexedDB data. See the [browser upgrade drill](../testing/browser-update.md).

**Opening, editing and deleting.** A missing bridge, invalid response or
aborted read is a refusal. A fresh world requires an explicit absent result
and a creation request. If a previously listed card vanished, or another tab
claimed the requested name, stay in the lobby and offer a refresh. Each list
entry carries a stamp. The edit or delete dialogue keeps the stamp of the
card it showed. Compare it again inside the write transaction. A changed,
replaced or missing record requires a refresh and a new decision. Editing
patches only the title and description and updates the card stamp. The
gameplay revision stays valid. A deletion changes the cache after commit.
An old archive without either stamp uses a local SHA-256 digest followed by
an exact byte comparison inside the transaction. If the digest is unavailable
the player must open and save this world before editing or deleting its card.
Play and export read the current label and archive together. Only the two
label fields travel through export. Normal scrubbing still applies.

Ordinary names stay outside the reserved `exp-` family. The lobby retains
keys even for hidden Trial cards. Reuse reads and validates the previous
arena and checks the expected title before starting fresh. The first save
compares the revision it read. There is no earlier delete. A failed read
disarms the pending Trial or Workshop reset. A copy recovered from a Trial
uses `exp_` so that a player can find it among ordinary worlds.

**Import safety.** Import validates and repacks the picked archive with a
fresh proof-of-play secret. A failed or malformed listing stops the import.
The same rule prevents a profile backup from silently omitting all worlds.
An aborted read or a missing record after listing also stops the download.
An unreadable archive that was fetched successfully can still be skipped
with an explicit count. A Plan export or size refusal stops the whole export.
A successful listing suggests the first free name. IndexedDB `add` then
claims the name atomically. Only a duplicate key returns `false` and permits
trying a suffix, up to 16 attempts in all. The chosen suffix also appears in
the title in both the card and the stored archive. Each retry starts from the
original title. Failure to open the store, a missing
bridge, quota exhaustion or another abort ends the import with an error. An
import can never replace a world, even when two tabs pick the same name.

**Two tabs playing the same world.** A visit keeps the local revision it
opened. Each gameplay write gets a new random revision, independent of the
one-second clock and the archive's version number. It stays in this browser.
An older record without a revision uses its exact archived bytes for the first
comparison. A new visit expects no record. In one read/write transaction
compare the visit's base with the current record. An unchanged record can be
updated with `put`, including any title or description edited during play.
An empty name is reserved with `add`.

If the record was replaced, saved in another tab or deleted, keep that
decision intact. Save this visit as a separate local copy with the suffix
` (recovered)` on the folder and the visible title, then ` (recovered 2)`
up to ` (recovered 16)`. Reserve the first free key with `add`. The
receipt names the copy, its current card and its revision. Only after commit
does play follow that name and show a recovery notice. A failed reservation
leaves play open and the previous saves intact. Worlds never merge. A tab
running an older engine and bridge can still overwrite a later save. Close
older tabs before playing the same world in two windows.

**Saving and leaving.** Manual saves, periodic saves and exits that save
share one transaction at a time in a tab. Requests in the same frame take
one snapshot of the completed tick, including its exhibit images. A leave
takes priority over an in-place save, which takes priority over a periodic
save. The game holds the world and suspends play until IndexedDB reports
transaction completion or failure. After 200 ms it displays a saving screen.
Only completion advances the cached metadata, confirms a manual save or
runs the requested exit and onward journey. An abort or capture error keeps
the live world open and shows a reason so the player can retry. A reply from
an old visit cannot advance the current visit. A periodic save replaces the
same record. There is no separate native-style autosave on web. Closing the
browser tab during a write can still lose the latest changes.

**No Stash choice is shown on native (2026-12-03, Tier 3 S11b G2, red line 4).** Nothing on native uploads a world
(the native save path writes local files only; the pause menu's toggle only persisted `WorldMeta.cloud_save`). So the
native build shows no Stash choice and no Stash wording on its Save buttons: the pause menu's "Stash: ON — also saved
online" toggle, "Save & Stash" / "Save, Stash & Quit", the world page's "Keep in your Stash" entry in More, and the
create dialog's "Save to your Stash" are all hidden behind one switch, `save::STASH_UPLOADS` (`false`). The Save
buttons always read "Save" / "Save and Quit". `WorldMeta.cloud_save` itself is untouched (no format change: an
existing `true` is kept and read, it just claims nothing). Flip the switch only in the commit that ships a real
upload. Tests: `menu::phone_panels_tests::the_pause_menu_claims_no_online_saving`,
`menu::phone_panels_tests::the_create_dialog_claims_no_online_saving`,
`world_detail_ui::tests::the_world_page_claims_no_online_saving`.

**Build spec of record**: `docs/superpowers/specs/2026-04-18-pwa-alpha-phase-2.md` §Task 4.

---

#### Current Implementation (Step 11 — Prototype)

The prototype uses a simple format, not the production region-file system described below:
- `worlds/<name>/world.dat` — bincode-serialized metadata (seed, player pos/health/inventory)
- `worlds/<name>/chunks/<cx>_<cy>_<cz>.chunk` — raw LE u16 array (8192 bytes per chunk)
- Save on quit (Escape or window close), load on startup if save exists
- Dependencies: `serde` 1 + `bincode` 1 (not rkyv)
- No compression, no region files, no autosave timer, no CRC, no entity persistence

> **Update (2026-06-03):** the prototype has since grown a periodic autosave and full
> block-entity persistence (the `WorldSave` struct then carried 33 fields; as of 2026-10-04 it has 52 — chests,
> furnaces, vendors, tip-jar escrow, plots, villages, raids, bounties, wallpaper
> overlays, …). Old-save loading is now **backward-compatible for appended fields**
> via the tolerant positional decode described in §8.4 — older saves no longer fall
> through to the lossy `LegacyWorldSave` path. The single shared restore step
> (`save::apply_world_save_state`) is used by every load path (manual load, autosave
> crash-recovery, WASM/cloud) so they cannot drift.

> **Update (2026-06-10 — Rail Freight Phase 1):**
> - **`genesis:track` block — id 260.** Non-solid, transparent, flat-slab mesh
>   (`non_solid_shape_for` + `emit_small_cube`). `TEX_TRACK = 373`;
>   `texture_count()` bumped 373 → 374. Auto-connects to track neighbours via pathing
>   (no rotation/facing field). Full spec: `docs/foundations/2026-06-09-rail-freight-logistics.md`.
> - **`WorldSave.carts: Vec<SavedCart>`** — new trailing `#[serde(default)]` field,
>   appended in strict adherence to the append-only invariant. `SavedCart` wraps
>   `CartData { cell, came_from, progress, speed, facing, cargo: ChestData }`.
>   Old saves (written before this field) load with `carts == []`; the tolerant
>   positional decode (`read_tail`, §8.4) handles the absent tail gracefully.
>   Carts (entities) were not persisted before this release; track blocks persist via
>   normal chunk data as they always have.
> - **Cart items + hull armour (same-day follow-up, 2026-06-10):** three new `MaterialId`s —
>   `WoodCart=153`, `IronCart=154`, `DiamondCart=155` (`MATERIAL_ID_COUNT=156`; fixes a
>   latent `Bellows=152` gap in the `TryFrom<u16>` table). `CartData` gained a trailing
>   `hull: Hull { Wood, Iron, Diamond }` field (`#[serde(default)]`) — **persisted in the
>   save**, hence `PROTOCOL_VERSION` bumped **45 → 46**. Wire is unchanged (hull not
>   broadcast yet). Breach progress is `#[serde(skip)]` — transient only, no save change.
>   Full detail and recipes: `docs/foundations/2026-06-09-rail-freight-logistics.md`.

This will be replaced by the production format below when multiplayer lands.

### 8.1 Save Strategy: Periodic + On-Demand

Axe'n'Stax uses **periodic autosave** rather than a write-ahead log.

**Rationale**: WAL adds complexity and disk write amplification. For a game with ~20 TPS
tick rate, the volume of block changes per second is manageable with periodic flushes.
Most blocks don't change at all between saves.

**Autosave schedule**:
- DIRTY chunks are saved every **60 seconds** (configurable).
- A save pass iterates all DIRTY chunks in oldest-first order, saving up to 64 chunks
  per tick (rate-limited to avoid I/O spikes).
- On graceful shutdown, all DIRTY chunks are saved synchronously.

**As built:** there is no dirty list. The client saves its whole world every 6,000 ticks
(five minutes), into `autosave/`. It takes one moment of the world between two ticks and writes it
on a thread of its own, so play goes on (§8.4, "The autosave writes on its own thread"). The
dedicated server's periodic save does the same, into the world's own files.

**On-demand saves**:
- Explicit `/save` command triggers an immediate full save.
- Snapshot requests (Section 8.3) trigger a full save first.

**A local save between crafting clicks.** Each local seat without a saved
personal window resumes with its loose items in its own bag. The common
snapshot builder for manual saves, autosaves and browser saves applies Close
to a copy, returning all nine grid cells in row order and then the held stack.
The recipe preview gives nothing. Saving leaves the live screen, bag and
cursor alone. A private Plan keeps its body in the existing saved slot.
If any stack cannot fit, the whole save fails before commit, names the
player who needs space and keeps the previous recovery copy. Make room and
save again. Player 1’s bound `local_personal` record already restores a
complete window, so its bag stays as held. Additional local seats still
return their own loose items. Joined players keep the server’s window rules
(§8.2.1). No field or format revision changes.

The native `save::crafting_tests` fixture exits a private writer process
after both kinds of save with two crafting screens open. The reader checks
both bags, a private Plan, the off-hand and the unclaimed recipe output.
Separate tests cover a partial fit, retry and a bound host with a split seat.

**Emptied chunks must delete their stale file (no resurrection).** Manual
and dedicated saves delete a mined-out section's old file
(`worlds/<name>/chunks/<cx>_<cy>_<cz>.chunk`) so its blocks cannot return on
reload. Only sections whose coordinates the world has read or written and
which were persisted or genuinely edited qualify, including after eviction
(`save::known_empty_chunks`). Native autosaves carry these removals separately
(§8.2). A missing file is already gone. Any other deletion
failure stops the save and restores the previous generation (§8.4).
Regression tests cover both a blocked removal and a successful retry.

**Only changed columns are written (2026-11-09).** A client save includes all
non-empty chunks of each column that differs from generation (`World::saved_chunks`,
§7.5.1). A pristine column has no file and regenerates on load. A world
nobody has changed saves a `world.dat` and no chunk file, and is a saved world
all the same (`world_open::is_new_world` reads `world.dat`). Each native target compares the full encoded record with its own
file, including free-cell bits and authorship. Identical files stay in place.
An autosave remains complete without reading any manual chunks. Dedicated
servers include every held section needed to bind the checkpoint. The browser
still writes a whole archive.

**Save robustness invariants** (engine audit 2026-06-04, A):
- `save_world` / `autosave_world` reject an **empty `players` slice** with an
  `Err` rather than panicking on `player_saves[0]`.
- `restore_inventory` **clamps** each stack `count` to `max_stack` on load, so a
  legacy / hand-edited over-max count can't enter the inventory.
- `sanitize_folder_name` truncates the folder name by **characters**
  (`chars().take(32)`), not bytes — a byte slice panics mid-char on a
  multibyte (accented/CJK) world name.
- **Untrusted cloud/import archives are decompressed under a hard cap.**
  `unpack_world` (the cloud/Stash restore path) gunzips via
  `save::read_bounded(GzDecoder, MAX_IMPORT_DECOMPRESSED_BYTES)` (512 MiB),
  refusing a decompression bomb instead of an unbounded `read_to_end` → OOM.
  The bounded inflated tar transitively bounds every downstream read (tar
  entries + the bincode `world.dat` decode), so a crafted bincode length prefix
  EOFs against the bounded slice rather than over-allocating.

### 8.2 Crash Recovery

**A mined block stays in one place.** For each known removal (§8.1) the native
autosave writes an ordinary all-air chunk to `autosave/chunks/`. The manual
save remains intact. On reopening the autosave, the normal loader marks the
section as persisted and records its coordinates. The next manual save can
then delete the old file in the same transaction that saves the player's
inventory. If the player rebuilt there, the new blocks replace the empty
record. A missing file alone never implies a removal, including in older
autosaves that omitted the evidence. No format change is needed.
Covered by `recovered_mined_section_keeps_one_plank_in_the_bag_even_after_interrupted_supersession`
and `a_refilled_autosave_section_survives_and_unknown_manual_files_stay_untouched`.

Without a WAL, a crash loses unsaved modifications (up to 60 seconds of changes). This
is acceptable for a game -- players are accustomed to periodic save loss.

Mitigation:
- Region files are written atomically: new data is written to a temporary sector, then
  the offset table is updated in a single atomic write. This prevents corruption of the
  region file itself.
- A crash during a save leaves the old chunk data intact (the offset table still points
  to the previous version).
- On startup, a consistency check verifies CRC-32C checksums for all chunk payloads in
  recently-modified region files.
- **Prototype `world.dat` (current alpha):** written **atomically** (temp file → `fsync`
  → rename), so a crash / power-loss / disk-full never leaves a torn `world.dat`. This is
  load-bearing: the positional bincode blob has no length/CRC, and the tolerant decode
  (`read_world_save`, §8.4) cannot distinguish a cleanly-shorter OLD save from a truncated
  NEW one — so a torn blob would silently "load" with its tail (chests, **tip-jar escrow**,
  …) defaulted away. Eliminating torn writes removes that hazard at the source. (Goal 3
  review follow-up; `save::write_atomic`.)
- **Every other prototype file is atomic too, and damage is never papered over**
  (audit 2026-09-27). `world_meta.json`, each `chunks/<cx>_<cy>_<cz>.chunk`, and the
  profile blobs (`profile/skins.blob`, `profile/wardrobe.blob`) are written tmp + rename.
  The native writer syncs `world.dat`, metadata, profile blobs and every changed
  chunk, in a first save (§8.4), a later save and a fork alike. Syncing a folder
  makes its names durable, never what its files hold.
  A write that replaces a file gives the temp
  file the replaced file's mode, and only when the two differ. If the mount refuses that
  change, a world save still goes ahead with a warning; a policy file's write
  (`write_atomic_unique_tmp`) fails instead, so a hand-tightened mode is never loosened. A file that fails to decode is renamed to
  `<file>.corrupt-<unix secs>` (`save::quarantine_corrupt`; never overwritten, a `-<n>`
  suffix on collision) and logged:
  - **`world_meta.json`**: a parse failure is NOT replaced with defaults (that used to
    mean seed 42 + survival + genesis reset, then persisted by the next autosave). The
    meta is rebuilt with the seed from `world.dat` (`WorldSave.seed`) and written back,
    conservatively: `cheats_used=true`, `pure_survival=false`, `genesis_block_found=true`
    (the Genesis Block is one-per-world, never findable twice); `WorldSave` holds no game
    mode / world type, so those default. A tear inside a multi-byte character is recovered
    the same way (bytes are parsed, not `read_to_string`). The Proof-of-Play `pop_secret`
    lives ONLY in this file (never in `world.dat`, which travels inside every export), so
    it is salvaged from the damaged bytes (`save::salvage_pop_secret`: a closed
    `"pop_secret": [32 values 0..=255]`, never all-zero; also read back from a quarantined
    `.corrupt-*` copy when the file is missing) and the world keeps its drop placement.
    Only when the array itself is torn does the rebuilt meta get a fresh random secret,
    written with it so later loads don't roll again; it is never None or zero;
    if `world.dat` can't supply it, the world shows as "world info damaged" in the list,
    `load_world` refuses it, and `save_world_meta` refuses every write while the damage
    stands (`save::try_load_world_meta`).
  - **Chunk files**: a torn chunk still regenerates from worldgen, but the damaged
    original is kept aside so no save can overwrite it.
  - **Profile blobs**: a failed load also blocks every save of that blob for the rest
    of the session, so an empty in-memory wardrobe never replaces the player's skins.
- **Tolerant tail stops at the first failure.** In `deserialize_world_save_tolerant`, the
  swallow-on-error tail fields (from `carts` on) stop at the first field that fails:
  bincode is positional, so the cursor is then misaligned and every later field takes
  its default instead of decoding garbage (`save::TailReader`, logs the failing field).
  Because the next save would then drop those fields for good, the loader first COPIES
  `world.dat` to `world.dat.corrupt-<ts>` (once per session, `save::keep_damaged_copy_once`).
- **Native state lives in a per-user data dir, not the CWD** (audit 2026-09-27;
  `data_dir.rs`): `$AXENSTAX_DATA_DIR`, else `$XDG_DATA_HOME/axenstax` /
  `~/.local/share/axenstax` (Linux), `~/Library/Application Support/axenstax` (macOS),
  `%APPDATA%\axenstax` (Windows). `worlds/`, `profile/`, `texturepacks/`,
  `settings.json` and `my_servers.json` all root there; `AXENSTAX_WORLDS_DIR` still
  overrides the worlds folder alone. Migration: unless the root holds a `.migrated`
  marker, legacy CWD state is COPIED (never moved or deleted; modes kept, 0600 keys stay
  0600) into a staging dir beside the root, the marker written last, then renamed into
  place — so a half-copied root never exists. On failure the staging dir is removed, the
  session runs on the legacy CWD state in place, and the next launch retries. An explicit
  `AXENSTAX_DATA_DIR` is used in place and never migrated into: the dedicated-server
  image sets it to its `/worlds` volume (`tools/dedicated-server/Dockerfile`).

#### 8.2.1 Joiner sidecars commit with `world.dat`

A joiner's sidecar (`joiners/<npub>.dat`) holds what that joiner carries; `world.dat` holds
the chests. The two have to describe the same save, or a world can reopen with an item in
both places or in neither. Neither file's format carries a generation, so the order does the
work (`joiner_stage.rs`). No format changed.

**Commit order** of every world save that holds a joiner's record:

1. Stage: each record into `joiners.new/` (mode `0700`, files `0600`, each fsynced), then the
   marker `joiners.new/world-dat.sha256` (the SHA-256, in hex, of the exact `world.dat` bytes
   about to commit), written last, then the directory and the world folder fsynced. A stage
   with a marker is whole. A host's autosave also tags its stage with
   `joiners.new/autosave`, so identical world bytes cannot make a manual open
   publish an autosave's sidecars. The first primary save, the only save
   staged outside the undo journal, writes `joiners.new/primary` before the
   digest. If it stops before committing `world.dat`, an earlier autosave
   with identical world bytes cannot publish changes made only to visitors'
   bags. Older untagged stages still use the digest alone.
2. Commit the generation as in §8.4. The first save commits at the rename
   of `world.dat`. A later save must also finish its undo transaction.
3. Publish: rename each staged record into `joiners/` (behind the late-save fence), fsync
   `joiners/` and the world folder, then remove `joiners.new/`.

A save with no joiner record to stage creates no `joiners.new/`.

**Choosing a copy after publication.** A native autosave that changes a
joiner record keeps the original manual bytes, or its absence, and the
automatic bytes in `autosave/.joiner-copies`. Repeated autosaves preserve
the original manual baseline. The file belongs to the same undo transaction
as `autosave/world.dat`. It is private (0600 on Unix), checksummed, limited to
64 MiB and 4,096 records and keyed by public key. It stays local and is
excluded from the files copied into forks, exports and handovers.

On opening a world the client or server checks the selected generation
against the recorded SHA-256 digests of the world files. It checks the
affected records, including their personal authority, against the player and
world before changing any. The selected sidecars are restored by durable
replacement or removal. Both choices remain available if that switch stops
halfway. An independently changed record blocks the switch and preserves
both saves. A dedicated server that has since committed a newer manual world
keeps its own sidecars. An older recovery file cannot overwrite them.

Ignoring an autosave, falling back after a damaged autosave or explicitly
discarding it restores the manual records before moving or deleting the
recovery data. A successful superseding save keeps its own new generation.
Worlds saved before this file existed have no recoverable manual baseline.

**Recovery rule** (`joiner_stage::settle`). Before reading a sidecar, roll back
any pending world transaction and discard its stage, even if two world records
have identical bytes. For a stage left after a commit, read the marker and
compare it with the digest of the commit file. A match means the commit happened, so the
publish is finished, after the folder holding the matched file (the world folder, or
`autosave/`) is fsynced: a match proves the rename is visible, not that it is durable, and no
record may be renamed in ahead of the commit it depends on. Anything else (no marker, not a digest, another digest) means it didn't,
so `joiners.new/` is dropped. Both can be cut short and run again. A failed
read of a present marker or commit file, or a failure checking a staged
player file's metadata, stops publication and preserves the remaining stage
for retry. Previously a marker read error after a successful open could drop
the only copy of a committed inventory change. It runs:

- in `world_open::open_world`, once a copy has opened, against that copy: `world.dat` or
  `autosave/world.dat`. A stage for the autosave is dropped when `world.dat` opens instead (the
  autosave was ignored or failed to load), which is then the older save with its older records.
  A world still new has no load and no sidecars to read: its next save drops the stage;
- at the start of every save, and again straight after a commit (either file counts);
- before `load_joiner`, so a pending publish settles before the next admission.
  Disconnect itself changes no files.

Only regular files named `npub1*.dat` of at most the sidecar size bound are published.
`personal_adapter::generic_copy_guard` also reads the stage, so a bound record there still
stops a generic copy of a world not opened since the crash. `eligibility::saved_record_keys`
refuses a handover while a stage is there. A retired world is never settled (`open_guard`).

**Each save path:**

| Path | Commit file | Refused record |
|---|---|---|
| `GameServer::try_save` (dedicated server, `--keep-world`, role cut) | `world.dat`, first save included | Refuses the save before anything is touched; nothing is published |
| `save_live_world` (a host's save, through `GameServer::save_with_joiners`) | `world.dat`, first save included | Refuse the entire save before any new world changes or joiner writes |
| A host's autosave (`background_save.rs`, or `save_with_joiners` in a world too large to copy) | `autosave/world.dat` | Refuse the entire autosave and report the error |

Failing to write the stage itself stops the save before its commit on every path.

**The Keep checkpoint's manifest** (Keep slice 2b) is true of the disk straight after a commit,
and stays so: `StoredRecords::note_joiner` runs as each record lands in `joiners/`, never at
staging. `try_save` returns `Ok` only once the publish has finished, and a runner persists
and then checkpoints only after `Ok`, so step 3 is behind every checkpoint. After a crash in steps 2-3,
the load settles first and `scan_joiners` reads the result. A checkpoint older than that commit
is refused as it is for any later save. A persist also re-reads `world_meta.json` for its digest
(`StoredRecords::note_meta`, its stored bytes with the PoP secret's value cut), as does the end of
a load, after the torn-meta rebuild, and likewise `world.dat` (`StoredRecords::note_world_dat`,
its stored bytes, one digest per fixed 64 KiB piece, with the file itself still written whole), which
binds every table of the save. A read that fails there makes the next `checkpoint` an error (Spec 01
§4.1.5); a normal save only logs it. A server's `try_save` sorts the rows
it takes from hash maps and entity queries (`WorldSave::sort_unordered_rows`), which changes no
format and no reader, so that the same tables are the same bytes. A Keep restore runs none of this
section's or §8.4's recoveries: it reads what the checkpoint binds and writes nothing, and its
persist settles anything left over (Spec 01 §4.1.5). A world run as an authority also holds an
`authority/` folder of records only `GameServer::persist_authority` writes. It is no part of the save
format: no reader of a save opens it, and a world never run as an authority doesn't have one.

**When a verified player leaves.** After settling death, shield wear and
outstanding grants, `HostedServer::release_slot` captures the effective
window, obligations, vitals and projected personal progress in memory. A
Plan keeps its marker and development state. The operator holds these
records by verified public key in the running world (`joiner_save/departures.rs`).
Guests, local seats, rejected joins and Keep seats awaiting reattachment
create no such record. No new player data leaves the machine.

Each live verified remote reserves one place. Together with departed players
the limit is 256 identities, at most 64 KiB per encoded record (16 MiB
total). A new verified identity at capacity must wait for a save. A returning
identity retains its place. A capture that cannot round-trip keeps the
original disconnected seat and connection generation for a retry, preventing
reuse or publication of a stale bag. Conflicting identities refuse a save.
If a departure itself violates the reservation or collides with an existing
departure, the session cannot save or admit another verified player. Reopen
the last complete save in that case.

Ordinary first reads and pending reads both require a bounded regular
file. If an existing file cannot be read at all, it might contain a
bound record. The host preserves it and refuses that admission.

Every attempted return or disk save of a pending player rechecks the
previous record and its authority. A visitor may have left before
their first sidecar existed. A present file must be a bounded regular
record and any existing binding must agree. Imported participants still
need their proof and durable record, including the original seed where
applicable. A read error, damaged record or conflicting binding refuses
that attempt. The host can retry after restoring the original file. A
failed **initial** read has no such trusted record in memory. Refuse
admission for that player until the host reopens the world (§04, OC).

The ordinary identity, authority and admission checks still apply. Only
`JoinAccept` transfers the pending record to a new live seat. A refused join
keeps it pending. Manual saves, host autosaves, dedicated saves, the clean
shutdown save and authority persistence all stage pending and live players
together. They release pending records only after successful commit and
publication. A save that finishes while play goes on releases a player only if the
record still held is the one it saved (`departures_saved`). Someone who left after the
rows were taken, or returned and left again, stays for the next save. A failed attempt
can be retried. A lending host uses its own
world and ECS, even between ticks. A fresh Keep checkpoint and handover
wait for pending records to be saved. Handover then checks the saved
participants for consent as usual.

A crash before the next commit reopens the previous world and bags together.
Unsaved progress can still be lost. Keep the complete saved world directory
for a backup, including its recovery files. Generic exports omit private
sidecars. Personal records can hold only a marker for a private Plan. Each
player should also back up their own `plan_store` folder privately, including
its held marks. A retained world can prove its owner on another installation
and still lack that drawing. The Plan body and public mark do not restore a
signing secret. See [host succession](../testing/host-succession.md).
The change cannot repair a split created by an older build.
Regression coverage includes `hosted_server::departure_tests`,
`joiner_save::departures::tests` and
`disconnected_rows_survive_refusal_and_retry_in_every_world_writer`.

### 8.3 Atomic Snapshots

For the production tier, the platform supports **atomic world snapshots** for backup and
world cloning.

**Filesystem backend**:
1. Trigger a full save (all DIRTY chunks flushed).
2. Create a snapshot directory.
3. Hard-link all region files and metadata into the snapshot directory (instantaneous
   on most filesystems, no data copy).
4. Future writes to the original region files use copy-on-write at the sector level
   (write new sectors, update offset table) so the snapshot's hard-linked files remain
   untouched.

**S3 backend**:
1. Trigger a full save.
2. Copy all S3 objects to a snapshot prefix using S3 server-side copy (fast, no data
   transfer).
3. Record the snapshot manifest (list of objects + their ETags) for consistency
   verification.

**Snapshot metadata**:

```rust
struct SnapshotManifest {
    /// Unique snapshot ID.
    id: Uuid,
    /// Timestamp of snapshot creation.
    created_at: u64,
    /// World format version at time of snapshot.
    format_version: u16,
    /// World seed.
    seed: u64,
    /// Number of region files.
    region_count: u32,
    /// SHA-256 of the concatenated CRC-32C values of all chunks (integrity check).
    checksum: [u8; 32],
}
```

### 8.4 Format Versioning

The world format version is stored in three places:
1. The world metadata file (Section 9).
2. Each region file header (Section 4.2).
3. Each snapshot manifest.

**Version numbering**: Simple incrementing `u16`. Current version: 1. (Design, for the
production region format. The as-built prototype `world.dat` carries its own `u32`
format version in a trailing footer — see the bincode note under Migration strategy.)

**Compatibility rules**:
- The engine MUST be able to read any format version <= its built-in version.
- The engine ALWAYS writes the latest version.
- When reading an older version, chunks are lazily upgraded: on load, the old format is
  read; on next save, the chunk is written in the new format.

**Decoding is bounded by the file (2026-11-02).** A world file is untrusted input: an
imported `.axeworld`, an `.axeprofile`, a dedicated server's boot. bincode's reader path
allocates a string's claimed length before reading it, so every streamed field of
`WorldSave` goes through `save::decode_bounded`, which limits the decode to the bytes
left in the file. A length past the end is `ErrorKind::SizeLimit`, an ordinary decode
error handled as a torn field. The options (`with_fixint_encoding`,
`allow_trailing_bytes`) are bincode's defaults, so the encoding is unchanged and this is
not a format change. The legacy fallback decodes from a slice, which checks a length
against the slice before allocating.

**Migration strategy**:
- Minor changes (new fields appended): Same version number.
  - **rkyv (production region format):** rkyv's backward-compatible patterns.
  - **bincode (prototype `WorldSave`, current alpha):** `#[serde(default)]` is
    **inert** on this positional, non-self-describing format — an older save that
    lacks a newly-appended field hits EOF mid-struct and the derived `Deserialize`
    fails the *entire* load (it cannot tell "field absent" from "stream ended").
    The alpha mechanism is therefore a **tolerant positional decode**
    (`save::read_world_save` → `save::deserialize_world_save_tolerant`): the required
    field prefix (`seed`..`inventory`) is read strictly, then each appended
    `#[serde(default)]` tail field defaults to empty if the older stream ends before
    it. This delivers the "MUST read older versions" rule above for **append-only**
    changes — the only kind `WorldSave` has ever had. **Invariant: `WorldSave` fields
    may only be APPENDED, never reordered / removed / retyped.** The decoder's struct
    literal lists every field, so a new field that isn't added to it is a compile
    error (it cannot silently drift). Full rationale + the cloud-save blast radius:
    `docs/foundations/2026-06-03-old-save-data-integrity.md`.
  - **Forward compatibility — the format-version footer (gap-audit T1-7, 2026-10-06).**
    The tolerant decode alone let a build open a save from a *newer* build (unknown
    trailing fields ignored) and then silently drop the newer fields on re-save — an
    AppImage rollback lost data. Every `world.dat` is now written as
    `bincode(WorldSave) || format_version: u32 LE || b"AXSAVEv1"`
    (`save_format::encode_world_save`, the one encoder: native save, autosave, the
    dedicated server's `GameServer::try_save`, and `world_archive::pack_world` for
    web / cloud / `.axeworld` / `.axeprofile` / replay).
    - **A footer, not a header**: builds from before the footer already ignore
      unknown trailing bytes, so they keep opening new saves exactly as before (no
      worse), while every build from now on can read the version. A header would
      have made new saves unreadable to shipped builds, and a 4-byte header magic
      collides with a legacy save's leading `seed: u32`; an 8-byte trailing magic
      at the very end of a footer-less save is not a realistic collision.
    - **`SAVE_FORMAT_VERSION`** = `WORLD_SAVE_FIELD_COUNT` (72 since `crop_clocks`, 71 from the Libraries' `library_shelves` field, 70 from Tier 3 books' `sign_writers` field, 69 from Tier 3 S9-2's `works` field,
      2026-11-24: `quest_world` was 54, `worldgen_version` 55, `authority_clock` 56,
      `block_authors` 57, `region_use` 58, `plan_builds` 59, `plot_succession` 60, `site_boards` 61,
      `weather_clear_until` 62, `player_offhands` 63, `places` 64, `plan_keep` 65, `plan_makers` 66, `plan_marks` 67, `gates` 68, `works` 69, `sign_writers` 70, `library_shelves` 71, `crop_clocks` 72) +
      `SAVE_LAYOUT_REVISION` (20) = 92.
      The current `SAVE_FORMAT_VERSION` is `92` (a test, `save_format::tests::spec_02_states_the_current_save_format_version`, fails if this sentence and the constant disagree, so a bump must edit this line). Two tripwire tests stop drift: serde's field list
      for `WorldSave` must equal `WORLD_SAVE_FIELD_COUNT` (so appending a field
      without bumping the version fails), and the tolerant reader must consume every
      byte of a current save (so a field listed in its struct literal without a read
      fails). Incompatible nested changes are invisible to both tripwires. Bump
      `SAVE_LAYOUT_REVISION` by hand for new fields or variants inside a saved type,
      retypes and ids that older builds would discard.
    - **Field 72, `crop_clocks` (format 92, 0.11.0).** Appended after `library_shelves`.
      A position-sorted `Vec<(i32, i32, i32, u8)>` holds one row per timed, immature
      crop. The high three bits of the byte select the planting's duration and the
      low five hold the number of checks completed in its current stage plus one
      (Spec 05 §3.9). Only a valid clock for the actual crop stage is restored.
      A generated crop keeps its column in the save from its first timed check.
      An older save has no clocks. Its crops resume from their visible stage,
      ignoring any stale facing bytes in `block_meta`. Archives, exports, forks and
      handovers retain the clocks. Visitors only receive visible stage changes.
      The wooden and iron scythes share `ToolType` index 15 following Grappling Hook at 14.
      The field count increase protects that new variant in the same release, so
      layout revision 20 stays fixed. Footer 91 has exactly 71 fields and 92 has 72.
      The local reader accepts 0.10.0 worlds (footer 91). Back up the whole world
      before opening it because even an autosave can write 92. Restore the backup to
      return to 0.10.0. A multiplayer handover needs an exact current footer.
      The horizontal facing in saved block metadata fixes each hand-placed furnace's
      front. Both lit states use the same direction. Unmarked furnaces face north.
    - **Layout revision 5 (format 61, living world S3, 2026-11-08): block ids 373..=375.**
      `FEAST_TABLE` (373), `FEAST_MARKER` (374) and `COMMONS_STONE` (375) follow the
      building variants (320..=372). Like revision 4, a build that does not know a block id
      reads it back as AIR (`BlockRegistry::get`), so the version moves for every world
      this build writes and older builds take their "needs a newer version" refusal. No
      `WorldSave` field was added (the field count stays 56; `FOOTER_FIELD_COUNTS` gains
      `(61, [56])`). A Feast Marker's guest count (0-255) is its `block_meta` byte, which
      is already saved and already carried by chunk files' side data and the chunk push;
      no generic code reads that byte for this block. Commons areas are stored nowhere:
      they are found by scanning loaded chunks for the stone. See
      `docs/superpowers/specs/2026-11-08-living-world-tier1.md` §3, §4.
    - **Who placed a block is saved (format 62, living world Tier 2 S2, 2026-11-09).** Field 57,
      `WorldSave.block_authors: Option<authorship::SavedAuthorship>`, is
      `{ keys: Vec<AuthorKey>, chunks: Vec<(cx, cy, cz, Vec<(cell: u16, author: u16)>)>, starters: Vec<(x, y, z, author: u16)> }`.
      `AuthorKey` is `Local(u8 seat)` or `Npub(String)`; `cell` is the chunk's flat index
      (`x + 16 z + 256 y`); `author` indexes `keys`; `starters` names who started each Plan build in
      progress, by anchor. Rules: (1) *absent means anonymous*: a save without the field, a world with
      nothing recorded (written as `None`, so such a world's bytes are as before plus one tag byte), a
      guest's block and every block placed before the field have no author; (2) *canonical*: the keys are
      sorted and only the used ones are kept, chunks and cells are sorted, so the same world is the same
      bytes (the Keep checkpoint binds `world.dat`, `sim_digest` digests the same form); (3) *the placed bit
      owns it*: an entry exists only for a cell whose placed bit is set and which holds a block.
      `World::set_placed` (any call, `true` included; a piston or a fall reads the author first and records it at the new cell after the call, so a moved block carries its author, Tier 3 S2) and
      `World::set_block(.., AIR)` are the funnel; a restore drops any
      entry whose bit is clear or whose chunk is gone (the chunk files and `world.dat` are written
      separately, so a crash can leave the record newer than a chunk); (4) *never a refusal*: a present
      but invalid record (an unknown key index, a cell past 4095, a repeated cell, a repeated key) is
      dropped with a `log::warn!`; (5) *bounds*: at most 4096 entries a chunk and 65,535 keys; past them a
      new placement is anonymous. Never on the wire (no packet carries an author, no protocol change), and never in a shared file:
      `world_archive::pack_world_for_export` writes `None` and `unpack_world_for_import` drops an incoming table.
      Written from `World.authors` by every writer (a world is always passed), so it needs no extra
      argument the way the clock does. A handover's transfer copy maps the source's seat 0 to its npub and
      makes any other seat's blocks anonymous (`SavedAuthorship::neutralise`), and the checkpoint refuses
      a copy that still names a seat. `FOOTER_FIELD_COUNTS` gains `(62, [57])`. See
      `docs/superpowers/specs/2026-11-09-living-world-tier2.md` §2.
    - **Layout revision 6 and the use record (format 64, living world Tier 2 S3, 2026-11-09).** Block id
      376, `WORN_PATH` (grass walked over often; dirt on every face; breaks to dirt; never "placed", so it
      carries no author), follows the Commons Stone, so the revision moves 5 to 6 for the reason revisions
      4 and 5 did (an older build reads the id as AIR and saves the hole back). Field 58,
      `WorldSave.region_use: Option<use_record::SavedRegionUse>`, is
      `{ lived_day: u32, last_world_day: Option<u32>, regions: Vec<((cx: i32, cz: i32), RegionUse)> }` with
      `RegionUse { days: u16, last_day: u32, nights: u16, last_night: Option<u32> }`: per bloom region (a
      chunk column) the lived days a player was present, the lived day of the latest use, the nights slept
      in a bed there and the night-calendar number of the latest of them. `lived_day` is a world-level
      counter that goes up by one the first time a player is present on a new world day (the night
      calendar's number, `last_world_day`), so an idle server, `/time` and a bed cannot age a place (T6).
      Rules: (1) *absent means unused* (an older save, or a world nobody has played since: written as
      `None`); (2) *canonical*: regions sorted, so the same world is the same bytes (the Keep checkpoint
      binds `world.dat`, `sim_digest` digests the same form); (3) *never a refusal*: a row used in the
      future of its own record (`last_day > lived_day`), a repeated region or a row past the 16,384-region
      bound is dropped with a `log::warn!`; (4) *no identities*, so a handover's transfer copy keeps it as
      it is and an export carries it; (5) never on the wire. The partial footfall counts that wear grass
      into a path are NOT saved (`World.path_wear` is runtime only, capped at 16,384 cells). Footer
      arithmetic: field count 58 + revision 6 = 64; **there is no footer 63** (S3 moved both terms at
      once), and `FOOTER_FIELD_COUNTS` gains `(64, [58])`. See
      `docs/superpowers/specs/2026-11-09-living-world-tier2.md` §3.
    - **Plan build counts (format 65, living world Tier 2 S4, 2026-11-09).** Field 59,
      `WorldSave.plan_builds: Option<plan_builds::SavedPlanBuilds>`, is
      `{ rows: Vec<(content_hash: [u8; 32], built: u32, built_from: u32)> }`: per Plan design (the
      `plan::content_hash` its derivation chain already carries) the times it was built in this world and the
      builds of designs derived from it. No block was added, so the layout revision stays 6; footer arithmetic
      is field count 59 + revision 6 = 65, and `FOOTER_FIELD_COUNTS` gains `(65, [59])`. Rules: (1) *absent
      means nothing built* (an older save; an empty table is written as `None`); (2) *canonical*: rows sorted
      by hash, so the same world is the same bytes (`sim_digest` digests the same form); (3) *never a
      refusal*: an all-zero row, a repeated hash or a row past the 8,192-row bound is dropped with a
      `log::warn!`; the live table evicts its least-counted row when a new design arrives at the bound;
      (4) *no identities*: a handover's transfer copy and an export both keep it as it is; (5) never on the
      wire. See `docs/superpowers/specs/2026-11-09-living-world-tier2.md` §4.
    - **Last seen and passed-on Plots (format 67, living world Tier 2 S5, 2026-11-09).** Field 60,
      `WorldSave.plot_succession: Option<succession::SavedSuccession>`, is
      `{ last_seen: Vec<(npub: String, unix_secs: u64)>, passed_on: Vec<(i32, i32, i32)> }`: when each owner of a
      joiner's Plot (a `PlotOwner::Npub`) was last in the world by the wall clock, and the markers of Plots that
      have passed on to a Commons. No block was added, so the layout revision stays 7; footer arithmetic is
      field count 60 + revision 7 = 67, and `FOOTER_FIELD_COUNTS` gains `(67, [60])` (footers 65 and 66 were
      written with 59 fields and still load, with no table). Rules: (1) *absent means nothing recorded* (an older
      save; an empty table is written as `None`); (2) *canonical*: rows sorted by npub, markers sorted, so the
      same world is the same bytes (`sim_digest` digests the same form); (3) *never a refusal*: an empty or
      over-long (> 128 byte) npub, a repeated npub or marker, or a row past the 4,096-row bound is dropped with a
      `log::warn!`; (4) *only Plot owners have a row*: the next check prunes a row whose npub owns no Plot, and an
      owner with no row is stamped "now" the first time the table is checked, so an upgraded world never passes a
      Plot at once; (5) *identities and times*: an export (`pack_world_for_export`, which the web Backup download
      also takes) and an import both drop the whole field, a handover's transfer copy keeps it, and it is never on
      the wire or shown. See `docs/superpowers/specs/2026-11-09-living-world-tier2.md` §5.
    - **World export scrub (slice S0, no save or wire number moves).** `world_archive::pack_world_for_export` is the
      one export funnel (native Save-As, the transfer folder, replay snapshots, the web Backup download and profile
      export). It calls `world_export::scrub_for_export`: first the Plan author preflight, which refuses the export
      (`Err(world_export::PLAN_AUTHOR_REFUSAL)`, nothing packed) when any `PlanData` or `DerivationLink` the save
      holds, in any item stack (a grave's whole saved list, 36 or 37 entries), laid blueprint, latent print,
      construction anchor, plaque chain or steed pack, names an author; then the scrub, which clears
      `WorldMeta.owner_pubkey`, `published_to` and `world_override` and hands every Plot, Vendor, Tip Jar, Auction,
      Market Hub, pet, kept steed, legacy pet in a player row and builder credit to local seat 0 (an Auction's standing
      bid is removed), beside the existing `pop_secret`, `block_authors` and `plot_succession` strips. Both walks
      destructure `WorldSave` with no `..`, so a field added later must say whether it names anyone. Free text and
      pictures a player made travel as they are. `unpack_world_for_import` is unchanged except that, since Tier 3 S6a, it washes field 65 (the keep, below). The importer's first
      signed-in save claims the unowned world (`WorldMeta::claim_owner`).
    - **Import scrub and intake bounds (the 2026-12 security review; no save or wire number moves).**
      - *Owners (B7).* `unpack_world_for_import` now runs the export's owner mapping on every file it reads
        (`world_export::scrub_owners`: every Plot, Vendor, Tip Jar, Auction, Market Hub, pet, kept steed and builder
        credit to local seat 0, an Auction's standing bid removed) and clears `owner_pubkey`, `published_to` and
        `world_override` (`world_export::scrub_meta_for_import`). Every share path already does this on the way out,
        so a file still naming an owner is hand-made; the owner's own copies (a world folder, the web record, the
        Stash blob) are never imported, so nothing of theirs changes.
      - *Archive members (B1).* The import reads a tar member only when it is a plain file: a GNU sparse member
        (type `S`, which tar expands into zeros the archive does not hold) refuses the whole archive
        (`world_archive::SPARSE_MEMBER_REFUSAL`), any other non-file entry is skipped unread, and every member read
        shares one budget, `MAX_IMPORT_DECOMPRESSED_BYTES`. The handover checkpoint reader already read raw members.
      - *Rows that become live objects at entry (B3, B4, E1 section 4).* `save::read_world_save` (every load, import
        and web open) and the handover receiver (`washed_world_dat`) run `save::cap_entry_rows`: at most
        `MAX_SAVED_PLAYERS` (4, the seats a computer has; `player_offhands` likewise) player rows, at most
        `exhibit::MAX_EXHIBITS` (1024; `/exhibit place` refuses past it; a received world's extras are dropped
        the same way, not refused, and the next save makes that permanent) exhibits, at most `MAX_SAVED_CARTS` and
        `MAX_SAVED_PETS` (4,096 each, second round: both become live entities at entry) carts and tamed creatures, and
        no construction anchor whose Plan fails `plan_wash::anchor_plan_is_sound` (sound, within the keep's 1 MiB
        encoding cap, and no more cells than its volume). Rows past a bound are dropped and logged; a dropped anchor
        returns nothing. Every Plan the game builds from passes (captures are at most 32 a side; files, schematics
        and copies are checked sound; the shipped Plans are tested).
      - *Construction sites together (fix round 3, DECIDED).* All of a world's sites hold at most
        `save::MAX_ANCHOR_CELLS` Plan cells together (262,144, eight full 32-cubed Plans), so a hand-made world with
        hundreds of large sites cannot stall every tick (each building site's cells are ordered again each tick).
        The bound is the game's own maximum: every start refuses a build that would pass it
        (`plan::sites_have_room`), a local or Work start with `BuildStartError::SitesFull` ("This world has as many
        builds going as it can hold. Let one finish first."), a joined auto-build with the existing `InAMoment`
        note (no wire change), and a Builder at its site waits (its commissioner can still cancel). The read
        (`cap_entry_rows`) keeps every sound site, so an import or a handover keeps them; the restore
        (`restore_world_save_state`) counts only the sites it keeps, in the save's order, and sets aside a site past
        the bound (only a world written before the start refused more holds one): it is not restored, and its paid
        materials (`locked_materials`) go to the runtime-only `World::site_spills`, which the machine sweep puts
        down at the anchor on the first tick the world is live, on every path (`plan::drain_site_spills`). Nothing
        is lost; the site itself is gone after the next save.
      - *Containers and the decode budget.* `cap_entry_rows` also cuts every container to the slots the game makes
        for it (a chest, a cart's cargo and a `Steed2` pack to `ChestTier::slots`, at most 72; a dispenser to 9; a
        grave to `GRAVE_SLOTS`), so no live container carries a slot index past one byte into the window wire. Every
        `world.dat` decode (the tolerant positional reader's fields and the legacy fallback) runs through
        `charged_decode`, the handover checkpoint's element-charged decoder, moved out of `handover/checkpoint` so
        both use it, against `save::WORLD_DECODE_RESIDENT` (1 GiB for the whole decode), so a small file of empty
        slots is refused rather than decoded to gigabytes. **Second round (DECIDED): only what allocates is
        charged.** A sequence element is charged its size in memory times `scale` (at least one byte, so a
        zero-sized element still costs), a map key or value its size times `scale` plus `node`; a string or byte
        buffer its length. The fields of a struct, a tuple, a tuple struct and a struct or tuple variant live inline
        in their parent, so they are never charged as elements, although bincode reads them as a sequence, and
        neither is a newtype's value. (The first cut charged every field as an element on top of the element that
        held it, so a full chest slot charged about 2.4 KB and an honest world near 6,000 full Satori chests was
        refused as corrupt.) Rates: `Budget::WORLD` = twice the size, 32 bytes a map entry, nothing more a
        sequence element; the handover reader keeps `Budget::CHECKPOINT` (four times the size plus 128 bytes for
        either) and its own 128 MiB. Tested: a dense honest `world.dat` of about 60 MiB (20,000 chests two thirds
        full, 20,000 signs and their writers, 1,024 exhibits, a million block-state rows, about ten million
        authored cells, real chunk files) opens inside the budget
        (`save::book_save_tests::a_dense_world_near_the_save_guard_opens_inside_the_budget`). **Known limit (as first found, since fixed):** an
        item slot used to occupy 208 bytes in memory (an `Item` held a `PlanData` inline), so a slot cost about
        416 bytes of budget and about 50,000 chests passed 1 GiB. Plan and Book bodies are now boxed: a slot is 24
        bytes (see "The size of an item", §8.4 end), and the boxed body is charged on its own.
      - *Too big to open (second round, DECIDED).* A decode that runs past the budget is
        `WorldSaveError::TooBigToOpen` ("This world needs more memory to open than this version of the game allows,
        so it was not opened. Nothing in it was changed."), never "damaged" or "corrupt", never part-read and never
        the legacy fallback. The save guard (`save_format::check_world_dat_size`) runs the same charged decode on
        the exact bytes a writer is about to commit (`save::world_dat_too_big_to_open`) and refuses one the opener
        would refuse ("This world is too big to save. It would need more memory to open than the game allows.
        Nothing was written"), so every `world.dat` the game writes under the 64 MiB guard also opens. Bytes that do
        not decode at all are left to the size check (only a writer's test input is like that). **Fix round 3:** the
        decode runs once per save, in the one writer that commits the bytes (`save_transaction::write`,
        `write_first_save`, a fork's, a snapshot's); a preflight on the game or tick thread (`ready_autosave`, a
        host's `check_world_save_size`, a server's `ready_save`, `save_world_at`, `write_world_folder`) checks the
        length only (`save_format::check_world_dat_len`), so a background autosave decodes on its save thread. A
        decode refusal found in the writer leaves at most a joiner stage for a `world.dat` that never committed,
        which the next settle drops. A per-byte bound on the charge was not taken: one byte of an empty slot charges
        about 416, and a zero-sized element charges with no bytes at all, so no useful size can skip the check.
        Pinned by `save_guard::the_guard_decodes_once_per_save_and_never_in_a_preflight`.
        Too big to open is never treated as damage by an opener either (fix round 3): `world_open::open_world` refuses
        the world when its newer copy (`world.dat` or the crash-recovery autosave) is too big, rather than opening the
        older one in its place (whose next save would overwrite the newer), and copies nothing aside; an archive
        import says `TOO_BIG_TO_OPEN`, not "damaged"; `save_format::unopenable_message` keeps those words.
      - *Exhibit pictures (B4).* Exhibits showing one picture share one texture (`game_loop::renderable_exhibits`
        keys the id by the sanitised `image_ref`), each picture is decoded once through `image_bounds` (at most
        8192 a side and 320 MiB a decode since the second round, so any 8-bit picture within the side limit, a 48
        megapixel phone photo among them, decodes; and only PNG, JPEG, WebP and GIF, the formats the game, its
        studio and skin editors write: any other format is refused before a decoder sees it), drawn at no more than its share of a 64 Mi-pixel world budget
        (`exhibit::PictureBudget`, 4096 x 4096 at most each), and decoding stops after 1 Gi pixels a world. A picture
        past that hangs the game's missing-picture look (the renderer's grey stand-in, `exhibit::missing_picture`) at
        the artist's size, and the log says so once a world entry (fix round 3). The web build's postcards and
        texture packs decode through `image_bounds` too (`postcard::decode_png`, `texture_packs_web`).
      - *Handover tables (E1 section 3).* The handover receiver now runs `plan_tables::scrub_for_import` as an
        import does: no maker row arrives (a source host could otherwise name anyone as a design's maker or a mark's
        holder), and only marks that verify against their design hash. The source's own "Drawn here by" credit goes
        too, from the received world and from the source's retained copy (both are made by this transform): a plaque
        there names no maker until someone shows the mark again.
    - **Layout revision 7 and the Blighted Crop (format 66, living world Tier 2 S8, 2026-11-09).** Block id
      377, `BLIGHTED_CROP` (a crop taken by blight: a plant, non-solid and transparent, on the
      wheat stage-2 texture layer, drawn ash grey since 2026-11-12, Spec 03 §7.5a; breaks to nothing; never "placed", so it carries no author), follows the
      Worn Path, so the revision moves 6 to 7 for the reason revisions 4, 5 and 6 did (an older build reads
      the id as AIR and saves a hole in the field). No `WorldSave` field was added: the crop kind it came
      from rides the existing sparse `block_meta` byte at its cell (`blight::CropKind` index 0..=9: wheat,
      carrot, potato, corn, papyrus, cotton, hemp, cornflower, field poppy, buttercup), so it saves and
      reloads with the world and reaches joiners in `BlockChange.meta` and the chunk push. A meta byte
      naming no kind is read as a blight that spreads to nothing. Footer arithmetic: field count 59 +
      revision 7 = 66; `FOOTER_FIELD_COUNTS` gains `(66, [59])`; a world written at footer 65 still opens.
      The block is kept out of the creative inventory and picks nothing (`pick_block::PICKS_NOTHING`). See
      `docs/superpowers/specs/2026-11-09-living-world-tier2.md` §8.
    - **Layout revision 8 and the Commons Shelf (format 68, living world Tier 2 S6, 2026-11-09).** Block id
      378, `COMMONS_SHELF` (a chest-sized container anyone may put into or take from: no owner, no lock; a
      chest's top over crafting-table boards, existing texture layers only), follows the Blighted Crop, so the
      revision moves 7 to 8 for the same reason as 4 to 7. No `WorldSave` field was added. Its contents are an
      ordinary chest block entity (`BlockEntityData::Chest`) with `ChestData.tier = ChestTier::Shelf`, a variant
      APPENDED after `Satori` (serde and the container wire both encode the variant index), 27 slots; they save
      and reload with the world exactly as a chest's do. Its state byte rides the existing sparse `block_meta`
      at its cell: the low seven bits are how full it is (0..=127, the share of slots holding anything,
      rounded) and the top bit says it has been looted (`shelf.rs`). The byte is the authority's, kept true
      by the shared machine phase (`sim_machines::step` calls `shelf::tick` each beat, which writes a byte only
      when it differs), so a save carries the byte the world last had. Per-shelf "fill at the start of the
      world day" is runtime only and is not saved: after a reload a day begins at whatever the shelf holds. The
      block's meta byte is cleared (and its day mark dropped) by `World::set_block` whenever the block leaves
      the cell. A chunk keeps a maintained count of its shelves (like pistons, hoppers and Commons Stones), so
      the sweep and bloom's region scan read only the chunks that hold one. Footer arithmetic: field count 60 +
      revision 8 = 68; `FOOTER_FIELD_COUNTS` gains `(68, [60])`; a world written at footer 67 still opens. See
      `docs/superpowers/specs/2026-11-09-living-world-tier2.md` §6.
    - **The Site Board and field 61 (format 69, living world Tier 2 S7, 2026-11-09).** Block id
      379, `SITE_BOARD` (a crew's job list; the Bounty Board's texture layer; drops itself; mined with an
      axe like planks), follows the Commons Shelf at 378 (above), so the revision stays 8 (an older build would read
      the id as AIR and save a hole, the reason for revisions 4 to 8). Field 61,
      `WorldSave.site_boards: Option<site_board::SavedSiteBoards>`, is
      `{ boards: Vec<((x, y, z): (i32, i32, i32), Vec<(job: u8, done: bool)>)> }`: each board's tasks in
      order, at most 8, a job being a number from the fixed list (`site_board::Job`, APPEND ONLY: 0 plant
      trees, 1 build walls, 2 build a roof, 3 dig a well, 4 light the way, 5 make a garden, 6 bring food,
      7 gather wood, 8 clear the ground, 9 build a bridge, 10 fence the animals, 11 decorate). There is no
      free text (T9). Footer arithmetic: field count 61 + revision 8 = 69; `FOOTER_FIELD_COUNTS` gains
      `(69, [61])` (footer 68, the Shelf's, keeps its row with 60 fields; a world written at footer 67 or 68 still opens, with no
      boards). Rules: (1) *absent means no lists* (an older save; a world where no board holds a task is
      written as `None`); (2) *canonical*: rows sorted by cell, an emptied board is not written, so the same
      world is the same bytes (`sim_digest` digests the same form); (3) *never a refusal*: an unknown job
      number is dropped, a list past 8 is cut, a repeated cell is ignored, each with a `log::warn!`;
      (4) *the block owns it*: `World::set_block` removes a cell's list when the cell stops being (or starts
      being) a Site Board, so a break by any seat, a joiner's edit, a received change or a blast takes the
      list and a board put back starts empty; a list on a cell that is no board is never shown;
      (5) *no identities* (a job is a number, a tick a bool): an export and an import keep it, a handover's
      transfer copy keeps it; (6) it reaches joiners as a block view (`BlockView::SiteBoard`, Spec 04), never
      in the save a joiner holds. The once-a-day bloom surge table (`World.site_board_days`) is runtime only.
      See `docs/superpowers/specs/2026-11-09-living-world-tier2.md` §7.
    - **Layout revision 9 and the hand lantern (format 72, off-hand plan slice 4, 2026-11-13).** Block id
      380, `LANTERN` (`lantern.rs`; non-solid and transparent like a torch; light 15; drops itself; broken in
      about a third of a second by hand), follows the Site Board at 379, so the revision moves to 9 (an older
      build would read the id as AIR and save a hole, the reason for revisions 4 to 8). No `WorldSave` field was
      added: whether a placed lantern hangs rides the existing `block_meta` byte (state bit 0, `meta::state`,
      stamped by `placement_meta::placement_meta` when the click was on the underside of a block), and a
      lantern in a hand or a chest is an ordinary `Item::Block(380)`. Footer arithmetic: field count 63 +
      revision 9 = 72; `FOOTER_FIELD_COUNTS` gains `(72, [63])` (footer 71, this branch's own before the
      bump, keeps its row with 63 fields; a world written at footer 70, the 0.2.37 release's, or 71 still opens:
      `a_footer_71_save_from_before_the_lantern_and_a_footer_70_save_from_0_2_37_still_load`). The off-hand
      release's shield (`ToolType::Shield`, an appended variant inside the nested item save) lands in this same
      revision 9: one bump for the one release. The look needs no save: the standing and hanging shells are
      render-only micro-models painted from existing texture layers (Spec 03 §5.10). See Spec 05 §4.
    - **Tier 3 S1: the Places table and field 64 (format 73, 2026-11-16).** `WorldSave.places:
      Option<places::saved::SavedPlaces>`, the appended field 64, carries everything the turn keeps: the world's
      `pace` (restoring a torn `world_meta.json`: `save::recovered_meta` reads it from here), `lived_ticks`,
      `next_incarnation`, `scan_after`, the Place table (`places`, sorted by key; one `SavedPlace` holds its 81 saved
      columns, five rungs, Life, members and pending rows), the Works machine records (`machines`), the crews
      (`crews`), each Commons Shelf's day baseline (`shelf_days`: `shelf::DayMark`) and the keg lighters
      (`lighters`). The whole layout is in the Tier 3 spec §11.2 and lands in S1 with later slices' rows present and
      empty, so S2 moves no save number. It is **present** whenever the pace is not 0 (even with no Place yet, since
      it carries the pace) and whenever `places`, `machines` or `crews` holds a row at any pace. A pace-0 world
      can keep saved Places with the turn off. `shelf_days` rides in an existing carrier, and `lighters` is written
      only where the pace is not 0 (`places_save::capture`). A world saved before it (any footer up to 72, no
      `pace` key in `world_meta.json`) opens with `pace` 0, no Place and no turn. Its next save writes a carrier
      only if one of those lists has a row (T §2.4). **Restore** (`places_save::restore`,
      from `apply_world_save_state`, after the chunks are in): an invalid row (a bad kind, a footprint that is not 81
      columns, a cursor, Life or strain out of range, a name past 32 bytes, a repeated key) is a warned drop, never a
      refusal; a Shelf baseline goes back only onto a cell that holds a Commons Shelf and only with a start fill of
      at most 127, so a Shelf looted after a restore is looted as in a run that never stopped (a save, a load, and a
      Keep checkpoint and restore all agree). **Identity:** `founder`, every member and pending key and every lighter
      name players. World export (`world_export::scrub_for_export`) sets each founder to `None` and empties
      the members, the pending rows and the lighters, keeping the pace, the table, the machine records and the
      crews, which name nobody; an import drops them from a hand-made archive too. A handover's transfer copy keeps
      them with the source's seat-0 key turned into its npub (`places_save::neutralise`, as
      `SavedAuthorship::neutralise` does for blocks; a member row made equal to another by the mapping is kept once,
      the earlier joiner's) and is **refused** if any other (split-screen) seat is named. Nothing nested grew:
      `PowerDeviceData` is untouched, and a save written before field 64 that holds power devices loads whole
      (`an_old_save_with_power_devices_still_loads_after_field_64`). **Lifetime:** `World::places`, `free_cells`
      and the Places scan memo are emptied by `World::clear` beside the authorship table, and a generation twin
      inherits none (`a_new_world_entered_at_the_same_coordinates_holds_no_places`). `WorldMeta.pace` is appended
      last, `#[serde(default)]`, and a value above 3 refuses the world as one from a newer build. Footer
      arithmetic: field count 64 + revision 9 = 73; `FOOTER_FIELD_COUNTS` gains `(73, [64])` and keeps `(72, [63])`;
      the revision does not move for this field (S1's Hearth block, 381, takes the next revision). Interrupted
      saves: after every chunk file is read, `places_save::restore` treats a Hearth cell (or a keg-lighter row's cell) whose
      chunk is not in memory, or whose cell no longer holds the block, as missing, so that Place is made removed on the
      record's lived day and no Place stands without its Hearth (the test-only `save::save_cut` stops a save after any
      number of chunk writes; Tier 3 spec §11.2). The chunk records of free provenance are S3's.
    - **Layout revision 10 and the Hearth (format 74, Tier 3 S1, 2026-11-16).** Block id 381, `HEARTH`
      (`places/`; solid, not transparent, the furnace's layers because the atlas is full at 512; not
      flammable, not a falling block; mined by hand in about the time of cobblestone, a pickaxe's work;
      drops itself; crafted from 8 cobblestone round 1 campfire), follows the Lantern at 380, so the
      revision moves to 10 (an older build would read the id as AIR and save a hole, the reason for
      revisions 4 to 9). No `WorldSave` field was added: the Place table is field 64, one field for the whole
      slice, and a Place names its Hearth by cell (`SavedPlace.hearth`). Footer arithmetic: field count 64 +
      revision 10 = 74; `FOOTER_FIELD_COUNTS` gains `(74, [64])` and keeps `(73, [64])`. A Hearth is a
      placed block: its Place is founded, restored or made a village's hearth by the placement and Removed
      or cleared by whatever clears the cell (`World::set_block` tells the table, so a break by any seat,
      a joiner's edit and an operator's `/fill` all remove the Place in the same call: no Place stands
      without its Hearth in play). A Hearth no standing Place names (a pace-0 world, a Hearth left by a
      save cut short) is an ordinary block. See the Tier 3 spec §3.1 and §7.5.
    - **Layout revision 11 and the Works blocks (format 75, Tier 3 S3, 2026-11-18).** Block ids 382, `SAWMILL`, and
      383, `STONE_MILL` (solid, not transparent, existing atlas layers because the atlas is full at 512: the oak
      log and planks, and the iron block and cobblestone; not flammable, not falling; mined by hand in about the
      time of cobblestone, the Sawmill with an axe and the Stone Mill with a pickaxe; each drops itself), follow
      the Hearth at 381, so the revision moves to 11 (an older build would read the ids as AIR and save a hole).
      No `WorldSave` field was added: a Works machine's record rides in field 64 (`SavedPlaces.machines`, which S1
      wrote whole). `PowerDeviceKind` gains `Sawmill` and `StoneMill`, appended at the end (the enum is
      bincode-positional, so a save from before S3 reads every old kind unchanged). Footer arithmetic: field
      count 64 + revision 11 = 75; `FOOTER_FIELD_COUNTS` gains `(75, [64])` and keeps `(74, [64])`. Step C1 places
      the two blocks inert, with a power device wherever any power consumer gets one and no machine record. See the
      Tier 3 spec §5.
    - **Layout revision 12 and the Bloomery (format 76, Tier 3 S5, 2026-11-24).** Block id 384, `BLOOMERY`
      (`genesis:bloomery`; solid, not transparent, existing atlas layers because the atlas is full at 512; not
      flammable, not falling; hardness 2.0, mined with a pickaxe; drops itself; one block id and no lit look; crafted
      from 6 cobblestone, 2 copper ingots and a furnace, shaped 3 x 3 with the furnace between the two copper ingots),
      follows the Stone Mill at 383, so the revision moves to 12 (an older build would read the id as AIR and save a
      hole). No `WorldSave` field was added: a Bloomery's record rides in field 64 (`SavedPlaces.machines`, `kind` 2, which
      S1 reserved and `works::restore` already reads), and `PowerDeviceKind::Bloomery` is appended at the end (bincode
      tag 17). Nothing new is saved: the burn time of the unit now burning is `fuel_ticks_remaining` in the power
      device's existing `fuel: Option<FurnaceData>` (field 41, its item slots stay empty), and the 400-tick production
      timer and the output stamp are the machine record's. `works::restore` clamps a Bloomery record's saved timer to
      at most 399, so the rule that a timer stays below its period holds for any save, and the Bloomery device's burn
      time left to the longest single unit's, one coal's 4,800 (a hand-edited 48,000 would otherwise buy 120 ingots
      from an empty chest); the Sawmill and Stone Mill timers are restored as they are. The Place's `closed_asks` (Tier 3 spec §4.7) is runtime only and never saved. Footer
      arithmetic: field count 64 + revision 12 = 76; `FOOTER_FIELD_COUNTS` gains `(76, [64])` and keeps `(75, [64])`. A
      footer-75 save still loads, and a footer-77 save is refused as one from a newer build. See the Tier 3 spec §5.4,
      §5.6 and §11.2.
    - **Field 65 `plan_keep` and the Open Plans keep (format 77, Tier 3 S6a, 2026-11-25).** The world keeps a washed copy of the
      Plan behind every Architect Plaque it installs, so a seat can take a copy later. `WorldSave.plan_keep:
      Option<plan_keep_save::SavedPlanKeep>` is the appended field 65, `#[serde(default)]`:
      `{ bodies: Vec<SavedKeptPlan { marker: [u8; 32], body: <one byte blob> }>, plaques: Vec<SavedPlaquePlan { x, y, z,
      marker, generated }> }`, both lists sorted. A body is the Plan's store encoding (bincode, fixed-width integers, what
      `plan_store` writes) deflated with raw deflate, stored under the marker of the washed Plan (`plan::marker`); the blob is
      written with serde's byte path (`serialize_bytes`, read with `deserialize_byte_buf`), the same bytes as a `Vec<u8>` in
      bincode but not a sequence, so handover's bounded decoder does not charge it per element. A plaque row is the plaque
      cell, the marker of the body its build used and `generated`, which restores the cell's `procgen_plaque_sources` flag
      (nothing else saves it). The keep names no player, so export, handover, a fork and a Keep checkpoint carry it; it is in
      the checkpoint's `world.dat` and the live digest (`sim_digest`: each binding's cell, marker and flag, then each body's
      marker and bytes). A body is **washed** (`plan_wash::washed`): the same design with no typed text and no person in it
      (two words from the design hash for the title and for each link's name, authors empty, default licence, `captured_at`
      0, `is_master` false, `authored_in` "creative" or "survival"), so `plan_builds::build_key` is the same as the original's;
      a shipped Plan's award keeps its shipped name. It is **kept** only if it is sound (each side 1 to 32, at least one cell,
      every cell inside the sizes, every block known and not Air) and its store encoding is at most 1 MiB.
      - **Block state in a Plan (layout revision 19, format 89 with the books; written alone as format 88 by its unreleased lane, 2026-12-11).** A Plan cell carries its block's state
        (`CapturedCell::meta`): what `plan_meta::kept` keeps of the world's meta byte (§1.3's facing, state and aux),
        the part that says how the block was built and none of its running state: a stair's facing and upside-down bit;
        a slab's half; a door's facing, top bit, open bit and hinge (aux bit 0); a trapdoor's and gate's facing and state;
        a bed's facing and foot bit; a sign's, item frame's, button's and lever's facing (not a lever's latch); a torch's
        or ladder's recorded wall (the whole byte, only when it carries the recorded-face signature); a hanging lantern's
        bit; a piston's, dispenser's, dropper's and power device's facing; a snow layer's depth and the axis
        of a log beam. A quarter turn exchanges the two horizontal axes. Everything else is 0
        (water and lava levels, a shelf's fill, a crop's kind, connecting blocks). The binary form of a cell is
        unchanged (four fields); a `PlanData` of version 3 (`plan::META_PLAN_VERSION`) encodes, after `mark`,
        `cell_meta: Vec<u8>` of exactly one byte per cell, in cell order, and a reader refuses any other length. A Plan
        is lifted to version 3 (`PlanData::lift_for_state`) only when a cell has a state, so every Plan without one
        (every Plan written before) encodes, marks and hashes exactly as before; encoding a state on a lower version is
        an error. The design hash (`plan_wash::design_hash`) hashes each cell of a version-3 Plan as six bytes, the
        state after the block id. A sound Plan's every state is its own kept byte, and only a version-3 Plan has any
        (`plan_wash::is_sound`), so the keep, a file and an upload refuse running state. The by-name form
        (`.plan.json`) writes a cell's `meta` only when it is not 0. **A turn** rotates each state with its cell
        (`plan_meta::rotate`: North to East to South to West, as `plan::rotate_cells` turns positions); a door's hinge
        bit names a world axis, so it is chosen again so the open door swings to the turned wall. **Two-cell blocks**:
        a capture leaves out a door's top half and a bed's head when their first cell is captured too; the stamp
        (`plan::tick_build_reporting`) writes each stamped cell's state and then the second cell
        (`plan_meta::companion`, `use_edits::door_top_meta`, `bed::head_meta`) into air no guard keeps, with the
        first cell's author and free bit, at no cost, as a hand does: one door item builds one door. A Plan of
        version 1 or 2 writes state 0 under every block it stamps and no second cell. A power device a stamp makes
        faces the cell's state. The ghost and the guided build draw each cell in its own shape
        (`plan_meta::ghost_boxes`), and the guide marks the right block standing the wrong way as wrong
        (`plan_meta::guide_matches`: the facing and the stair, trapdoor or door half a hand can choose).
        **Fixes (2026-12-11, before release).** (1) The placement check (`plan::validate_placement_for`, which the local
        ghost, `start_build` and the joined build's judge all run) judges each second cell the stamp will write
        (`plan::companion_destinations`, turned with the Plan) with the Plan's own cells: its chunk loaded, its cell clear
        (air; under the Work rule, its own block), nobody standing in it; the joined build's Plot rule
        (`plan::footprint_columns`) asks its column too. Before, a bed's head or a door's top was never judged, so a build
        could pass with a player in the head's cell, or pay for a pair it could only half build. (2) A guide carries its
        Plan's version (`BuildGuide::plan_version`): a Plan before version 3 holds no state (its stairs read 0, Down,
        which no hand places), so its cells match by block alone (`build_guide::verify_cell`); before, a legacy guided
        build with a stair could never complete. (3) A stamp settles a cell, and a restore presettles it, only when it
        stands as designed (`plan::stands_as_designed`: the block and, for a version-3 Plan, the state a hand chooses,
        `guide_matches`); the right block standing the wrong way (a stair a hand turned elsewhere) is written again like
        any block in the way, under every guard, paid as one, its power device made afresh, and a door's old top half
        is turned with it (`stamp_companion`). A Works block or a container cell still settles by block alone (they are
        never written over). (4) Soundness also asks that every state is one its block can stand in
        (`plan_meta::is_valid_state`): no facing code past the six faces (6 and 7 read as Down, so a door coded 6
        would stamp with no top and never turn), and a stair, door, trapdoor or gate never faces Up (Down, the zero
        default of a block built before it had a facing, stays valid); a stair's half is 0 or 1.
        **Fix (2026-12-11, device check).** (5) A section the placement check needs counts as loaded when it is held live, or
        when it is in the world's height and its column holds blocks (`plan::section_loaded`, `World::column_holds_blocks`):
        a loaded column stores no all-air section above its terrain, so a tall Plan on a pad high up (the Railway Station
        on a flat stone pad at y=95, its top in section 6) was refused "Too close to unloaded chunks". A column not loaded
        (never generated, streamed out or evicted) still refuses. Test: `validate_placement_takes_unstored_air_above_a_loaded_column_as_loaded`.
      - **`None` and `Some`.** `None` means "this world's old plaques have not been migrated yet". A world restored awake always
        saves `Some`, empty or not; a world opened asleep (both worlds of a two-world `--no-lend` host) saves back what it
        loaded, `None` included, byte for byte when nothing was dropped; a joined client keeps nothing (`None`).
      - **Old saves (the migration).** A footer-76 save has no field 65 and loads with `None`. When a save whose field is `None`
        is restored awake, each `architect_plaques` row whose bincode bytes equal `ArchitectPlaqueData::from_plan(P)` for one
        shipped Plan `P` is bound to that Plan's award, `generated` false: an old village plaque, and an old player build of an
        unchanged shipped Plan (a Master's or a vendor Licence copy's: the row cannot tell them apart); not an old commissioned
        build and not any other old player build. A row with an empty chain, and a row two shipped Plans with different
        awards would share, are never bound by it (no shipped Plan has either today). It runs once.
      - **The share.** A build may start only if the deflated bytes of every kept body, plus those of every build under way
        whose body is not yet kept (each distinct washed marker once), plus the new one, come to at most **12 MiB**
        (`plan_keep::SHARE_BYTES`); a design that adds nothing always starts. A refused start takes nothing and says so (Spec
        05 §16.13). Binding never refuses: what was committed before, village awards and a build started asleep still bind,
        so the keep can pass its share by those and by nothing a player starts. The share is not a promise about the file: a
        dedicated server and a host will not open a `world.dat` over 64 MiB (`handover::checkpoint::WORLD_DATA_BYTES`), and
        since 2026-12-10 no writer goes past it: the save guard refuses the save before it touches anything (§8.4, "The
        save guard").
      - **Checked before it leaves, washed when it is read.** The engine never offers, copies, exports or hands over a
        kept body it has not checked, and never writes an identity into field 65 itself: every insert goes through
        `plan_keep::bind`'s keepable check, `install_built`'s wash, or `restore` after the wash. One function
        (`plan_keep_save::wash`) runs at every world open (`restore`), in `world_archive::unpack_world_for_import`
        (`.axeworld`, `.axeprofile` and the web file import), in the handover receiver before it writes, and in
        `personal_adapter::write_world_snapshot` (the personal-record write at open, which writes the loaded snapshot back
        with only `local_personal` changed): it keeps the later blob of a repeated marker and the later row of a repeated
        cell, inflates each body under 1 MiB with nothing after its stream, decodes it with no bytes left over, requires its
        hash to be its marker and the body to be an award and sound, and drops a body that fails with every binding naming
        it. It only drops. A bound body is inflated again each time it is used, never kept decoded. Bytes already at rest in
        a `world.dat` file are a file-moving limit: they stay until the engine's next successful save of that world, and the
        console moves files byte for byte. A kept body's 32-byte lineage hashes are kept by the wash (S11 rebuilds chain
        hashes on admission). Field 65 is new in S6a, so no released build holds one.
      - **The export pass.** `scrub_for_export` reads the keep first: each blob is inflated under the store's own bound
        (`MAX_PRIVATE_BODY_BYTES`, 16 MiB) and decoded without the marker check, and the Plan author scan covers the result, so a
        kept body that names an author refuses the export with the same message as any other Plan; a blob that does not inflate
        or decode names no one. Then every kept body is checked as at use and **written again from its decoded form**
        (`rewrite_for_export`; a repeated cell is resolved before a failing body is dropped), and one that fails goes with its
        bindings. `None` stays `None`. A handover's packer washes the snapshot's keep first and refuses one that is not washed
        (`plan_keep_save::is_washed`), and runs the importer's own bounded decode on `world.dat`; the import receipt is v2. When
        the received `world.dat` is not the manifest's member, the receipt verifier derives the expected washed file again
        from the signed member in the import's own `archive.tar.gz` (kept on purpose until promotion removes the import) and
        compares hashes, so a substituted world fails however consistent its local receipt.
      - **A binding never outlives its plaque.** `World::set_block` removes a cell's binding, its `architect_plaques` row and
        its generated flag when a plaque block leaves a cell or arrives at one (including a generated block, `edit` false); a
        sweep in the machine step drops any binding or row at a loaded cell that holds no plaque; a body no binding names is
        dropped. A save cut between the chunks and `world.dat` is repaired by the sweep, except where the plaque was also replaced
        at the same cell since the last whole save (a recorded limit).
      Footer arithmetic: field count 65 + revision 12 = 77; `FOOTER_FIELD_COUNTS` gains `(77, [65])`. A footer-76 save still
      loads and, at the time, a footer-78 save was refused as one from a newer build (78 is now this build's own, revision 13 below). No protocol change. See the Tier 3 build plan, S6
      ("As built (S6a)"), and Spec 05 §16.13.
    - **Main's layout revision 10 and Cobbled Deepslate (main's format 73, 0.2.42, pt1124, 2026-11-25).** Block id 385,
      `COBBLED_DEEPSLATE`, and the four stand-ins held for Tier 3 (381..=384) follow the Lantern, so the revision
      moves to 10 for the same reason as 4 to 9. No `WorldSave` field was added. Footer arithmetic: field count
      63 + revision 10 = 73; `FOOTER_FIELD_COUNTS` gains `(73, [63])`, and worlds at footer 70, 71 or 72 still open
      (`footer_72_71_and_70_saves_from_before_cobbled_deepslate_still_load`). No protocol bump: as with the
      Lantern, a block id rides the existing `u16` in a `BlockChange` and a chunk. When the Tier 3 branch merges,
      its blocks at 381..=384 land in this same revision 10, not an eleventh. (As merged, Tier 3 had already
      spent revisions 10 to 12 on its dev builds, so the merge took revision 13; see the next bullet.)
    - **Layout revision 13: main 0.2.42 merged into Tier 3 (format 78, 2026-11-26).** Tier 3's dev footers 73 to 77 and
      main's released footer 73 were numbered apart: main's 73 is 63 fields + revision 10 (Cobbled Deepslate, block 385, with
      381..=384 as never-placed stand-ins), Tier 3 S1's dev 73 is 64 fields + revision 9 (the Places table before the Hearth).
      `FOOTER_FIELD_COUNTS` lists both, `(73, [63, 64])`, and the strict check accepts a body iff the fields it carries are one
      of its footer's counts, so both shapes open. The merged registry holds Tier 3's real blocks at 381..=384 (Hearth, Sawmill,
      Stone Mill, Bloomery) and Cobbled Deepslate at 385; main never wrote 381..=384 into a world (`block::is_reserved` kept
      them out of every placement, grant and pick), so a main save holds none of them, and `is_reserved` is gone. The revision
      moves to 13 for the same reason as 4 to 12, above every footer either branch wrote. No `WorldSave` field was added.
      Footer arithmetic: field count 65 + revision 13 = 78; `FOOTER_FIELD_COUNTS` gains `(78, [65])` and keeps 74 to 77 as Tier
      3 wrote them. A main 0.2.42 save (footer 73, 63 fields) loads with its Cobbled Deepslate intact
      (`a_main_0_2_42_save_with_cobbled_deepslate_loads_on_the_merged_build`), a Tier 3 dev 73 save (64 fields) loads, and a
      footer-79 save is refused as one from a newer build. Protocol 106 (Spec 04).
      Main 0.2.43 (the Spyglass) merged in for 0.3.1 at protocol 107 and changes no layout: the Spyglass is
      `ToolType`'s appended variant 13 inside the nested item save, so a 0.2.43 save (footer 73, 63 fields) holding one
      loads with it intact (`a_main_0_2_43_save_holding_a_spyglass_loads_on_the_merged_build`).
    - **Blocks 389 to 392, the Great Works blocks (Tier 3 S9-1, 2026-12-03; layout revision 17 with field 69, below).** The Foundation Stone
      (shown as the Cornerstone), the Keystone, the Work Plaque and the Ribbon (rows above). S9-1 adds the ids and the
      wire (protocol 111) and nothing saved; the layout revision moves to 17 with field 69 (`works`) in S9-2, in the same
      branch, before any build that places them is released, because an older build would read the ids as AIR and save
      a hole. The Work Plaque and the Ribbon are never items: no drop, `/give`, Creative palette, pick-block, Plan
      capture (left AIR), Plan stamp (skipped, at no cost), commission refund or `/we` copy and paste (written AIR) makes
      or carries one. A stored stack of either (only the unreleased dev branch could write one) is dropped where it is
      read, counted by slot; a vendor offer with one on either side is dropped whole; a joiner record or checkpoint seed
      drops the entry, never the record. No build outside the unreleased `tier3-s9` branch has registered 391 or 392, so
      two cases that need a peer or a durable receipt from such a build without the never-item fix (a same-version peer
      desync, an upgrade invalidating a pre-fix receipt) are accepted: revision 17 lands, and S9 merges whole, before
      any release.
    - **Field 71, `library_shelves` (format 91, the Library's shelf, Spec W §3.7a, 2026-12-13).** Appended after
      `sign_writers`, inside the unreleased revision 20, so the footer is 71 fields + 20 = 91. Footer 90 was written
      only by unreleased commits; its row `(90, [70])` stays and `(91, [71])` is added. The same footer covers the
      appended `PlanLicense` value `LibraryCopy` (a copy taken from a shelf), which an older reader cannot decode.
      - **Shape.** `Option<SavedTable>`: `None` when no shelf holds anything, else one blob, the bincode of every
        shelf in order: `(Place key, incarnation)`, then its drawings by design hash, each `{ body marker, design
        hash, mark, maker, parent design hashes }`. At most 1 MiB, 64 drawings a shelf and 32 parents a drawing.
        The bodies are field 65's, so a drawing shares its body with any plaque of the same Plan and counts once
        against the 12 MiB share. A body is kept while a plaque **or** a shelf names it.
      - **Reading.** The field is washed against a washed field 65 (`works::library_shelf::save::wash_at_rest`),
        before unnamed bodies are pruned: a row whose body is missing, fails the copy check or is another design is
        dropped alone. A field past its cap, or that cannot be decoded, is dropped whole with a warning. The world
        always opens. A sleeping world (`--no-lend`) writes the field back as it came; a joined client's has none.
      - **Who sees the maker.** `maker` is the x-only persona key of whoever left the drawing. It is in the owner's
        own save and goes with a handover, so the maker can still take it down. An export, an import and a fork keep
        the drawings and drop `mark` and `maker`; only the world's owner can take those down.
      - **The save commits first.** A drawing is written while it is held back, and listed and copied only once that
        save has succeeded. A refused save withdraws it. Open challenges are never saved. A save that returns an error
        after its commit (a directory sync, a joiner's record) has succeeded for this purpose:
        `save_failure::SaveFailure` tells the two apart by what is on disk, with no undo folder waiting and
        `world.dat` the bytes this save wrote.
      - **Limits are asked of new drawings only** (Spec W §3.7a "The limits"). Reading never drops a row for being past
        one. `sound` checks each body once, however many rows name it.
    - **Field 69's `WorkKey::Seat(u8)` (inside the unreleased revision 20, no bump, 2026-12-14).** Split-screen seats
      1 to 7 are people of their own in a Great Work (Spec W §3.5). The value is appended as tag 3 (one `u32` tag and
      one byte) after `Npub` 0, `Home` 1 and `Someone` 2, so every row an older footer wrote decodes byte for byte as
      before and `ROW_RESERVE` does not move (an npub is the longer key). An older reader cannot decode it, which is
      why it belongs to a footer no release has written. A seat outside 1 to 7 fails `check_row`. At a load,
      `keys::seat_the_setters` gives a Person setter recorded beside a sofa seat in `socket_seats` back to that seat.
    - **Layout revision 20 (format 90, the Aqueduct and the Library).** Great Work ids 4 and 3 use the existing
      `SavedWork.id` in field 69. The Library (id 3, 2026-12-13) joined this revision before any release carried it. The shelves' field makes
      the footer 91, so a development build that wrote 90 and does not know id 3 refuses such a world. Format 89 can decode the bytes, but one unknown
      Work fails validation of the entire table. A keeping world would start with no Works and write that
      loss back on the next save. Every new `world.dat` therefore carries footer 90 or later (92 now), even without
      either. `FOOTER_FIELD_COUNTS` retains `(89, [70])` and adds `(90, [70])`. Both require all 70
      fields with the same encoding and bounds. The earlier footer rows and legacy reader stay in place.
      - **Upgrade and recovery.** Desktop, Android and dedicated servers check both the manual and
        crash-recovery footers before choosing a copy. A damaged format-90 autosave can fall back to a
        good format-89 manual save. An unsupported footer on either copy blocks opening and writing,
        even when that copy looks stale. A format-89 build therefore refuses the folder as soon as
        either copy reaches 90. Browser play checks the same footer inside the local archive.
      - **Backups.** Before opening in the new build, close the old game or server and keep a private
        copy of the complete world folder where accessible. Preserve the original format-89 copy for
        rollback. On the web, download and check the backup in the old build first, then close all
        old tabs. The footer guards reads. It cannot stop a tab already playing the world on an older
        storage script from overwriting the record. Newly packed `.axeworld` files and worlds in a
        new `.axeprofile` use 90 even when the source was 89. These shareable copies retain the
        existing privacy removals. They omit hosted player records and authority proofs. The profile
        container remains at version 1 (§9.5).
      - **Host transfer.** Finish any pending handover on matching builds before upgrading. A new
        handover requires both the exact current manifest member schema and the exact current
        `world.dat` footer. A signed format-89 member cannot be relabelled or used as a format-90
        checkpoint. The ordinary local reader still opens a valid format-89 world.
    - **Layout revision 19 and field 70, `sign_writers` (format 89, Plans carrying block state and Tier 3 books,
      2026-12-11).** One revision carries two unreleased lanes, merged before any release: a version-3 Plan's
      block-state bytes (see the Plan bullets), and the books. For the books the revision moves
      for the appended item save row `SavedSlot::Book { data: BookData }` (a Book and Quill or a Written Book: its
      pages, its writer's key, and a title once signed; clamped to 20 pages of 256 characters and a 32-character
      title when read) and material id 170 (`MaterialId::Book`), which a footer-87 reader cannot decode; field 70 is
      appended in the same step, so the footer is 89 = 70 fields + revision 19. Footer 88 (69 fields, revision 19) was written only by the
      block-state lane's unreleased commits before the books joined the revision; it stays in the table and opens.
      `FOOTER_FIELD_COUNTS` gains `(89, [70])`. Field 70 is `Vec<SavedSignWriter { x, y, z, writer }>`, sorted by
      position, `writer` a `writing::Writer` (`Game`, or `Persona([u8; 32])`): who wrote each sign, for the reading
      rule. `SignData` keeps its own encoding (the text alone; its `writer` is `#[serde(skip)]`), so every older sign
      reads unchanged and a sign with no row has no writer on record (read as another player's). A local save keeps
      the writer rows. Exports and live handovers remove persona keys. An external file import (a native or web
      `.axeworld`, or a world in an `.axeprofile`) removes every sign writer row, including `Game`. The text stays
      subject to the reading rule for unknown writers. Trials restores its own signs and their `Game` marks from
      the local island layout on each visit. A footer-87 world opens with no writers and is saved at the current format.
    - **Layout revision 17 and field 69, `works` (format 86, Tier 3 S9-2, 2026-12-04).** The revision moves for blocks
      389 to 392 (above) and the field is appended in the same step, so the footer is 86 = 69 fields + revision 17;
      footer 85 was written by none. `FOOTER_FIELD_COUNTS` gains `(86, [69])`. A footer-84 world opens with no Work and
      is saved at the current format. The handover's exact checkpoint reader admits only the current footer,
      so it refuses a footer-84 member even though the native reader still opens it.
      - *Shape.* One blob, `Option<SavedWorksBlob { rows: Vec<u8> }>`, the bincode of
        `SavedWorks { works: Vec<SavedWork>, spills: Vec<SavedSpill> }` (`works::state`), so a decoder that charges a nested value by its parts charges it as bytes. A row: `id`, `place`
        (the Place key's two `i32`s), `incarnation`, `stone`, `stage`, `step`, `step_started_tick`, `started_day`,
        `finished_day`, `size` (0 under way, 1 lesser, 2 full), `home_as`, `stage_anchor`, `stage_starter`,
        `stage_starter_proven` (a `bool`, S9-4 fix round 2: the starter was a proven persona; true only beside an
        `Npub` starter), `last_hand_day`, `hands_ready`, `hands_used_keystones`, `hands_used_raise`, `sockets` (≤ 8, `Setter` = `Person(key)`,
        `Hand` or `Washed`; since the S9-5 fix round each index once and below the Work's OWN socket count, four for
        the Lighthouse), `socket_seats` (S9-5 fix round: `Vec<(u8, u8)>`, socket index and local seat, ≤ 8, each
        beside a `Person` setter of the same index, once each, a seat below `MAX_LOCAL_SEATS` = 8; this machine's own,
        dropped by the wash and the handover's copy, refused by the receiver's check), the working figures `laid` (≤ 64 keys, each with the
        `Vec<Cell>` of the stage's Build cells it laid and still stands in, ≤ 32 cells, a cell in one entry at most),
        `planted` (≤ 512), `grown` (≤ 456), then
        `deeds` (≤ 256), `thanks` (≤ 64, no name), `ribbons` (≤ 64) and `raisings` (≤ 4). The only identity is a `WorkKey`:
        `Npub` (checked as a bech32 npub at every decode), `Home`, `Someone` or, since revision 20, `Seat(u8)` (below). No name, no runtime key, no number about a
        person. Then `spills` (S9-4 fix round): `SavedSpill { anchor: Cell, lock: Vec<(BlockId, u32)> }`, a stage build's
        lock waiting for the next machine sweep to spill it at its anchor (the stone broken, a restore that dropped the
        Work), at most 512 kinds in block-id order, each count above 0 and at most `MAX_SPILL_COUNT` (32,768, a stage
        Plan's most cells) per kind and in all, at most `MAX_WORKS` spills in a field (S9-4 fix round 2), no person; it is counted against the cap like a
        row (at most `SPILL_RESERVE` = 3,092 bytes, less than the row a cancel removes) and leaves the field as it is
        spilled. **The encoding changed in the S9-4 fix round** (the `spills` list after the rows, and `laid`'s cells
        in place of a count), again in fix round 2 (`stage_starter_proven`), and again in the S9-5 fix round
        (`socket_seats` after `sockets`; `ROW_RESERVE` 20,654 -> 20,678; the S9-5 carry-in adds two row checks, no encoding: a
        seat named once, and `socket_seats` empty outside the Keystones step; S9-6 adds two more, no encoding and no
        `ROW_RESERVE` change, since `planted` and `grown` were in S9-2's row: a `planted` cell once and in a column of the
        Work's garden ring, a `grown` ring index once and below the ring's length, 456 for the Lighthouse; both lists clear
        at every step change): no save version moved, because field 69 is still unreleased; a field written by the
        tier3-s9 branch before either fix round does not decode and starts empty with one warning (accepted as a
        development-branch limit; the world opens). Field 69 is new in S9-2,
        so no released build holds one. A footer-86 field written on the development branch before the S9-2 fix round
        (at or before c108dfc3) can fail today's check and start empty: the fix round's 75-byte home-bind room on a
        finished Work, or its 1,024-Work cap, can take a field that fitted the old bound past the new one. Accepted as a
        development-branch limit; the world still opens.
      - *Cap and reservation.* `MAX_WORKS_BYTES` = 1 MiB of rows. Each row holds a bound: under way, `ROW_RESERVE` (the
        encoded size of the worst non-refusable row, every `Option` set, every key an npub, 8 sockets and 8 socket seats, 256 deeds, 4
        raisings; pinned against the encoder by `row_reserve_covers_the_worst_non_refusable_row`) plus its refusable rows
        in their worst form (a `Home` counted as an npub, which a later bind makes it); finished, the whole row in that
        form with `home_as` counted as bound (a raised Work's home credit can still bind, and that write never asks;
        S9-2 fix round, `a_raised_work_keeps_room_to_bind_its_home_credit`). The table keeps
        `16 + Σ bound + Σ waiting spills ≤ MAX_WORKS_BYTES` (16: the two list lengths) and at most 1,024 Works (`MAX_WORKS`, plan v2), whatever their size. A pick needs room for its whole bound ("This world has
        no room to record another Work."); a refusable append (a `laid` key, its room asked for as 32 cells, a `planted` or `grown` entry, a thanks, a
        Ribbon) needs room for its entry ("This plaque has no room for more." or, for a figure, not recorded); the
        other writes covered today draw on the row's own reservation and never ask: on a Work under way a setter, the
        anchor and starter, a deed, a raising and the finish; on a finished Work only the home credit's bind. A second
        raising of a finished Work (another `(day, size)` pair, or a `Hand` setter replaced by an npub; deferred out of
        S9, plan call 7) is not covered by the finished bound and will need its own admission or reservation rule. Every pick and write is also held to the reader's
        own row rule (`works::state::check_row`, which `validate` reads too): a write the next load would discard (a
        second row for one Work of a Place's incarnation, a key that is not an npub, a cell outside the world, an
        unknown Work, stage, step, size or deed, a row moved onto another Work's identity, a 1,025th Work) is refused
        and changes nothing (`the_table_refuses_a_write_the_reader_would_discard`). So no legal sequence of writes
        makes a field the next load drops (`no_write_sequence_takes_field_69_past_its_cap`, 10,000 seeded sequences).
      - *Intake.* The blob's declared length is measured before anything copies it (S9-2 fix round). The native reader
        (every open, the autosave, an archive member, owner's or imported) skips a field past the cap unread and opens
        the rest of the world (`TailReader::works`; its exact-body check allows for the skipped bytes), and the blob's
        own decoder refuses a length past the cap before it copies a byte (`works::state::blob`), so the handover's
        exact checkpoint reader refuses such a member whole
        (`an_over_cap_works_length_is_measured_before_the_blob_is_copied`). A keeping world then decodes the field
        under the cap with no trailing bytes (`bounded::decode`) and checks it (`works::state::validate`: at most 1,024
        Works, and each row by `check_row`: caps, npubs, cells inside the world, a known Work, stage and step,
        `home_as` an npub, sizes and deed kinds; then one row per Work of a Place's incarnation, and the whole field's
        bounds within the cap). A field that fails starts empty with one warning; the rest of the world opens. A
        sleeping world (a `--no-lend` host) does not decode the field: it checks only the cap and carries an in-cap
        field back byte for byte, readable or not, as it does field 65; the next keeping open checks it.
      - *Writers.* `try_build_world_save` (the folder save, the autosave and the web builder), the dedicated server's
        `encode_world_dat`, the tolerant decode and its size table, and the test literals; all through `write_atomic`.
      - *Restore order.* `works::save::restore_rows` right after the Places (reads no block); `works::save::reconcile`
        once at the end of `apply_world_save_state`, before `plan::presettle_on_restore` (S9-2's line: a row whose
        stone cell holds no Foundation Stone is dropped). The Keep authority restore loads through
        `world_open::open_bound_world`, which defers that call (`World::defer_works_reconcile`), and reconciles after it
        has pruned the unbound sections and applied its layout, before its own presettle.
      - *Boundaries* (`works::save`). A fork (its `world.dat` and its autosave, always decoded and written again: there
        is no byte-copy path), an export and an archive import wash the field: a `Person` setter becomes `Washed`;
        deeds, thanks, Ribbons, `home_as`, the starter and the working figures go; the Work, its progress, sizes, days,
        hands, filled sockets and raisings stay. An export also writes a Ribbon block as AIR and drops its meta; the
        owner's own archive keeps both. A handover's copy keeps npubs, makes `Home` and `Seat` into `Someone` (of their several thanks the first stays) and drops `home_as`
        and the figures; the receiver refuses a copy that still holds one, or a field past the cap or that does not read
        (no source sends either: `neutralise` drops a field it cannot read). A
        sleeping world (a `--no-lend` host) writes back what it loaded; a joined client's world writes none. The field
        is in the live digest and rides the Keep checkpoint's `world.dat`.
    - **Layout revision 16 and the Gas Works (format 84, Tier 3 S8a, 2026-12-03).** Block id 388, `GAS_WORKS`
      (`genesis:gas_works`; solid, not transparent, existing atlas layers because the atlas is full; not flammable, not
      falling; hardness 2.0, mined with a pickaxe; drops itself; one block id and no lit look; crafted from 4 iron blocks,
      2 glass, 2 copper ingots and a Bloomery, shaped `I G I / K B K / I G I`, the one data line
      `crafting::GAS_WORKS_PATTERN`), follows the Signal Lamp at 387, so the revision moves to 16 (an older build would
      read the id as AIR and save a hole). No `WorldSave` field was added: a Gas Works's record rides in field 64
      (`SavedPlaces.machines`, `kind` 3, which the saved table admitted from S1), and `PowerDeviceKind::GasWorks` is
      appended at the end (bincode tag 18). Nothing new is saved: the burn time of the unit now burning is
      `fuel_ticks_remaining` in the device's existing `fuel` (field 41), and the charge timer and the stamp are the machine
      record's. `works::restore` clamps a Gas Works record's timer to at most 1,999 and its device's burn time left to one
      coal's 4,800 (the burn clamp only for `GasWorks` and `Bloomery` devices), and clears (to `None`, logged) a Gas Works
      stamp that is AHEAD of the restored `tick_counter` (the save's valid clock, or 0 when it has none): a damaged save
      whose clock fell back cannot bring Air back later with no new charge. A past stamp is kept. (The mills' and the
      Bloomery's stamps are not cleared this way; a known follow-up, Tier 3 spec §15.) Footer arithmetic: field count 68 +
      revision 16 = 84; `FOOTER_FIELD_COUNTS` gains `(84, [68])` and keeps `(83, [68])`. The same revision carries Tier 3
      S8g-1's Grappling Hook: `ToolType::GrapplingHook` is an appended variant (index 14) inside the nested item save,
      which a footer-83 reader cannot decode; the rope is body state and never saved. A footer-83 save still loads; a
      footer-85 save is refused as one from a newer build. A live handover's checkpoint takes the exact current footer only
      (`handover::checkpoint::bounded_decode::world`), so a footer-83 live archive is refused after the bump, as every bump
      before it. Protocol 110 (Spec 04). See the Tier 3 spec §5.5.
    - **The off-hand slot and field 63 (format 71, 2026-11-13).** A local player's off-hand item
      (`PlayerSlot.offhand: Option<ItemStack>`, beside the armour, not slot 36 of the inventory) is saved as the
      appended field 63, `WorldSave.player_offhands: Option<Vec<SavedSlot>>`, element `i` = local player `i`'s
      off-hand (`SavedSlot::Empty` for none). It is **not** a field of `PlayerSaveData`: that record is nested
      positional bincode, so a longer element would misread every older save's players (and its `serde(default)`s
      are inert). The writer emits `None` when no player holds an off-hand item; a save written before the field
      (or with a short column) loads every off-hand empty, and the stack is clamped to its item's max stack like
      any restored slot. Local slots only: a joiner's off-hand rides the joiner sidecar (v6, protocol 101: see Spec 04), and
      nothing here is on the wire. A bound local seat (one with a `personal_binding`, as every world hosted
      for joiners or received in a handover has) also carries its off-hand in its `local_personal` record,
      whose install runs over field 63 on reload; that record is built from the seat's own window
      (`joiner_save::capture_local`, off-hand review B1), not through the handover seed. A handover's transfer
      copy clears field 63 with the other seat rows (`eligibility::neutralise`), and its import refuses a copy that
      still holds it: each participant's off-hand travels in its own seed (Spec 04 v101, "Handover seeds"). Footer arithmetic: field count 63 + revision 8 = 71; `FOOTER_FIELD_COUNTS`
      gains `(71, [63])`; a world written at footer 70 or older still opens, with every off-hand empty. The
      appended field adds no block id and no enum variant, so `SAVE_LAYOUT_REVISION` does not move for it.
    - **The `/weather clear` hold and field 62 (format 70, 2026-11-13).** `Weather::clear_until`
      (`weather.rs`) is the `tick_counter` until which `weather::advance` rolls no new rain; `/weather clear`
      sets it, `/weather rain|storm` clears it, and with it set the natural cycle resumes when the tick passes
      it. It belongs to the authority clock but is saved as its own appended field 62,
      `WorldSave.weather_clear_until: Option<u64>` (`None` when there is no hold), **not** inside
      `SavedClock`: the clock record is positional bincode mid-stream (field 56), so a longer encoding would
      misread every older save's clock (and move `SAVE_LAYOUT_REVISION`). `SavedClock.clear_until` is
      `#[serde(skip)]`: the builders write field 62 from it (`SavedClock::clear_hold_for_save`) and the one
      reader folds it back in (`SavedClock::fold_clear_hold`), dropping a hold further ahead than a
      weather window can be (the same bound as `rain_until`). Footer arithmetic: field count 62 + revision 8
      = 70; `FOOTER_FIELD_COUNTS` gains `(70, [62])`; a world written at footer 69 or older still opens,
      with no hold. Not on the wire (a joiner rolls no weather; the ticks-left sync carries rain and storm)
      and not in the Keep checkpoint's hand-written clock record (a dedicated server has no `/weather`).
    - **The authority clock is saved (format 60, Keep slice 2a, 2026-11-02).** Field 56,
      `WorldSave.authority_clock: Option<sim_clock::SavedClock>`, carries `tick_counter`,
      `world_time`, the weather window (`rain_until`, `storm_until`), the trial lock it
      pinned (`weather_lock_applied`), the night calendar (`nights`, `was_night`) and
      `calendar_id`, and the reputation day's progress (`day_remainder`, `day_last_tick`).
      **Bug this fixed:** the tick restarted at 0 on every load, so a saved auction's
      `deadline_tick` stretched by the whole run so far, bounties re-rolled (their day
      comes from the tick), a saved tick-stamped cooldown meant nothing, use-rolls
      repeated, and a world always woke at morning under a clear sky. Rules:
      - Every writer carries it, and the clock is an explicit argument, so a new writer
        can't forget it: `GameServer::try_save` (dedicated, Keep) from its own
        fields, and every client save (`autosave_world`, `save_world_superseding_autosave`,
        the handover copy through `build_world_save`) from `GameState::clock_to_save`,
        because single-player runs no server. On a world with a hosting server the
        calendar is the server's, the one joiners sleep by. A lent world's clock is the
        server's (`sim_clock`), and its client holds the read-back copy that is saved.
      - Every load restores it before anything stamps the tick: `GameServer::initial_load`,
        `begin_load`, and the web's resume. A lending server takes it from its host client
        at its first phase (`adopt_host_clock`), so it follows the file the host actually
        opened, autosave included.
      - A save without the field (footer 59 and older) loads exactly as before: tick 0,
        morning, clear, night 0, a new calendar id. So does a clock that fails
        `SavedClock::is_valid` (out of range, a damaged or hostile file). The handover
        checkpoint refuses such a clock outright.
      - Rubber taps are stamped at the restored tick, not 0 (`apply_world_save_state`):
        stamping 0 under a large tick would expire every cooldown at once. Every tap still
        gets a fresh full cooldown at a load, the anti-save-scum rule.
      - Not saved: the `/time speed` step, a runtime override that every world entry
        resets to 1; a pending lightning strike, rolled and landed within one tick so none
        outlives it; `falling_tick_counter`, a four-tick cadence that restarts at 0.
      - An older build refuses a format 60 world with its usual "needs a newer version".
    - **Block ids move the version too (2026-10-24).** `SAVE_LAYOUT_REVISION` went 3 → 4
      (`SAVE_FORMAT_VERSION` +1: 57 → 58 before terrain T1 added field 55, 59 combined) when the 53 building-variant ids (320..=372) landed,
      with no `WorldSave` field change. Reason: a build that does not know an id reads it as
      AIR, so a world holding a spruce stair opened in the previous build would show a hole
      and the next save would write the hole back, deleting the player's stairs. Bumping
      the footer makes that build take its existing "needs a newer version" refusal
      instead. It is bumped for EVERY world the new build writes, not only worlds that
      hold a new block (the writer cannot cheaply know, and a world may gain a variant
      at any moment). Pinned by
      `save_format::tests::a_world_written_now_carries_the_building_variants_version`.
      **Rule for every future block-id addition:** bump `SAVE_LAYOUT_REVISION` in the same
      commit as the first new id.
    - **Read** (`save::read_world_save`): no footer → the legacy path, unchanged.
      Footer version ≤ ours → the footer is stripped *before* the tolerant decode
      (left on, an older save's footer would be decoded as the field it lacks), then
      decoded as before. Footer version > ours → `WorldSaveError::NewerVersion`,
      nothing decoded.
    - **Strict check for footers >= 53 (save-footer hotfix, 2026-10-24).** From footer 53
      (the personal-snapshot era) a save must be byte-exact, not merely decodable: the
      reader refuses a body that is truncated, padded or corrupt instead of defaulting
      it. **Rule: the strict check accepts a body of any field count that footer was
      written with, and nothing else.** `save_format::FOOTER_FIELD_COUNTS` maps each
      footer to its allowed positional field counts (53 -> 53, 54 -> 52, 55 -> 53,
      57 -> 54, 58 -> 54 or 55, 59 -> 55, 60 -> 56, 61 -> 56, 62 -> 57, 64 -> 58, 65 -> 59; one footer can come from two field counts
      because it is count + layout revision), each row sourced from the commit that
      wrote it. The tolerant decode reports how many fields it read before a clean end;
      the body is accepted iff the tail is clean, that count is in the footer's row, and
      the body equals the encoding of exactly those fields (the absent fields are the
      default-valued end of the re-encode). **Bug this fixed:** the check used to
      re-encode every field and require equality, so a world saved at footer 57 or 58
      (before `worldgen_version`, field 55) failed with "truncated or corrupt" on the
      terrain build though its data was intact. **Every future appended field must add a
      row** for the new version (tripwire:
      `save_format::tests::footer_table_tripwire_newest_entry_is_this_build`) **and an
      arm in `save::absent_tail_encoded_len`**. All `world.dat` loads funnel through
      `read_world_save_reporting` (native load, autosave, damaged-meta recovery,
      `world_archive::unpack_world`, retained handover state, gameplay preparation, the
      server's player restore), so one fix covers them; the handover checkpoint decoder
      (`bounded_decode::world`) is a separate, stricter reader that accepts only the
      current footer with every field present, so it is not affected.
    - **Refusal is total**: `save::world_open_refusal` (reads only the 12-byte
      footers of `world.dat` and `autosave/world.dat`) is checked before a world is
      entered from every path — world card Play/Host, "Host online" (before any port
      or router mapping), the Workshop / Trial / online host catch-all in the lobby
      loop, `start_online_host`, and the dedicated
      server's boot (exit 1). The lobby card is labelled "(needs a newer version)"
      and the banner reads *"This world was saved by a newer version of Axe'n'Stax.
      Update the game to open it."* The web build shows the same banner when the
      IndexedDB / cloud blob fails to unpack for this reason. And every native writer
      (`save_world`, `write_world_folder`, `autosave_world`, `GameServer::try_save`,
      `save_world_meta`) refuses the folder first, before any chunk is written —
      belt and braces behind the load-failure rule below.
      The damaged-meta recovery does not quarantine or rebuild a newer world's meta.
    - **An unreadable `world.dat` is refused the same way.**
      `save_format::file_footer_version` returns `Err` for any I/O error other than
      "not found" (permissions after a restore, a directory in its place) — the
      version is unknown, so it is not "a save without a footer". The refusal is
      `WorldSaveError::Unreadable`: `world_open_refusal` refuses the world ("This
      world couldn't be opened: world.dat can't be read (…). Nothing was changed."),
      the lobby card is labelled "(can't be opened)", and every writer refuses it.
- **The load-failure rule (2026-10-06): a world that fails to load is never
  replaced by a freshly generated one** — native client and dedicated server.
  Before, any load error only logged a warning and generated a fresh world, which
  was marked live and saved (5-min autosave, Save & Quit, window close, the
  server's tick-0 save): the save deleted every chunk file that was all-air in the
  fresh world, overwrote the spawn-area chunks and `world.dat`, and wrote the meta
  last (so a damaged-meta refusal protected nothing).
  - **"Nothing saved here" vs "saved but failed to load"** (`world_open::open_world`,
    shared by `chunk_stream::begin_load` and `GameServer::initial_load`). A world is
    *on disk* when `world.dat`, `autosave/world.dat` or any `chunks/*.chunk` is
    there. `world_meta.json` alone is a **new** world: the Create dialog and the
    dedicated server's bootstrap write it before the first save. (`autosave/chunks/`
    without `autosave/world.dat` is a torn autosave nothing loads; it doesn't count.)
    A world on disk that fails to load for ANY reason — an I/O error reading
    `world.dat`, meta or a chunk; an undecodable `world.dat`; a chunk file whose name
    isn't three integers; a damaged chunk or meta that can't be kept aside; saved
    chunks with no `world.dat` (the refusal says how to recover: move the chunks
    folder aside and the world starts again from its seed, or restore `world.dat`
    from a backup); damaged world info — is refused. The caller discards the
    in-memory world, generates nothing and never marks it live or saves it.
    The client returns to the lobby with a reason naming the file
    (`save_format::unopenable_message`, via `leave_world_with_notice` with
    `SaveChoice::Abandon`). An ordinary read refusal says “Nothing was changed.”
    Recovery from an older autosave has its own notice below. The dedicated
    server exits before its tick-0 save
    with the folder path, the file and why (`HostedServer::start` propagates the
    `Err`), and only bootstraps a new world's meta when `world_open::is_new_world`.
  - **Read failures before recovery leave the folder intact.**
    `load_chunk_dir` reads and decodes every chunk file before touching anything,
    then keeps each damaged one aside (`<file>.corrupt-<ts>`; if one rename fails,
    the earlier ones are moved back and the load fails), then inserts;
    `keep_damaged_copy_once` for a partly decoded `world.dat` runs only after the
    chunks loaded; the torn-meta recovery reads `world.dat` for the seed BEFORE it
    quarantines the meta. These keep-a-copy-aside recoveries still open the world
    when the rest loads — no data is lost, so they are not refusals.
  - **Reading a world never writes (review 2026-10-06).** The torn-meta recovery
    (quarantine + rebuilt meta) used to run whenever the meta was READ — the lobby
    list, every `load_world_meta`, the dedicated server's boot, and the top of
    `open_world` — so a world then refused for another reason had already been
    changed. Now every reader uses `save::peek_world_meta`, which rebuilds the meta
    in memory only (seed from `world.dat`, conservative flags, the PoP secret
    salvaged or `None`, never a freshly minted one), and `open_world` runs the
    repairing `try_load_world_meta` LAST, once the whole load has succeeded. If that
    repair fails the world is refused; a damaged chunk or autosave the load had
    already kept aside then stays aside (moved, never lost). The session adopts
    the PoP secret the repair persisted (`persist_pop_secret_if_missing`).
  - **Autosave fallback.** The client opens the crash-recovery autosave FIRST only
    when it was written after `world.dat` (third review, 2026-10-06 —
    `world_open::autosave_is_newer`): neither file records when it was saved, and
    each is written whole by tmp + rename, so their modification times are
    compared — strictly later wins, a tie goes to `world.dat`, and when either time
    can't be read the autosave goes first (the old rule). A new native writer
    with both copies present orders its updated file strictly after the other
    before committing the journal. If their times collide or the clock has
    moved back, set and check a representable later time. A failure rolls the
    write back. A save that supersedes the autosave removes it as part of the
    same transaction. An autosave OLDER than
    `world.dat` is stale (a save that committed but failed later, on a build that
    didn't yet drop it at the commit; or a dedicated-server save, which never
    clears one): it used to be preferred anyway, rolling the newer save back. It
    is now cleared once `world.dat` has opened (left, its stale chunk files would
    mix into the next autosave). If the copy opened first fails to load (and is
    not a newer build's), the other is opened instead: a damaged autosave folder
    is renamed to `autosave.corrupt-<ts>`, so neither the next autosave nor the
    leave-time `clear_autosave` can destroy it; a damaged `world.dat` newer than
    the autosave is COPIED to `world.dat.corrupt-<ts>` and left in place, because the
    session's next save overwrites it (`OpenedFrom::AutosaveAfterLastSaveFailed`). A toast says which
    copy the player got (an autosave recovery is announced too). If that rename or
    copy fails, or the other copy fails too, the world is refused. An autosave the world opened FROM is kept until a
    save lands (review 2026-10-06): it used to be deleted as soon as the world
    opened, and with a damaged `world.dat` it is the only good copy. "Quit without
    saving" keeps it too, for the whole session until a save lands
    (`world_exit::SessionSaves`, below). The server never reads the autosave (it never
    clears one, so preferring it would shadow every later server save); a folder
    holding only an autosave is refused there ("open the world in the game once to
    recover it").
  - **Older autosave over a damaged manual record.** A manual save can add a
    section after the autosave. Restoring the earlier packs and then leaving
    that newer section beside them can pay out a placed block twice. Under the
    save lock, confirm the manual record is undecodable and strictly newer.
    Require an exact, versioned autosave (footer 53 onwards), regular, canonical
    and decodable section files in both folders, and matching blocks for saved
    inventories, authored cells, Plan furniture and gate lines. A decodable
    section can still hold the wrong block. Check every saved power device
    against `power::device_kind_for_block` before normal restore can discard
    a mismatched device and its fuel. Lit and unlit generators both match.
    A saved hive must match a hive block in its column. Wild hive contents
    can outlive an unsaved tree column. For an absent column, regenerate
    only in scratch space using the saved seed and generator. Require a
    hive at the exact position and retain the saved bees and honey, including
    an empty hive. Never substitute generated terrain for a saved column.
    A legacy laid Plan needs the `LATENT_PRINT` block that enables pickup.
    A modern Plan or blank sheet needs a unique top face within world height
    and a solid floor where its section is saved. Paper alone changes no
    blocks, so the floor of an unsaved section cannot be verified here.
    Pristine terrain regenerates on entry (§7.5.1). A failed check leaves
    both generations intact, before any recovery copy or move.
    Refuse unresolved visitor inventories, staged visitor records or a visitor recovery file.
    Without a readable manual record their generation cannot be verified.
    Refuse a missing section folder, an empty fallback beside saved sections,
    a quarantined section or ambiguous ownership. There is no section manifest
    to detect the loss of an otherwise unreferenced file.
    Before moving anything, keep the damaged record and a durable snapshot of
    its sections in the matching `world.dat.corrupt-<ts>.chunks/` directory.
    Keep shared coordinates live. Only a manual-only file written strictly
    after the autosave record and no later than the damaged record can be
    moved out of the active set. Preserve it with the snapshot as `.later`.
    Never infer removal from absence. A retry after interruption checks the
    remaining files again and retains the first snapshot. An error after
    preservation begins can leave recovery copies and isolated sections,
    including when the final journal or metadata checks fail. Every failure
    on this path tells the player to keep the entire folder, including earlier
    recovery copies, and restore a complete backup in a separate folder.
  - **The console reads and replaces a world between saves** (2026-12-14,
    `tools/sites/console/worlds.py`). An export holds the engine's save lock
    (`.<folder>.lock`) while it reads the files and packs them after letting go. It waits up
    to 10 seconds for a save. An autosave that meets the export fails and comes round again;
    the save a server or Keep makes as it stops has no next time, so it waits for the lock for
    up to 30 seconds (`save_transaction::last_save`). The export refuses (HTTP 409) a folder with an undo journal or a first
    save's `chunks.new/` still to be published, as its files are not one whole save. It
    never creates the lock file, which could end up owned by a user the engine can't share
    it with. A publish makes every staged file and folder durable, swaps the folders under
    the same lock, and drops the old copy only once the swap is durable; an error before that
    puts the old world back. A swap cut short between its two renames leaves the world only
    as `<folder>.bak`, which the next publish puts back first.
  - **A published world goes in while no engine runs** (2026-12-14, up to 0.5.5 it did
    not). The console swapped it in under the running server and then asked for a restart;
    the server saved as it stopped, so its old `world.dat` and changed chunks landed in the
    new world, and the old copy was already gone. The console now leaves the world whole and
    durable as `<folder>.published`, and the dedicated server's `entrypoint.sh`
    (`take_published`) puts it in between stopping one engine and starting the next. The
    world it replaces, with its last save, stays as `<folder>.bak` until the next publish. A
    start finishes a swap cut short between its two renames. The entrypoint says it does
    this by writing `.identity/takes-published`; with an older server image the console still
    swaps the folders itself, as above, and the old fault remains until the image is updated.
  - **One process at a time has a world open** (2026-12-14, `world_session.rs`). Two copies
    of the game, or the game and a dedicated server, on one folder each saved over the
    other's changes. The game now takes an advisory lock on `.<folder>.session`, beside the
    world's folder, before it opens a world of its own, and lets go once it has left it; the
    dedicated server holds it until it exits. It is separate from `.<folder>.lock`, which a
    save holds only while it writes. A world a Keep has run is held by the Keep's own
    `.keep-world.lock` instead. A Keep that starts takes the session lock first and then its
    own, so a game already in a world no Keep has run keeps it out. Both are only ever tried,
    never waited for, and the session's is always taken before a save's. The operating system lets go when a process
    ends, so a crash leaves nothing to clear up. A second copy is refused with *"This world
    is open in another copy of the game, or on a server, on this device. Close it there
    first, then try again."*; so is a delete, rename, fork or export from the lobby, and the
    launch of a Trial whose arena it is. One process shares its own lock, so a session can
    export its own world, and a `--no-lend` host's two servers are one holder. A joined
    session opens no world and takes none. On Unix the acquiring process explicitly
    unlocks at the last holder's drop before closing the file. A child between
    fork and exec can neither prolong the session by retaining a descriptor
    nor release its parent's lock by dropping its copy. Where the folder can't be locked (read-only, or a
    filesystem without locks) the game logs a warning and opens the world as before. Builds
    before 0.6 take no such lock, so it can't keep one of them out.
  - **A world whose only save is an autosave is a world like any other** (2026-12-14).
    A crash in a world's first session, before its first save, leaves `autosave/` and no
    `world.dat`. `open_world` always recovered one, but the lobby listed only folders
    with a `world.dat`, so the player could not reach it and their work looked lost.
    `save::world_record_in` now decides what makes a folder a world: its `world.dat`,
    else a non-empty `autosave/world.dat`. The lobby list, "last played", the world's
    info when its meta is missing or torn, and the export all use it. The lobby stamp
    records which of the two is there, so rename, delete and fork check the same file
    (`save_lobby.rs`). The world's page says *"Recovered from an automatic save."* until
    it has a save. The fork of such a world is one too. A folder with neither save is
    still not listed, nor is one holding `handover/` records without a `world.dat`, and
    the Workshop and the Trial arenas stay hidden. Listing finishes an interrupted save
    first: undoing a world's first autosave leaves nothing to open, so it is not listed.
    The dedicated server still refuses such a folder, as above; opening the world once in
    the game and saving it makes it servable.
  - **A save never deletes a chunk file it didn't read or write.** `World` tracks the
    coordinates whose `.chunk` file this session read in (`chunks/` or
    `autosave/chunks/`) or wrote (`note_disk_chunk`). Only these coordinates can
    enter `save::known_empty_chunks` for deletion or recovery (§8.2).
    A file the session never read or wrote is unknown data and
    is left alone. The set survives a Workshop reset (same folder) and is forgotten
    on a world change. The delete is further gated on the chunk being `persist`
    (read from disk, or really edited): `World::set_block` creates an empty chunk
    when a block is set to air where the streamer had dropped the column, and air
    over air changes nothing, so that conjured chunk is never `persist` and never
    deletes the real file under it (review 2026-10-06; before, the next save
    left a hole after the restart). The dedicated server applies the same rule
    (`GameServer::try_save`, review 2026-10-06): it never deleted any, so a
    mined-out chunk came back after a restart.
  - **Every save checks before it touches anything**: `save_world` and
    `write_world_folder` run the newer/unreadable check AND the damaged-meta check
    (`meta_write_blocked`) first — before the stale-chunk deletes, chunk writes and
    `world.dat`.
  - **Native lobby changes.** A card records its exact folder and file details
    for that folder, the autosave folder and both copies of `world.dat` and
    `world_meta.json`. Edit and Delete check these when opened and again under
    the journal's non-blocking lock at confirmation. A moved card, a detected
    replacement or a busy lock stops the action. Edit checks the current
    metadata and changes only the two labels, preserving the PoP secret and
    other fields. Only genuine legacy saves get defaults. Delete can still
    remove an unchanged damaged or newer world by explicit confirmation.
    These checks run at listing and on demand. They use file types, lengths,
    timestamps and, on Unix, device and inode numbers. They do not hash chunks
    or exclude external writers that ignore the lock. Identical file details
    on a coarse filesystem or a replacement after the last check can escape
    detection. No new record is stored in the world.
  - **The save guard: a world too big to reopen is never written** (As built,
    2026-12-10). A dedicated server, a host and a handover read `world.dat` whole
    under one bound, `handover::checkpoint::WORLD_DATA_BYTES` (64 MiB, inclusive),
    and no writer used to check it, so a world could save a file its own opener then
    refused. Every native `world.dat` writer now encodes the record first and passes
    the exact bytes to `save_format::check_world_dat_size` (which reads that same
    constant through `save_format::world_dat_cap`) before it deletes or writes a
    chunk, stages, settles or publishes a joiner sidecar, publishes a staged first
    save or replaces a file:
    - `save_world_at` (the live session's save): after only the read-only refusals,
      before the publish of an earlier committed first save and the stale-chunk
      deletes;
    - a host's save and autosave: `GameServer::save_with_joiners` takes a preflight
      and runs it before it settles any pending joiner stage, and the game passes
      `save::check_world_save_size` (the writer then checks its own bytes again);
    - `write_world_folder` (the imports) and
      `write_first_save` (checked again on its own, as the server's first save calls
      it directly);
    - an autosave: `save::ready_autosave` builds, encodes and checks the record before it
      settles an earlier joiner stage, and returns what there is to write. A save thread is
      started only with that in hand, so a refusal starts none;
    - `GameServer::ready_save`, behind `save_in_background`, `try_save` and `try_save_returning` (the dedicated server, first save included;
      the encode moved up, ahead of `finish_staged_first_save`, the joiner settle and
      the stage);
    - `personal_adapter::write_world_snapshot` (the selected-player snapshot). The saved
      host's first entry into a handed-over world (`personal_adapter::establish_selected_snapshot`,
      from `chunk_stream`) adds the player's record to the snapshot and writes it through this
      guard BEFORE it replaces a frozen joiner seed sidecar with the current record. Until
      2026-12-17 the seed was replaced first (`load_or_bootstrap`), so an entry the guard
      refused left the sidecar changed; stopped between the two writes now, the next entry
      finds the record in the snapshot and writes the sidecar from it;
    - a fork: `scrubbed_fork_saves` reads, scrubs, encodes and checks both saves it
      carries before anything is made; the fork's folder is then reserved by
      `reserve_world_folder` (a create that fails when the folder is there, taking
      the next name), so its cleanup only ever removes a folder that call made, never
      another fork of the same name; `write_fork_saves` writes the checked bytes.

    A refused save writes and deletes nothing: the last `world.dat`, its chunks, the
    autosave and the sidecars (a pending stage included) stay byte for byte. A world
    entry no longer clears an autosave older than `world.dat` at the open
    (`AutosavePolicy::PreferKeepStale`): `chunk_stream` clears it
    (`world_open::clear_stale_autosave`) only after its selected-player writes land,
    so an entry the guard refuses there keeps it.

    **Why a native save failed, by cause** (As built, 2026-12-17). A refused or failed
    save is shown through the same toast as the size refusal
    (`world_exit::save_failed_toast`), worded by `save_failure::Cause::of`. The writers return a
    `String`, and an I/O error's text ends with the operating system's own code, `(os error N)`,
    which is the same in every language. The last such code in the reason decides: ENOSPC and
    EDQUOT are a full disk, EACCES, EPERM and EROFS a refused folder (Windows: 112 and 39, 5 and
    19). The journal's own `save transaction` prefix and the joiner stage's fixed sentences count
    only at the start of a reason. Nothing else is read: no English phrase and no path, so a
    folder's name can never change the class, and an error with no code is "anything else".
    Five classes: disk full, permission denied, a joiner record refused, the save journal or a
    deletion failing, and anything else. The first four are one plain sentence that also says
    the world is still open, the last save is safe and one thing to try ("Free some disk space,
    then save again."; "Try saving again." for a joiner record). Anything else reads `Couldn't
    save: <reason>. The world is still open and your last save is safe. Try saving again.` The
    size refusal is told apart first and keeps its own wording. The log keeps the full reason.

    **A full disk** (As built, 2026-12-17; native only). There is deliberately no free-space
    check before a save: the journal already makes a save that runs out of room leave the last
    save and the autosave byte for byte as they were (below), the player is told it was the
    disk, and an estimate of the room could refuse a save that would have fitted (backups are
    links, filesystems report room in different ways).

    **A full disk inside the save** (tests only, `save_transaction_disk_tests.rs`).
    `fsync::tests::inject_enospc` fails the nth of these boundaries a save reaches with the
    operating system's own ENOSPC: every `open_written` create, every `Written` write, every
    batched file sync, every directory sync, and the renames that publish the undo folder, a staged
    file and the commit. Not injected: standalone file syncs (`sync_file`, `sync_regular`), and
    renames that bypass the journal's helpers (such as a Plan mark's own write). For each of
    manual, superseding, autosave and dedicated saves, and for every boundary in turn, the test asserts the error
    is told as a full disk, no temporary file or undo folder remains, the world folder (last save,
    autosave, folders) is byte for byte as it was, and a retry with room commits the new generation
    once. Two cases need the open-time recovery first: the rename that publishes the undo folder
    and the folder sync straight after it leave the journal behind with nothing else changed. One
    case lands the new save: the folder's last sync, after the commit rename. The tree is then the
    landed save's and the retry changes nothing in it. The fixture has no joiners and links
    backups rather than copying them. No boundary lost data; none needed a fix.

    **Warning and recovery.** A successful local save at 90% or more of
    the reader's limit shows the remaining space and recommends saving
    after small changes. It shows bytes below one MiB and rounds larger
    amounts down to tenths of a MiB. An exact fit saves with zero bytes
    left. The figure describes the last completed save. A single large
    change can cross the limit before any warning.

    **What is taking the space** (native only). When a save is at 90% of the bound or more,
    or is refused as too big, the notice adds one sentence after its existing ones, naming the
    two largest parts in plain words with sizes in MB ("Most of it is chests and other
    containers (12 MB) and Plans (9.5 MB)."; "Most of it" only when those two are at least half
    the file, otherwise "The biggest parts are"). It states sizes and tells the player to
    remove nothing in particular. `save_format::encode_world_save` is the one encoder; after
    encoding, `save_headroom::note_encoded` returns at once below 90% of the bound. Only at or
    above it does it measure each `WorldSave` field's encoded length (`bincode::serialized_size`,
    a size walk, no allocation, no decode), group the fields into plain parts (`Part`) with
    what no listed field covers counted as "other world records", and keep the result with the
    byte length it describes. The notice (`committed_size`, `show_save_failed`, the pause panel
    and the lobby notice after leaving) reads it back only for a save of exactly that length.
    Chunks are separate files and are not part of `world.dat`, so they never appear here. The
    web archive path shows no sentence. Tests: `save_headroom::breakdown_tests`.

    - On desktop and Android the native writer counts the exact encoded
      `world.dat`, including its footer, at the existing pre-commit hook.
      Only a successful commit, including hosted player records, publishes
      the count. The dedicated server reads the same length after publishing
      and warns the operator once on entering the last tenth. A successful
      smaller save below 90% re-arms the warning.
    - In the browser the opener limits the **uncompressed archive** to
      `MAX_IMPORT_DECOMPRESSED_BYTES` (512 MiB). The packer's existing
      counter includes headers, chunks, images, padding and the trailer.
      The count travels with the pending save until IndexedDB commits.
      The archive writer stops at the limit, so its refusal names the cap
      without estimating the unbuilt remainder. Browser quota and free
      disk space are separate limits. Neither warning measures them.
    - The pause menu keeps the warning in its scrolling section on phones
      and tablets so the save buttons stay in reach. A periodic save updates
      the figure quietly within the warning range. The first exact fit also
      gets a toast. A manual save repeats the warning, including on a return
      to the lobby if no higher priority notice needs that space. Every
      visit starts with no size estimate. Measurement requires no extra
      snapshot, file or network request.

    A native size refusal says how many **bytes over** the limit the
    record would be. A failed Save and Quit stays in the world. Keep it
    open while retrying. Player one's pack is saved in both the legacy
    inventory and the players table. Its off-hand uses a single entry
    in `player_offhands`. If that hand is empty, the game can point to
    the largest unlocked Plan or book in the pack and suggest moving it
    there before retrying. On refusal only, it measures the candidate
    payloads and allows for the off-hand table and web tar padding.
    The player makes the move with the usual inventory controls. The game
    never discards or moves anything to make a save fit. This can recover
    a small overrun without sacrificing the item. It cannot guarantee that
    the next save will fit. With no candidate, the guidance warns about
    losing unsaved changes and suggests reversing a recent addition only
    where safe. Quitting after refusal keeps the last committed native
    autosave if present. A first save may have no earlier copy to return to.

    Native autosaves retry at each interval. The size refusal toast
    repeats at most once every 10 minutes until a save fits again
    (`GameState::autosave_failed`, `SessionSaves::too_big_told`). The
    dedicated server keeps running and retries at every autosave. It
    rate-limits the refusal log to once every 10 minutes
    (`server::TOO_BIG_LOG_EVERY`, `GameServer::too_big_logged`), logs
    "Autosaved" only when the save lands and reports a successful retry.
    Keep a private backup of the complete world. A shared export can omit
    private records. No save format or protocol change.

    Tests: `test_integration/save_guard.rs` lowers the bound per thread
    (`save_format::with_world_dat_cap`) and checks each writer refuses one byte over
    and leaves the tree byte-identical (an autosave beside it, and a committed first
    save whose `chunks.new/` is not yet published, included), saves at exactly the
    bound, refuses a fork whose autosave alone is too big without removing another
    fork's folder of the same name, keeps a stale autosave until the entry's clear,
    and lints that each writer (and each host save arm, and `chunk_stream`'s clear)
    runs the guard before its first destructive step.
    `test_integration/save_guard_sidecar.rs` opens a handed-over world whose sidecar is
    the frozen seed: one byte over, the folder stays byte-identical, seed included; at
    exactly the bound the seed is replaced by the record the snapshot carries; and a lint
    keeps the snapshot write ahead of the sidecar write.
    `joiner_stage_tests::a_host_save_too_big_to_save_leaves_a_pending_stage_untouched`
    runs the real hosted save and autosave over a stage cut short after its commit.
    `save_headroom` and `save_guard` check the threshold and retries, including
    a marked Plan, a paid stack and the unchanged earlier saves.
    `world_archive` checks the measured tar against decompression and reopens
    a book after an off-hand retry. `menu_phone_panels_tests` checks the
    warning and Save on phones and a 4:3 tablet.

    **Known limits:** a retained handover copy refused by the guard reports
    uncertain durability rather than the guard's words. The order lint reads fixed function bodies and
    spellings, so it catches a moved step, not every bypass. The native
    guard counts `world.dat` only. Chunk files, sidecars and `exhibits.json`
    have separate reads. A browser save or export may fit its archive
    limit and still exceed the native limit on import (`write_world_folder`).
    Every native save, including the autosave, must fit the same record
    bound. There is no general way to shrink every oversized world. Leaving
    without another successful save loses any changes since the last one.
  - **A world's first save stages its chunks, commits with `world.dat`, then
    publishes** (`save::write_first_save`; `save::is_first_save`: no `world.dat` and
    no `chunks/*.chunk` yet; used by `write_world_folder`, so `save_world` and the
    imports, and by `GameServer::try_save`). Every loader marks a column with ANY
    saved chunk as loaded and never generates the rest of it, so a first save that
    wrote its chunks one by one into `chunks/` and was cut short left permanent
    holes — and writing `world.dat` first (the previous rule) still left holes. The
    order now:
    1. every non-empty chunk is written into `chunks.new/` (one left by an earlier
       first save cut short is cleared first — it was never committed), up to 128
       at a time: each group is written, made durable together
       (`save::sync_staged`), then renamed. Then three folder syncs: `chunks.new/`,
       the world folder, which names it, and the worlds folder, which names a new
       world;
    2. `world.dat` is written, given a modification time later than any
       `autosave/world.dat` (`save_transaction::order_world_data`), made durable
       and renamed — the commit point. The staged chunks are noted as on disk
       (`note_disk_chunk`) at once, before anything that can still fail. Then
       `world_dat_committed`: the world folder's sync (so the rename in step 3 can
       never be durable without `world.dat`), and only after it the live session's
       save drops the autosave (below). Noted only after step 3 (the previous rule), a publish that failed (a
       Windows antivirus lock on the rename) left the next save to publish them
       without knowing they were on disk, so a chunk mined out since came back;
    3. `chunks.new/` is renamed to `chunks/` (`publish_staged_chunks`): an empty
       `chunks/` is removed first, one holding anything else (a stray `.tmp`) is
       kept aside whole as `chunks.corrupt-<ts>`, and it never publishes over a
       saved chunk. The world folder is synced once more, and again after the world's
       info is written.

    **Every sync in a first save returns its error** (2026-12-14). Until then the
    chunk files were never synced, only their folder, and a failed folder sync was
    logged and ignored — and then the live session's save deleted the autosave. A
    power cut within about half a minute of a world's first save could leave
    `world.dat` beside empty chunks, with the only good copy gone. An import and the
    dedicated server's first save went the same way. Killing the process cannot show
    this, as the kernel still holds the bytes, so the tests (`save_first_tests.rs`)
    record the order of the syncs and renames and fail the syncs one at a time.
    Where a folder can't be opened for a sync (Windows), `fsync::sync_dir` skips it,
    as before; the files are synced everywhere.

    A chunk that can't be written or synced fails the save before `world.dat`. Cut
    short before step 2 there is no `world.dat` and no `chunks/*.chunk` — the world is
    still new, or still its autosave (`chunks.new/` does not count as saved), and the
    next save is a first save again. A sync that fails after the rename of `world.dat`
    reports the save as failed and keeps the autosave, which is the older copy: the
    next open takes `world.dat`, finishes step 3 and then clears the autosave. Cut
    short after step 2, the next native load of `world.dat`
    (`load_world`, after the decode) or the next save (`save_world`,
    `write_world_folder`, `GameServer::try_save`) finishes step 3
    (`finish_staged_first_save`), before anything is read or deleted; a
    `chunks.new/` without a `world.dat` is left alone. A `chunks.new/` beside a
    `world.dat` AND saved `chunks/*.chunk` is stale — after a downgrade, an older
    build without staging saved over a committed first save it couldn't see, so
    the `chunks/` beside `world.dat` is newer — and is set aside whole as
    `chunks.new.stale-<ts>` (third review, 2026-10-06: it was refused at every load
    and save, forever). Later saves use the journal below.
    Tests cut a first save short at
    every chunk boundary and just before the publish (`save::FIRST_SAVE_CUT`) and
    check that the folder is new or whole — and one lets the next SAVE, with no
    open in between, finish the publish and delete a chunk mined out since.
  - **A fork is durable before it is reported done** (2026-12-14, `save::fork_world`).
    Its chunks and player records are synced in the same groups and their folders
    after them, then its info is written, then its saves (the autosave before
    `world.dat`, each given its source's time before its sync), then the fork's folder
    and the worlds folder are synced. `world.dat` goes in last, so a fork cut short is
    a folder the lobby does not take for a world with holes in it. Any error, a failed
    sync included, removes the part copy and is reported.
  - **A failed save is never silent (review 2026-10-06).** Pause → Save clears the
    crash-recovery autosave only once the save landed (it was cleared after a
    failed save too); any failed save shows *"Couldn't save: <reason>. Your last
    save is safe."* (`world_exit::save_failed_toast`, drawn over the pause menu as
    well). `leave_world` returns whether the player left: when its save fails —
    Save & Quit, Trial Leave, the end cards, the J-board arena hop, the skin-paint
    hop, the window close — the player stays in the world, still live and nothing
    torn down, with that toast, to retry or deliberately "Quit without saving".
  - **A failed save never funnels the player into deleting the autosave** (second
    review, 2026-10-06). `world_exit::SessionSaves` on `GameState` records what the
    session's saves have left the crash-recovery autosave guarding: `save_failed`
    (a manual or periodic attempt failed, including a refusal before encoding
    or writing), `opened_from_autosave` (set in `chunk_stream::begin_load`) and
    `close_save_failed`. A successful manual save resets this state, as does
    every world entry and exit. A later periodic save keeps the guard in place.
    While `keeps_autosave()` (`save_failed || opened_from_autosave`) holds,
    "Quit without saving" (`SaveChoice::Discard`) keeps the autosave, like a
    window close or a dropped connection does (`should_clear_autosave(.., keep_autosave)`),
    and the pause menu says so rather than promising a discard — the button reads
    *"Quit — your autosave from <age> is kept"* with *"Anything since your autosave
    from <age> will be lost."* under it (`save::autosave_age`). A failed
    window-close save (`GameState::close_window`) sets `close_save_failed` and
    appends *"Close the window again to try once more and quit — if the save fails
    again, your autosave from <age> is kept."* (or *"… the game quits without
    saving."* when none is kept) to the toast. The NEXT close tries the save once
    more and quits either way (`world_exit::after_close_save`): when it fails again,
    by a `SaveChoice::Abandon` that keeps the autosave — so a save that keeps
    failing never traps the player in the world, and a close never quits without
    first trying to save (third review, 2026-10-06: the flag used to make every
    later close quit unsaved, however much was played since). A successful manual
    save clears the flag.
  - **A later native save recovers as a unit** (`save_transaction.rs`, December 2026).
    Previously the server could publish a new chest inventory after a chunk write
    failed. Even a writer that returned an error could leave a mixed column.
    Manual saves, autosaves, hosting and dedicated saves now use the same sequence.
    1. Run the size, format, authority and handover checks and settle the previous save.
       Capture failures stop the new save. Hold the world's advisory lock for the transaction.
       Under `.save-preparing/`, keep a numbered hard link to each existing file about to
       change. A link is safe because no writer edits these files in place: each is
       replaced by a rename or removed. Fall back to a copy preserving the modification
       time where hard links are unavailable. Record absent destinations too. The versioned, checksummed manifest names typed
       records and chunk coordinates. The backup covers the target world record, changed
       and deleted sections, any metadata being written, joiner recovery data for an
       autosave, and the old autosave record when superseded.
    2. Sync the manifest together with any copied backups, then the directory. Rename it to
       `.save-undo/` and sync the world
       folder before staging any new joiner records (§8.2.1). Apply deletions, changed
       chunks, the world record and metadata. A superseding save also removes
       `autosave/world.dat`. Sync affected directories. A failure restores the backups
       and removes files that were previously absent.
       Stage up to 128 changed sections beside the files they replace, make all of them
       durable, then rename them one at a time. The world record and its metadata join
       the last group and are renamed after its sections. The order for every file is still write, sync, rename. December
       2026: a separate sync for each section held one frame for about 300 ms at the
       five-minute autosave. Starting the writes together and waiting for them side by
       side (`fsync::sync_batch`) lets the filesystem settle them in shared commits.
       Up to 64 threads wait at once, because the kernel merges drive flushes that wait
       together: 64 small files took 24 ms with 8 threads and 10 ms with 64.
       The caller retains and joins every started worker before leaving
       the batch. If another worker cannot start, the caller and the workers
       already running finish the queue. The same indexed file errors apply.
       The manifest is written under its own name, because nothing reads the preparation
       directory before its rename. These two changes save two filesystem commits,
       about 13 ms a save on the reference laptop. Five remain for a small save.
       Never drop the syncs to save time. Two orders must stay apart: the undo directory is
       durable before the first live change, and every live change is durable before the
       undo directory is released. The undo directory is released on the promise
       that every replacement is already on the disk. Set the world record's time
       before its sync. Recovery removes any staged file an interrupted process left.
    3. Rename the undo directory back to the preparation name and sync the world folder.
       The running session records the newly written sections as soon as the
       rename succeeds. A failed final sync still reports a save error. Previously
       a player who mined out a new section before retrying could keep the goods
       and get the block back on reload. If `.save-preparing/` remains, sync
       the world folder before selecting or publishing player records, setting
       aside orphaned autosave files or reusing that directory. A sync of
       `autosave/` alone cannot confirm the decision in its parent. Until this
       succeeds, leave the records and backups in place and report the error.
       The presence of `.save-undo/` always
       selects rollback, including after a second interruption. An ordinary open, lobby
       listing, metadata edit or later save completes recovery before using the world.
       Check all required entries and backup files before applying a recovered manifest.
       If recovery fails, retain the journal and refuse to proceed. A read-only Keep
       restore refuses a pending journal and changes no files.
    4. After commit, publish any staged joiners and clean up a superseded autosave.
       On first save, `AtCommit::DropAutosave` still drops it at the world record rename.
       A dedicated save and an import leave the autosave in place. An explicit discard
       removes the autosave record before removing its remaining files. A new autosave
       sets aside any orphaned chunks left without an autosave record.
    This changes no chunk or `world.dat` layout. Older engines cannot interpret an
    outstanding undo directory. Recover with the writing engine before downgrading.
    Required spare space includes the new changed files, the manifest and, on
    filesystems without hard links, copies of the replaced files.
  - **The autosave writes on its own thread** (2026-12-14, `background_save.rs`; native
    only, the browser's path is unchanged). It used to hold the game while it compared and wrote
    every saved section, which grew with the age of the world.
    - *One moment.* In one call, with no tick inside it, the game thread takes every section the
      save may write (`World::save_copy`), then builds, encodes and checks `world.dat`, finishes an
      earlier save's joiner stage, reads the metadata (`save::ready_autosave`) and takes the
      joiners' records. Bags, chests and blocks are all from that call. Nothing the thread writes
      comes from the live world.
    - *Shared sections.* `World` holds each section behind an `Arc`, and the copy shares them. Every
      write goes through `Arc::make_mut`, so a section is copied only if it changes while a save
      still holds it, and the copy keeps its moment. Anything new that writes a section must do the
      same, and should not take a section for writing when nothing in it changes. The copy keeps its
      sections in its evicted store, whose columns a save always writes, pristine sections included.
    - *The same transaction.* The thread runs `save_transaction::write` on the copy, then publishes
      the joiners' records, in the order of §8.2.1. A crash at any point opens as the save before
      it or as the whole of this one.
    - *One at a time.* An autosave due while one is being written waits and takes its own later
      moment, so a build captured meanwhile is in it. The copy shares the world's list of sections
      known to be on the disk, noted as each generation lands, even if the last sync then fails.
      The next save therefore knows every file this one wrote, and can record a section mined out
      since as empty. Without that the block would be both in the bag and back in the world.
    - *Who waits.* Save, Save and Quit, every other way out, closing the window, leaving or taking
      down a Library drawing, preparing quests and handing the world over all finish the autosave
      first (`finish_background_save`), then do what they always did, on the game thread. Fork and
      export wait in `generic_copy_guard`, and the rest as in the next point. Dropping the game
      waits too, before it lets go of the world's session lock. Nothing is cancelled. Save and Quit
      can take up to twice as long if an autosave has just begun.
    - *Failure.* A thread that can't start, dies, or meets a disk error is one failed autosave: the
      player is told at the next frame, as before, and the last save stays. Nothing has been
      crossed off, because the next save compares with the files themselves. A departed player's
      record is let go only once a save that holds it has landed. If a manual save is what finds
      the failure, only its own result is shown.
    - *Memory.* One copy at a time, sharing at most 32,768 sections (`MOST_SECTIONS`). Only a section that
      changes while the save runs is copied, at 12.8 KB, so a few seconds of play copy a few hundred.
      Beside it the save holds `world.dat` (at most 64 MiB) and, on a host, at most 256 joiner
      records of 64 KiB, twice over. A world with more sections saves on the game thread, as before.
    - *The dedicated server.* Its periodic save (`GameServer::save_in_background`, every 60 seconds
      by default) works the same way and writes what `try_save` writes: every held section, with
      no metadata, and the exhibits file after the commit. `ready_save` makes both ready, size guard
      and joiner records included. `server_main::run` settles a finished save on its next turn. One
      save runs at a time, and one that falls due meanwhile is asked for again. A world's first save
      is written on the server's thread. So is every save whose result the caller needs: the last
      one as the server stops, a Keep checkpoint, a role cut and a change to a Library shelf. Each of
      those waits for a save under way first, so it knows every file that one wrote. In the
      eight-hour run of 14 December 2026, with ten guests, the once-a-minute save made the server
      miss its 50 ms slot 112 times.
    - *Still on the game thread:* building and encoding the record, finishing a joiner stage an
      earlier save left, and making a held Plan or an imported world's proof durable where
      building the record needs it.
    - *Who placed each block* is kept in cell order (`authorship::Cells`), so the record copies it.
      Sorting every section again at each save took 24 to 36 ms for 2,000 sections with one cell
      in eight placed by players.
    - Tests: `background_save_tests.rs` (no disk wait on the game thread, play during a save, a stop
      at every step of the writing, a failure after it landed, a thread that dies or can't start, the
      bound), the `Background` and `Dedicated` routes in `joiner_stage_tests.rs`, the order lint in
      `test_integration/save_guard.rs`, and on a local GPU
      `test_game_harness/tests/background_save.rs`, `library_local.rs` and
      `test_integration/handover_game.rs`.
  - **Whoever touches a world's folder during a save waits for it** (2026-12-14,
    `save_busy.rs`). Until then nothing in a process saved at the same time as
    anything else, so a reader or writer that met the world's save lock was refused:
    a first Satori was forgotten and a joining player turned away. A folder is marked
    busy before a save thread starts and cleared when the mark is dropped, including
    by a panic. `save_transaction::recover` and `write`, `save::read_world_meta` and
    `save_fence::raise` wait for the mark first. The thread doing the save is exempt
    and never waits for the game. Tests: `save_busy_tests.rs` and
    `joiner_stage_tests::a_player_joining_during_a_save_is_admitted_with_what_it_saved`.
  - **A lock held by a program being started is not a save** (2026-12-18,
    `save_transaction::lock`). When any thread of the process starts a program, the new
    process holds a copy of every open file, the save lock's included, until the program
    begins (the lock file is closed on exec, not at the copy). For that moment the lock
    looks taken by nobody who is saving, so an open or save that met it was refused with
    "world save in progress" (seen as a rare failure of the interrupted-save tests under
    the full parallel test run, where other tests start the test program). Every save and
    every open now retries a held lock for 250 ms (`STARTING_PROGRAM_GRACE`) before it is
    refused; a stopping server's last save still waits up to 30 seconds. A genuinely held
    lock (a console export) is refused after the 250 ms. Test:
    `save_transaction_tests::a_lock_still_held_by_a_starting_program_does_not_stop_the_next_open_or_save`.
  - **An import never writes into a taken name** (review 2026-10-06). `.axeworld`
    and `.axeprofile` imports name against EVERY entry under the worlds root, not
    the lobby list (which shows only folders with a save to open and hides the
    Workshop), so they can't write into the native Workshop, a chunks-only or
    autosave-only folder, or over a stray file; `write_unpacked_world` also refuses
    an existing folder outright. An import that fails part-way removes the folder
    it created (it is the import's own, checked above), so a half-written world is
    never left for the lobby to list once `world.dat` is in it.
  - **Proof-of-Play secret**: a legacy meta without `pop_secret` gets one in the
    lobby (`apply_world_seed`), but on native it is persisted only once the world
    has opened (`persist_pop_secret_if_missing` in `begin_load`), so a refused world
    is never written.
  - **Trial arenas** are planned from the disk BEFORE anything is wiped or written
    (`world_open::plan_arena_folder`, native): `world_open_refusal` first, then
    `is_new_world` — anything saved counts, not just a folder the lobby lists. A refused arena is neither wiped, re-created nor
    entered. A Resume arena holding chunks but no `world.dat` is resumed (and so
    refused by the open, untouched) — it used to get a fresh meta written over its
    real one first; a Reuse arena in that state is wiped and regenerated instead of
    refused on every launch. The web still plans from its lobby list.
  - **Web**: the IndexedDB / cloud load already stayed in the lobby on failure (the
    fresh-world branch runs only when there is no record at all), but it now shows
    the notice for every failure, not just a newer build, and the play path unpacks
    with `world_archive::unpack_world_to_play`, which refuses a damaged chunk rather
    than skipping it — skipped, the chunk would regenerate and the next save would
    repack the record without the original (the web has no side file to keep it
    in). The upgrade backup also refuses damaged chunks. Import, ordinary
    lobby backup and replay stay lenient (the original is untouched).
  - **Remaining limits.** Old mixed saves lack the information needed to recover
    a previous generation. Keep the legacy repair and provenance tests.
    `World::set_block` still
    auto-creates a chunk for an unloaded cell (known debt), so a non-air write into
    a column the streamer had dropped can overwrite the real file.
  - The first **non-append** change to `WorldSave` itself (reorder / removal /
    retype), and the bincode 1 → 3 move, need a real migration keyed on this
    version.
- Major changes (layout reorganization): New version number, migration code in
  `migration::v{N}_to_v{N+1}` module. Lazy per-chunk migration on load.
- Full-world migration tool: `axenstax-migrate` CLI that reads an entire world and
  rewrites it in the latest format. Optional but recommended before major engine updates.

#### D2c-2 steed keeping and marker-safe cargo (2026-10-13)

`SavedTamedPetData::Steed3` is appended after every existing variant (including
Authored): species, the frozen
HorseData gameplay fields, an explicit Npub/LegacyLocal keeper and an optional
27-slot wooden pack. HorseData's runtime keeper and pack remain serde-skipped;
the older Steed/Steed2 positional bytes and full-body local Plan readers remain
readable. The appended nested variant uses save layout revision 2 independently
of the pack wire version 91. The inherited handover WorldSave is version 53 with
53 fields; its last optional local-personal field uses layout revision 0, and its
provisional revision 1 reservation is unused. Older footer-aware
builds refuse the newer layout before decoding or writing it.

Cargo uses the existing sidecar's exact SavedSlot/Plan-marker encoding, extracted
without changing its enum/field order or golden bytes. Ordinary counts, metadata
and slot positions must round-trip exactly; malformed/clamped values refuse the
capture. A local Plan body is checked into the private Plan store before any
marker-only world write. Native capture uses the same `plan_store::keep_held`
lock as accepted Plan copies. For each actual body it checks the bounded file
against the marker, repairs missing or damaged bytes from the held Plan and
records the existing permanent `.held` flag. A refused copy elsewhere can no
longer sweep that file. This costs a checked read and directory syncs where
supported. The flag can outlive the world, including a later failed world
commit. Failure to retain the Plan refuses capture before the world write and
leaves the held body available for retry. A marker alone never creates a body
or a flag. The web taster keeps its existing IndexedDB path.

Local reads resolve the same marker and recorded development when the body
exists. Missing or inconsistent bodies remain stubs with that marker.
Dedicated reads retain markers only. These
records authorise no network Plan-body transfer. All startup/resume paths share
saved-pet restoration, including the dedicated server. Joiners captured by a world save follow §8.2.1.
The same commit includes players who disconnected since the previous save.

Before sending a native pack press other than Close, the visitor also uses
`keep_held` on the complete private Plans already in their own window (Spec 04
§4.2h.1). A Close that moves every held Plan intact requires no new file.
A pack reply that would discard a body first rechecks its file, including on
Close. The visitor's files stay on that device. Their host record can only
restore such a Plan by marker. Losing the visitor's store after the check, or
returning on another device without the file, can still leave a stub.

#### The size of an item, and the handover checkpoint's ceiling (measured 2026-12-17, no format or protocol change)

- **`Item` is 16 bytes (it was 200).** A Plan's and a Book's bodies are boxed (`Item::Plan(Box<PlanData>)`,
  `Item::Book(Box<BookData>)`), so an `Option<ItemStack>` slot is 24 bytes (it was 208). The decode budgets charge
  every sequence element at its in-memory size, so a chest slot used to cost over 200 bytes whatever it held. A
  `Box<T>` is written as `T`: the save and wire bytes are unchanged (`boxing_a_plan_or_a_book_leaves_every_byte_where_it_was`
  builds the old bytes by hand; the size bound is `an_item_and_its_slots_stay_small`). A boxed body is its own
  heap block, so each of the two variant fields is a named, byte-transparent serde newtype
  (`item::BOXED_PLAN`, `item::BOXED_BOOK`); both decode budgets (`charged_decode`, `deserialize_newtype_struct`)
  charge `size_of::<PlanData>()` or `size_of::<BookData>()` at their element rate before decoding it
  (`a_boxed_body_is_charged_to_both_decode_budgets`). A Plan or a Book in a slot therefore costs its slot plus
  its body; only an empty or ordinary slot is cheap. The pending-window accounting
  (`window_events::strict::item_heap_bytes`) counts the whole boxed body, a Book's buffers included, and a
  whole-window replace counts the off-hand.
- **World open (1 GiB budget).** A full 72-slot chest now charges about 3.6 KB (it was about 30 KB): 50,000 full
  chests (a 30 MB `world.dat`) charge 180 MB and open (`fifty_thousand_full_chests_open_inside_the_budget`); about
  298,000 full chests would fit in the 1 GiB decode budget alone, where about 35,000 did before. That is a
  ceiling of the budget, not of the world: the 64 MiB `world.dat` cap binds first, at about 112,000 full chests of
  Block items.
- **The handover checkpoint reader** (`handover::checkpoint::bounded_decode::world`) keeps its own stricter budget:
  128 MiB at four times an element's size plus 128 bytes per element. That, not the 64 MiB `WORLD_DATA_BYTES` cap,
  is the ceiling for a world of many small rows. Measured with
  `handover_checkpoint_ceiling_measurement` (an `#[ignore]` test; i5-1235U, 30 GB RAM, **debug build**, one
  thread): a world of full Satori chests is read up to 7,769 chests (a 4.4 MB `world.dat`; about 1,900 chests,
  1.1 MB, before the item change), a world of block-state rows up to 654,601 rows (8.1 MB). 1 MB: encode 4 ms,
  decode 30 ms; 4 MB: encode 14 ms, decode 108 ms (full chests); the process's peak resident set was 67 MB at
  4 MB and 281 MB by the 64 MB encode. Past the ceiling the reader refuses within about 30 ms
  ("strict bounded payload"), before it has allocated more than the budget; a file over 64 MiB is refused
  by length alone. So a world over roughly 4 to 8 MB of dense rows cannot be handed over at all today; the
  budget, not time or memory, is the limit.

### 8.5 Sleeping Worlds (Personal Tier)

When a personal world has no connected players:

1. All DIRTY chunks are saved.
2. All chunks are unloaded from memory.
3. The world runtime (tick loop, entity systems, etc.) is shut down.
4. The world's process/task is terminated.
5. Only the region files and metadata file remain on disk.

**Cost**: Storage only. A typical personal world with 500 explored chunks (common for
casual play) consumes approximately:

```
500 chunks * ~4 KiB compressed average = ~2 MiB on disk
+ metadata file: ~4 KiB
+ block ID table: ~2 KiB
Total: ~2 MiB per sleeping world
```

At $0.023/GB/month (S3 Standard): **$0.00005/month** per sleeping world. Effectively
free.

**Wake-up sequence**:
1. Player connects to the platform, requests their world.
2. Orchestrator assigns a worker node.
3. Worker loads world metadata + block ID table.
4. Worker begins loading chunks around the spawn point / player's last position.
5. Player receives chunks and can begin playing within 2-5 seconds (cold start target).

---

## 9. World Metadata

### 9.1 Metadata File

Each world has a metadata file: `world.dat` (bincode-serialized, zstd-compressed).

```rust
struct WorldMetadata {
    // ─── Identity ───
    /// Unique world ID (UUID v4).
    world_id: Uuid,

    /// Human-readable world name.
    name: String,

    /// World format version.
    format_version: u16,

    // ─── Generation ───
    /// World seed.
    seed: u64,

    /// World generator ID (e.g., "genesis:overworld", "genesis:flat").
    generator: String,

    /// Generator-specific settings (JSON blob for flexibility).
    generator_settings: String,

    // ─── Dimensions ───
    /// Minimum Y coordinate (default: -64).
    y_min: i32,

    /// Maximum Y coordinate (default: 383).
    y_max: i32,

    /// World border radius in blocks (default: 30_000_000).
    world_border: i32,

    // ─── Spawn ───
    /// Default spawn point.
    spawn_x: i32,
    spawn_y: i32,
    spawn_z: i32,

    /// Spawn radius for randomization (blocks).
    spawn_radius: u16,

    // ─── Time & Weather ───
    /// Current world time in ticks (0 = dawn, 24000 = full day cycle).
    world_time: u64,

    /// Current day count.
    day_count: u64,

    /// Whether the day-night cycle is enabled.
    day_cycle_enabled: bool,

    /// Current weather state.
    weather: WeatherState,

    /// Ticks remaining for current weather before next transition.
    weather_duration: u32,

    // ─── Game Rules ───
    /// Game rules as a key-value map.
    game_rules: HashMap<String, GameRuleValue>,

    // ─── Registry ───
    /// Block ID table: maps numeric ID -> namespaced string ID.
    block_id_table: Vec<String>,

    /// Biome ID table: maps numeric ID -> namespaced string ID.
    biome_id_table: Vec<String>,

    // ─── Statistics ───
    /// Total ticks the world has been active (the world-clock; advances only
    /// while the world is being played, NOT wall-clock). The lifetime
    /// "how long this world has been played".
    total_ticks: u64,

    /// Creation timestamp (Unix seconds).
    created_at: u64,

    /// Last played timestamp (Unix seconds).
    last_played_at: u64,

    /// Total play time in seconds.
    total_play_time_seconds: u64,

    // ─── Proof-of-Play stats (universal — present in EVERY world) ───
    // These are core per-world lifetime stats, not a game-mode/scenario
    // feature. Every world anyone creates carries them. Added 2026-06-03.

    /// Cumulative Proof-of-Play **work** done in this world: the sum of each
    /// broken block's work value, incremented on every successful
    /// `can_harvest` break. "How much work has this world done." See Spec 6 §2
    /// and `docs/foundations/2026-06-03-work-based-hashing.md` (work = f(hardness)).
    total_work: u64,

    /// Whether this world's **Genesis Block** — the first Satori mined in it —
    /// has been claimed. One per world (Spec 6 §2.2c.5a).
    genesis_block_found: bool,

    /// The `total_ticks` value at which the Genesis Block was mined (active
    /// world-clock time-to-genesis). `None` until claimed. E.g. a Satori
    /// speedrun reads this as its result.
    genesis_found_at_tick: Option<u64>,
}

enum WeatherState {
    Clear,
    Rain,
    Thunder,
}

enum GameRuleValue {
    Bool(bool),
    Int(i32),
    Float(f32),
}
```

### 9.2 Default Game Rules

```
do_daylight_cycle:    true     -- Advances time
do_weather_cycle:     true     -- Weather changes naturally
do_mob_spawning:      true     -- Hostile/passive mob spawning
do_mob_griefing:      true     -- Mobs can modify blocks
do_fire_spread:       true     -- Fire spreads to flammable blocks
do_tile_drops:        true     -- Blocks drop items when broken
keep_inventory:       false    -- Players keep items on death
mob_spawn_radius:     128      -- Distance from player for mob spawning
random_tick_speed:    3        -- Random ticks per chunk section per tick
max_entity_count:     200      -- Per chunk column entity cap
pvp_enabled:          true     -- Player vs player damage
tnt_explodes:         true     -- TNT is functional
fall_damage:          true     -- Players take fall damage
natural_regeneration: true     -- Health regenerates when food is full
```

### 9.3 Persistence

`world.dat` is saved:
- On every autosave cycle (alongside chunk saves).
- On graceful shutdown.
- On explicit save command.

The save is atomic: write to `world.dat.tmp`, then rename to `world.dat`. This prevents
corruption if the process is killed during the write.

### 9.4 World Directory Layout

```
world/
  world.dat                  -- World metadata (Section 9.1)
  world.dat.bak              -- Previous save (rotated backup)
  region/
    r.0.0.gbr                -- Region files (Section 4)
    r.0.-1.gbr
    r.-1.0.gbr
    ...
  entities/
    e.0.0.gbe                -- Entity data per region (same 32x32 grid)
    ...
  players/
    {uuid}.dat               -- Per-player data (position, inventory, health)
    ...
  plugins/
    {namespace}/
      data/                  -- Plugin-specific persistent data
        ...
```

**Entity storage note**: Entities (mobs, items, vehicles) are stored in separate entity
region files (`*.gbe`) rather than alongside chunk block data. This separation avoids
rewriting chunk block data when only entities have changed (entities change far more
frequently than blocks). The entity region file format mirrors the chunk region format
(Section 4.2) but payloads contain serialized entity lists instead of chunk columns.

### 9.5 Profile Bundle — `.axeprofile` (delivered 2026-09-06)

**Purpose.** Web saves live in the browser (IndexedDB) and are local-only by design. A
player moving to the desktop app needs to carry the **whole profile** across in one go —
every world *and* their Trials records — not one world at a time.

`.axeprofile` is a **container**, not a second world format. A world entry carries the
**exact `.axeworld` bytes** produced by the existing archive packer (`world_archive::pack_world`
— Section 8), so the two can never drift. Implementation: `game/engine/src/profile_bundle.rs`
(cross-platform, no dependencies).

**Byte layout** (little-endian throughout):

```
offset  size  field
0       8     magic          b"AXEPROFL"
8       1     format version u8 (currently 1)
9       4     entry count    u32
then, `count` times:
        1     kind           u8   (1 = World, 2 = Trials; other values reserved)
        4     name length    u32  (bytes of UTF-8)
        n     name           UTF-8
        4     payload length u32
        m     payload        raw bytes
```

| Entry kind | `name` | Payload |
|---|---|---|
| `World` (1) | the world's name as saved in the browser | a `.axeworld` archive, verbatim |
| `Trials` (2) | a label (readers key off `kind`) | `TrialBests::to_json` |

**Reader rules.**

- **Unknown `kind` bytes are skipped, not fatal.** The length fields describe every entry
  exactly, so the reader steps over an entry it doesn't understand and keeps its framing.
  A *new entry kind therefore needs no version bump*; bump `format version` only for a
  layout change.
- **A short read anywhere is a clean `Truncated` error**, never a panic. A payload length
  above 512 MiB is rejected before allocation (corrupt-input guard).
- **A version the build doesn't know is refused by name** ("made by a newer version …"),
  never guessed at.

**Import semantics (native).** Each `World` entry is written as a new world folder; the
`Trials` entry is **merged** into the local store keeping the better of each record (fewer
ticks wins on a race best, completed challenges are a union, the faster rival ghost wins).

**Conflict policy — INTERIM.** A world whose slug already exists in `worlds/` is imported
under the display name `<name> (web)`, then `(web 2)`, … The corresponding folders
are `<name>_web`, `<name>_web_2`, … A profile import recognises the old suffixes
when choosing a display name. Home lines accept the earlier exact ` (web)` and
` (imported)` forms (also with a canonical number from 2) after a slug, keeping
the full folder name and checking the same path, owner and world identity.
Both archive and profile imports reserve a fresh directory with exclusive
creation before writing and only clean up that reservation. An existing
entry, even a file or a hidden world, cannot be claimed by a competing import.
An archive uses the same slug and numeric collision rules as a fork. The
summary states imported / renamed / failed counts. This is a **placeholder for an owner
decision** (last-writer-wins by save version vs merge vs prompt — see `docs/roadmap.md`,
"Take your worlds to native"), implemented at exactly one site
(`native_world_io::keep_both_name`) so it is cheap to replace.

**Boundary.** Purely local: a browser download on one side, an OS file picker on the
other. No upload, no server call, no identity — the same posture as `.axeworld`.

---

## Appendix A: Size Estimates

| Scenario | Explored area | Compressed disk size | Memory (loaded) |
|----------|--------------|---------------------|-----------------|
| New personal world (1 hour play) | ~200 columns | ~1 MiB | ~12 MiB |
| Active personal world (50 hours) | ~2,000 columns | ~10 MiB | ~40 MiB* |
| Social world (200 players) | ~50,000 columns | ~250 MiB | ~200 MiB* |
| Event world (5,000 players) | ~200,000 columns | ~1 GiB | ~800 MiB* |

*Memory figures assume only chunks within max view distance of active players are loaded.

## Appendix B: Format Magic Numbers

| File type | Extension | Magic bytes | ASCII |
|-----------|-----------|-------------|-------|
| Region (blocks) | `.gbr` | `0x47425246` | `GBRF` |
| Region (entities) | `.gbe` | `0x47424546` | `GBEF` |
| World metadata | `.dat` | `0x47425744` | `GBWD` |
| Snapshot manifest | `.gbsnap` | `0x47425350` | `GBSP` |
| Profile bundle | `.axeprofile` | `AXEPROFL` (8 bytes, ASCII) | see §9.5 |

## Appendix C: Glossary

- **Block state ID**: The 32-bit value combining a 16-bit block type ID and a 16-bit
  state index. Uniquely identifies a specific block configuration.
- **Chunk section**: A 16x16x16 cube of blocks, the fundamental unit of block storage.
- **Chunk column**: A vertical stack of chunk sections sharing the same (X, Z) chunk
  coordinates.
- **Region**: A 32x32 grid of chunk columns, the unit of disk I/O.
- **Palette**: A lookup table mapping small indices to block state IDs, enabling
  compressed storage when a chunk contains few distinct states.
- **Tick distance**: The radius around a player within which chunks are actively
  simulated.
- **View distance**: The radius around a player within which chunks are loaded and
  visible but not necessarily simulated.
- **Sleeping world**: A world with no connected players whose runtime has been shut down,
  persisting only as files on disk.


### Handover local personal snapshot (private checkpoint, final gates pending)

WorldSave appends `local_personal` after `rig_clips`: a bounded optional canonical
v3 personal record, selected together with the actual primary/recovery-autosave
world snapshot. WORLD_SAVE_FIELD_COUNT is53, SAVE_LAYOUT_REVISION remains0 and
SAVE_FORMAT_VERSION is53. This is an appended field, not a nested old-layout
change. Known older saves default it absent. Current version53 truncation or
malformed trailing personal state refuses without resetting it to an absent
field. Transfer neutralisation clears the field and captures identity-selected
seeds/progression separately. Explicit save/autosave/discard commits local bag
and progression with the same selected world/chest state; final execution
controls are pending before the checkpoint is accepted.

### Terrain generator in world.dat (terrain T1, 2026-10-23)

WorldSave appends `worldgen_version: Option<u32>` after `quest_world` (field 55;
`WORLD_SAVE_FIELD_COUNT` 54 → 55, so a pre-T1 build refuses a save that carries it).
`None` — every save written before it, which ends before the field — reads as
generator v2. It mirrors `WorldMeta.worldgen_version` (`world_meta.json`, serde default
2) so a torn meta's rebuild (`save::recovered_meta`) keeps the world's generator.
See §5.2 "Per-world generator".
