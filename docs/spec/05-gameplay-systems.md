# 05 — Gameplay Systems

**Status**: Draft
**Last updated**: 2026-03-03
**Addendum**: `_audit-2026-04-18.md` — `PlayerIntent` is analog (`move_forward:
f32`, `move_right: f32`) with split `jump_held`/`jump_pressed` events, not the
all-boolean form §12.1 describes. Mob spawning is a pure free function
(`spawning::tick_mob_spawning`). Server-side remote-player physics path + speed
cap anti-cheat landed in Task 1d. World chat (§4.6) supersedes §10.1's
broadcast-to-all/formatting-codes/3-per-second design for anything native —
see `docs/foundations/2026-09-05-world-chat.md`.
**Depends on**: ADR-001 (Full Custom Engine), ADR-002 (Tech Stack), Platform Overview

---

## 0. Design Philosophy

Every system in this document serves one overriding goal: **a Minecraft veteran must feel at home within 30 seconds of spawning**. The benchmark player is a Minecraft Java Edition veteran with thousands of hours. If that player picks up the controls and something feels wrong — movement is floaty, block placement is laggy, breaking feels unresponsive — we have failed, regardless of how architecturally clean the code is.

Minecraft is the reference point, not the ceiling. Where Minecraft has known pain points (combat timing, redstone inconsistency, inventory management), Axe'n'Stax improves. Where Minecraft nailed it (movement physics, block interaction rhythm, hotbar flow), we match or exceed.

All gameplay systems are **server-authoritative**. The client predicts, the server validates. Cheating must be structurally difficult, not merely discouraged.

All values in this document are **tuneable constants** exposed through the game's configuration system. Plugin authors can override per-server. The values listed here are the defaults — chosen to match Minecraft feel unless explicitly noted as a divergence.

---

## 1. Player Movement

This is the single most important system in the game. Movement feel determines whether a player stays past the first minute.

### 1.1 Movement Speeds

All speeds measured in blocks per second (b/s). One block = 1 metre.

| Mode | Speed (b/s) | Minecraft Reference | Notes |
|---|---:|---:|---|
| Walking | 4.317 | 4.317 | Exact match. This is muscle memory. |
| Sprinting | 5.612 | 5.612 | 30% faster than walking. |
| Sneaking / Crouching | 1.295 | 1.295 | 30% of walking speed. |
| Flying (Creative) | 10.89 | 10.89 | Same as Minecraft creative flight. |
| Flying + Sprint | 21.78 | 21.78 | Double creative flight speed. |
| Swimming (surface) | 2.20 | 2.20 | Reduced from walking. |
| Swimming (underwater) | 1.97 | 1.97 | Slightly slower than surface. |
| Sprint-swimming | 5.612 | 5.612 | Matches sprint speed on land. |
| Climbing (ladder/vine) | 2.35 | ~2.35 | Vertical movement on climbable blocks. |
| Falling (terminal velocity) | 78.4 | 78.4 | 3.92 b/s/s acceleration (= 0.08 b/tick at 20 TPS). |

### 1.1.1 Camera / Mouse Look

Mouse input controls yaw (horizontal) and pitch (vertical) rotation.

```
yaw   -= mouse_dx * sensitivity    // Negative: mouse-right turns view right
pitch -= mouse_dy * sensitivity    // Negative: mouse-down looks down (standard, non-inverted)
```

- **Pitch clamped** to [-89°, +89°] to prevent camera flipping
- **Sensitivity**: default 0.003 (tuneable)
- **Mouse look runs per-frame** (not per-tick) for smoothness — only the position/velocity update at 20 TPS
- **Right-stick look** applies the dead zone before scaling by elapsed play time
  for each seat. Full deflection turns 2.5 radians per second. Mouse and touch
  displacement keep their own sensitivity. A hitch advances continuous controls
  by at most 100 ms and the first frame on resume adds no turn. The Workshop
  mannequin uses that same interval once per frame for its 0.2 s limb easing.
- **Forward direction**: `(-sin(yaw) * cos(pitch), sin(pitch), -cos(yaw) * cos(pitch))` — yaw=0 looks along -Z (Minecraft convention)

**Bug history**: The original prototype had `yaw += dx` (positive), which inverted horizontal look. Must be `yaw -= dx`.

**Hold-to-zoom (#44)**: holding **C** (keyboard, player 0) or the touch **Z** button sets
`Camera.zooming`, which transiently swaps the render FOV to `Camera.zoom_fov` (default 20°,
`ZOOM_FOV_MIN..=ZOOM_FOV_MAX` = 15–45°) in `effective_fov_y()`. It is render-only: it bypasses
the 60–100° personal-FOV clamp and never mutates the stored `fov_y`, so releasing restores the
configured FOV exactly. Gated on cursor capture, so an open menu/chat/inventory releases the zoom.
**Since pt1124 (0.3.1) the Zoom key needs a spyglass (§3.4b).** C (`Action::Zoom`, id `"zoom"`, still remappable, so saved bindings load) zooms only while a spyglass is in either hand, with the spyglass's look (the lens, the slow walk, no mining or placing); with none it does nothing. The touch Zoom button follows the same rule. The one exception is the avatar skin painter: in a paint session C keeps its plain zoom (a painting aid, no lens, no spyglass needed). The zoom applies in first person only; in third person the look is the avatar raising the spyglass.
The 8-point facing compass shown in the F3 debug overlay derives from this same yaw convention
(`hud_ui::yaw_to_compass`: -Z=N, -X=W, +Z=S, +X=E).

**Window focus loss (alt-tab / tab switch)**: on `WindowEvent::Focused(false)` the client drops
**all held and continuous input** — every key in `keys_held`, both mouse-button held flags, the
sprint latch, and the accumulated look-delta — via `InputState::release_all_inputs()`, and releases
cursor capture (`release_cursor()`). This is mandatory because focus loss suppresses OS/browser
key-up and pointer events: without it a movement key held at tab-out stays latched (the avatar keeps
walking on return), and `cursor_captured` stays stale-true so the next click hits the break/place
path instead of re-grabbing — and on web no `MouseMotion` deltas arrive without pointer lock, so the
view won't turn ("trackpad is off"). Re-capture is **click-driven** on focus regain (a user gesture
is the only way to re-acquire pointer lock on web anyway); on regain the client also zeroes any
stray accumulated look-delta so the camera doesn't snap. Wired in the `window_event` match
(`main.rs`); covered by `input::tests::release_all_inputs_drops_held_and_continuous_state`.

**Text-field focus suppresses gameplay input (hardened 2026-07-07).** Per-tick gameplay
input (movement/look/break/place/etc., player 0) is zeroed whenever an egui text field
holds keyboard or pointer focus (`egui_integration::{wants_keyboard_input,
wants_pointer_input}`, folded into the existing modal-open gate via
`gameplay_input_suppressed`), in addition to the existing per-panel modal flags. This
closes a held-key gap: pressing and holding a movement key, then clicking into a text
field (world-name/sign/search/rename box) without releasing it, used to keep the
character walking because only *new* keypresses were blocked by the window-event-level
egui filter — the already-held key was never cleared. The egui-focus check is a
blanket safety net so a future text field can't reopen the same gap by forgetting to
add its own flag to the modal enumeration.

#### 1.1.2 Camera perspective (first / third person)

The camera carries a `CameraMode` (`camera.rs`): `FirstPerson` (default) `|` `OverShoulder` `|`
`OrbitBehind`. A perspective toggle (keyboard F5-style cycle, a gamepad button, a touch HUD
button) advances it per-player, so split-screen Just Works (each `PlayerSlot` owns its
`Camera`). Third-person draws the player's own avatar (`entity_model::build_player_avatar_vertices`)
and hides the first-person viewmodel.

**The render camera moves; aim does not.** Only the *render-view origin* is pulled back in
third-person (a pure `render_eye(eye, forward, right, mode)` plus a per-profile distance
scale and a free-look orbit offset); `camera.position`/`forward()` keep their first-person
meaning as the **eye + look direction that every gameplay ray reads** (see §2.5). This split
is the single invariant a future rebuild must preserve — it is the difference between
third-person that feels right and third-person that feels broken. Render refinements layered
on top (all render-only): no-snap collision pull-in with slow ease-out, per-block
`camera_occlusion` (`Squeeze`/`PassThrough` derived from `solid`+`transparent`, so glass/leaves
behave by registry intent not visual box), avatar fade-on-occlusion (screen-door dither), and
per-context feel profiles (Build/Combat) + velocity-gated auto-recenter. Full design + the
phase ladder: `docs/foundations/2026-06-09-third-person-camera.md`.

### 1.2 Jumping

| Parameter | Value | Notes |
|---|---:|---|
| Jump height | 1.2522 blocks | Clears 1 block + margin. Matches MC exactly. |
| Jump initial velocity | 0.42 b/tick (at 20 TPS) | Applied as instantaneous upward impulse. |
| Jump cooldown | 0 ticks (immediate re-jump on landing) | Bunny-hopping must feel natural. |
| Sprint-jump distance | ~4.0 blocks horizontal | Critical for parkour. Must match MC. |
| Sprint-jump + momentum | Preserves horizontal velocity through arc | No air-speed capping during sprint-jump. |

**Sprint-jumping is a litmus test.** If a Minecraft player cannot sprint-jump across a 4-block gap on the first try, movement is broken.

### 1.3 Acceleration and Deceleration

Movement uses a **momentum-based model** with per-tick drag, matching Minecraft's internal physics:

```
velocity_next = (velocity_current + acceleration) * drag_factor
```

| Surface | Drag Factor | Acceleration Factor | Feel |
|---|---:|---:|---|
| Ground (normal) | 0.91 | 0.1 | Snappy start, quick stop. ~2-3 ticks to full speed. |
| Ground (ice) | 0.98 | 0.02 | Sliding. Low friction. |
| Ground (soul sand) | 0.91 | 0.1 | Same drag, but speed cap reduced to 2.508 b/s. |
| Air | 0.91 (horizontal) | 0.02 | Limited air control — committed to trajectory. |
| Water | 0.80 | 0.04 | Heavy drag. Swimming feels effortful. |

**Air control**: Players can influence horizontal direction mid-air but cannot reverse momentum. The 0.02 air acceleration means a sprint-jump commits your trajectory. This is intentional — it rewards planning and creates the "Minecraft parkour feel" where you aim before jumping.

**Deceleration**: When no movement input is held, only the drag factor applies. On normal ground (0.91 drag), the player stops within 2-3 ticks. There is no "skating" unless on ice.

### 1.4 Collision Detection

Collision uses **AABB (Axis-Aligned Bounding Box) vs voxel grid** intersection.

**Player hitbox**:
- Standing: 0.6 blocks wide, 1.8 blocks tall (centred on feet position).
- Sneaking: 0.6 blocks wide, 1.5 blocks tall.
- Swimming / elytra: 0.6 blocks wide, 0.6 blocks tall (prone).

**Collision resolution order**: Y-axis first (gravity/jumping), then X, then Z. This prevents corner-catching artifacts that feel "sticky."

**One axis at a time (playtest 2026-12-01 — "walking against walls in a one-block-wide shaft put the player inside solid blocks").** A sub-move adds all three axes to the position at once, but each pass must resolve as if its axis alone had moved after the axes before it: the Y pass takes its horizontal footprint from the pre-move position (below), the **X pass takes its z extent from the pre-move z**, and the Z pass takes its x extent from the resolved x. Both horizontal passes inset that cross extent by `FOOT_INSET` (1e-3), so a body flush on a face (where `face + 0.3 - 0.3` can land a float ulp inside it) never overlaps it. **What was wrong:** the X pass read the post-move z. A body leaning on a side wall of a shaft running along X (a walk a degree or more off the shaft's axis) is a few millimetres inside that wall after the move, until the Z pass takes it back out; the X pass saw the side wall's next block as a wall ahead and snapped the body back to the start of that cell, up to 0.9 of a block. It pinned the player in a 1-wide shaft, and on a 1-wide staircase it put the body's back half inside the step or ceiling behind, where nothing pushed it out. Shafts along Z were not affected (X is resolved first there). **And a horizontal pass never resolves behind where the sub-move started** (`pos.x = max(box_face - 0.3, prev.x)` going +x, and so on): a box the body already overlaps holds it, it does not throw it backwards into whatever is behind. Test-pinned, both shaft directions, both ways, leaning on either wall: `walking_along_a_shaft_wall_while_leaning_on_it_slides_and_never_snaps_back`, `a_one_wide_staircase_never_puts_the_body_inside_a_step`, `a_diagonal_knockback_into_a_shaft_wall_never_snaps_the_body_back`. The server runs the same `Player::tick` for every joiner, so local and server-simulated bodies keep one rule.

**Sub-stepped collision (2026-09-06 — fixes "you still go through blocks").** Each axis pass inspects only the single cell column the leading edge lands in *after* the move, so applying a whole tick's displacement in one shot let a fast mover land past a 1-block wall/floor, which was then never examined. Creative sprint flight (21.78 b/s = **1.089 blocks/tick**) tunnelled reliably. **Rule:** movement code computes velocity only; `Player::tick` then integrates in `n = ceil(|v| / MAX_STEP)` equal sub-moves with **`MAX_STEP = 0.4`** blocks (well under `min(PLAYER_WIDTH, 1.0)`), resolving collisions after each. An axis stopped by a sub-step is dropped from the remaining delta; `on_ground` is OR-ed across sub-steps. `n == 1` at walking/sprinting speed, so normal movement is unchanged. `MAX_FALL_SPEED` (0.78 b/tick) is consequently **no longer a tunnelling guard** — it is now purely a feel constant (terminal velocity + fall-damage tuning) and may be re-tuned freely. **Swept crossing (S8g-1 diff review, blocker 2, 2026-12-03).** A sub-move of up to 0.4 still crossed a thin box at the FAR side of a cell unseen: an east-facing door's panel (x 0.8125..1.0) was skipped by a leading face moving 0.81 → 1.083, because only the cell it ended in (x 1) was read. Each pass now also reads the cells the leading face (or the foot, or the head) crossed during the sub-move, with only the swept rule there: a box counts if the face started short of it (within `LAND_EPS`) and ends past it. Where no such box exists the result is bit-identical to before. This fixes the class for every speed (rope, sprint, creative flight, a fall onto a closed trapdoor or a snow layer), not only the rope's.

**Swept landing (2026-09-06 — fixes the sprint-jump wall vault).** The Y pass runs first, so with a sub-move that applies all three axes at once it could see a horizontal penetration of a few millimetres that the X/Z passes were about to undo — and it accepted *any* box in the foot's cell with `pos.y < box.top` as ground, however far above the foot that top was. Sprint-jumping into a wall ≥2 blocks tall therefore snapped the player onto the wall top and walked them over it. **Two rules now gate the Y pass, both keyed on the pre-sub-move position `prev_pos` that `integrate_substepped` hands to `resolve_collisions`:** (1) *swept* — a falling player lands on a box only if the foot was at or above its top before the sub-move (`prev_foot_y >= box.top - LAND_EPS`, `LAND_EPS = 1e-3`), and symmetrically a rising player bonks a ceiling only if the head was at or below its underside; (2) *pre-move footprint* — the Y pass takes its horizontal extent from `prev_pos.x/z` (inset by `FOOT_INSET = 1e-3` so contact needs real overlap, not a float tie on a block face), i.e. it behaves as if Y were integrated before X/Z, which is what "resolve Y first" means. Only the foot HEIGHT comes from the post-move position. **Stuck-case exception:** if the hitbox was *already* intersecting that box at the start of the sub-move (spawned inside terrain, a block placed on the player, a teleport), the old unconditional push-out to the box top is kept, so "get out of a block you are inside" still works. **Only a buried body is lifted (playtest 2026-12-01 — "holding Space climbed up through the wall"):** the push-out to the top (and the stuck ceiling bonk) applies only when the body is buried: when no shallow sideways way out exists (`physics::wall_exit`: per overlapped box the shortest x or z step that clears it, each under half the body's width, 0.3, and under the lift onto that box's top, combined per axis so a corner takes both, into free space; a box the foot stands on within `LAND_EPS` does not count, and two boxes pushing opposite ways is squeezed, so buried). A body that leans into a wall instead takes that step out once per tick, before the sub-moves (`integrate_substepped`), so the passes never start inside a wall (they would hold it there, never resolving behind the sub-move's start). Before, any penetration of a wall column read as "stuck", so the body was put on top of the wall block at its foot, grounded, and each jump lifted it one more block: it climbed the wall. Test-pinned: `holding_jump_against_a_shaft_wall_never_climbs_it`, `a_body_standing_a_little_inside_a_shaft_wall_steps_out_and_walks_on`; `a_player_already_inside_a_block_is_still_pushed_out` is unchanged. Consequence, and the intended behaviour: arriving at a block's side with your feet below its top is a wall bump, not a free step up — a 1-block obstacle must be jumped (rail ramps excepted).

**Step-up**: *(As built: there is none. `physics::STEP_HEIGHT` is unused, and a slab or any block edge above the foot is a wall bump; a half-block must be jumped. Rail ramps are the one walkable slope, `apply_ramp_ride`. The design below is not built.)* The player automatically steps up onto solid blocks that are at most **0.5 blocks tall** (half-slabs, carpet, etc.) without jumping. This is resolved during horizontal collision — if the player would collide with a block edge that is <= 0.5 blocks above their foot position, translate them up instead of stopping them. Step-up must feel instantaneous (single-tick).

**Per-block collision shapes (F1 — block-shape foundation, 2026-06-19).** Collision no longer treats every solid as a unit cube. `World::collision_boxes_at(x,y,z,registry)` returns the world-space solid boxes at a cell — one unit cube for ordinary solids (byte-identical to the old `is_solid` box), or the meta-derived sub-boxes for **shaped** blocks (`block_shape::{shape_of, collision_aabbs}`). `Player::resolve_collisions` iterates those boxes per axis with a perpendicular-axis overlap test. Full-cube behaviour is unchanged — scanning `floor(pos.y)` for the foot still works because gravity nudges the foot into the supporting box's cell each tick. First shaped blocks: `STONE_SLAB` (half-height; the occupied half — incl. the four #27 **vertical** slabs — chosen by `meta.facing`) and `STONE_STAIRS` (a half-slab + a quarter step, two boxes; `meta.facing` = ascent direction, `meta.state` = upside-down). Orientation is stamped at place-time from the clicked face + camera; render geometry shares the same `block_shape::render_cuboids` source (Spec 03 §rendering). The building-detail family (doors, trapdoors, fence gates, walls, glass panes, signs, frames + #29 double doors) builds on this foundation. Spec: `docs/foundations/2026-06-19-block-shape-foundation.md` (finding: `docs/foundations/2026-06-16-building-detail-blocks.md`).

**Building variants — shapes per material (2026-10-24).** The shapes are no longer one-material each: every wood and stone the game has a texture for has them, from one table (`game/engine/src/building_variants.rs`; ids 320..=372 plus the six original ids, which are unchanged). The state is the original's: a slab is one id with its half or vertical side in `meta.facing`; stairs keep facing + upside-down; doors, trapdoors and gates keep open/top/hinge bits; walls derive their arms from live neighbours. So **a vertical slab is just a slab placed on a side face**, in every material, and there is no separate id or recipe for it.

| Family | Materials | Shapes |
|---|---|---|
| Wood | oak, birch, spruce, jungle, acacia, dark oak, rubber (the seven `WoodSpecies`; made from that species' planks) | slab, stairs, door, trapdoor, fence gate |
| Stone | stone, cobblestone, sandstone, granite, marble, limestone, slate, deepslate | slab, stairs, wall |

- **Recipes** (Minecraft patterns, one material per craft, mixed materials craft nothing): 3 in a row → 6 slabs; 6 in a staircase (either hand) → 4 stairs; a 2-wide × 3-tall column of planks → 3 doors; 6 planks (2×3) → 2 trapdoors; sticks and a plank rail (SPS over SPS) → 1 fence gate; 6 stone (3×2) → 6 walls. The recipe book lists them all (generated from the table).
- **Textures, colour and sound** are the base block's (planks or the stone): no new texture layer.
- **Mining**: wood variants break in 2 s and want an axe (any tool still drops them); stone variants want a pickaxe of the material's tier to drop (wood for most, stone for deepslate), 2 s (sandstone 0.8 s, deepslate 4.5 s). This also applies to the original stone slab, stairs and cobblestone wall, which used the default 1 s / any tool before. Every variant drops itself; there is no double-drop for slabs.
- **Fire and fuel**: wood slabs, stairs and fence gates are flammable like planks; doors and trapdoors are NOT (Minecraft Java: a door is two blocks and fire burning one half would orphan the other, so fire never removes a door half). Every wood variant, doors and trapdoors included, burns as furnace or campfire fuel (slab 6 s, others 12 s). Stone does not. (Planks and leaves of every species are fuel, since 2026-11-15: see the fuel table.)
- **Doors**: any wood's door pairs with a neighbouring door of ANY wood as a double door; a door breaks, places and toggles as the oak door does on every seat (single-player, host, Mirror and Strict joiners).
- **Creative / `/give`**: variants sit in the Blocks tab right after the original of their shape; `/give spruce_stairs`, `sandstone_slab`, `dark_oak_door`, `granite_wall`, `birch_fence_gate` (also `birch_gate`). The short `slab`, `stairs`, `door`, `trapdoor`, `wall` keep meaning the stone, oak and cobblestone originals.
- **World generation** places none of them; villages keep their current blocks. Schematic import still maps Minecraft stairs, slabs and doors to full blocks (it keeps no orientation).
- **Save compatibility**: the save footer format version moved to 58 with these ids (59 combined with terrain T1's field), so older builds refuse such worlds (Spec 02 §8.4).


**Wave 2c interactions (2026-06-19).** The building-detail family completed:
- **Walls + connecting panes** collide against their neighbour-derived boxes (`World::connection_mask`); a wall/pane between two blocks fills the gap so you can't pass, while a lone one is just a thin post. Recipe: `COBBLESTONE_WALL` = 6 cobble (3×2 → 6).
- **Signal inputs (button/lever/pressure-plate)** are **pass-through** (no collision) and sit flush — you walk onto a plate / past a button. The Electricity power behaviour is unchanged; the F1 work is purely the flush shape. Right-clicking a lever still drives the power handler (it is deliberately NOT in `is_toggleable`, which would hijack it).
- **Signs** are pass-through. Right-click (or placement) opens a text editor (`sign_ui`, gated like the chest UI); looking at a placed sign surfaces its text in the HUD (`hud_ui::draw_sign_text`). Text persists in `BlockEntityData::Sign`. Recipe: `OAK_SIGN` = 6 planks + 1 stick (→ 3). **Tier 3 books (2026-12-11): a sign is chat.** The editor opens only for a seat that may write (`writing::write_refusal`, the typed-chat gate; never a joined seat, whose edits before this changed only its own copy and were overwritten at the next push); refused, a placed sign stays blank and the seat sees one line. The HUD readout follows the reading rule (a screen at `Blocked` sees "Writing from other players is hidden." for words another player wrote). The writer is kept as `SignData.writer` (`writing::Writer`: a persona, or `Game` for a trial's signs), saved in `WorldSave` field 70, never sent (a joiner learns player-or-game only). See "Books" below.

**Books (Tier 3 books, 2026-12-11).** `book.rs`, `book_ui.rs`, `book_game.rs`, `writing.rs`.
- **Items.** A plain **Book** (`MaterialId::Book`, wire 170): `BOOK_PATTERN`, 3 Papyrus Sheets over 1 Leather → 1. A **Book and Quill** (`Item::Book(BookData)`, unsigned): a Book, a Feather (or a Nostrich Feather) and an Ink Sac (or Black Dye) in one row, any order (`makes_book_and_quill`) → 1. Signed, the same item is a **Written Book**. A book never stacks, is never an ingredient, is never placed, and its name is "Book and Quill" or "Written Book" (the title is another player's words, so it is shown only inside the book, behind the reading rule).
- **Writing.** Use with a book in either hand opens the book window. `BOOK_MAX_PAGES` 20 pages of `PAGE_MAX_CHARS` 256 characters (counted in characters, a glyph never split). The first persona to write is the book's writer (`BookData.writer`); nobody else may write in it or sign it ("Only the person who started this book can write in it."), and words with no writer on record are nobody's. The window writes only past the writing gate, and only into a **draft** (a copy of the book the window holds): nothing reaches the book until Done or Sign publishes it (`book_ui::publish`, which rechecks the gate and the writer at that moment). A window that closes any other way (the book left the hand, the gate closed, the seats on the screen or the signed-in persona changed: `writing::WriteSession`) drops the draft. A window never writes into a book its reader may not read (review finding 1, 2026-12-11).
- **Signing.** A title (trimmed, at most `TITLE_MAX_CHARS` 32, at least one letter) and at least one written page; empty trailing pages are dropped. A signed book is read-only for good (no write path). It shows its title and "Written by <name>.", the name from the reader's own contacts book, else a short npub, "you" for one's own (never hex).
- **The gate (signs and books alike).** `writing::write_refusal(chat_says_now(seats), joined)`: `chat_rules::send_refusal_now` decides ("Writing is off on this computer." for the household's typed-chat limit or the policy file; "Writing is off while someone who isn't signed in is playing on this screen." for a shared screen); a joined seat: "Signs and books are written on the host's own screen.". The gate and the reader are asked again every 20 ticks while an editor or window is open (`writing::refusal_cached`, `reader_cached`), not only when it opens. **Reading:** `writing::Reader`, from the screen's typed-chat hearing (`chat_rules::Hearing::now`): at `Blocked` a screen sees only its own words and the game's; at `Approved` it also sees the words of a writer its typed chat would hear (a contact above stranger with the household's approval, `Hearing::heard_keys`), and nothing from anyone else; a writer not on record (an old sign, a washed book, a joiner's copy of a player's sign) cannot be judged and is hidden at both. Only `Anyone` shows every player's words. The web build (no persona, no chat) writes locally with no writer recorded and hides nothing. **Plan names** are player-typed words too: while the screen is `Blocked`, every Plan shows as "Plan" (`display_text::plan_name`, `writing::PLAN_LABEL`, on the item name, the plaque, the vendor, the bell, the build panel and the HUD), and naming a held copy or a capture is refused or reset to its default name (`writing::typed_name`). The capture dialog says so before Confirm: while the gate is closed it shows the reason in place of the name field ("You can't name a Plan in someone else's world." on a joined seat; `GameState::plan_name_refusal`), and Confirm still keeps the capture.
- **Sign readout.** Looking at a readable sign paints its text inside the viewing seat's safe area. Large guide text also enlarges the readout. It cannot capture the pointer. Each split seat keeps its own readout and the writing gate still applies.
- **Guardian copy** (GC-1): words are copied when another player can first read them, that is when they are published: a sign when its editor closes with changed, non-blank words ("wrote a sign"); a book at Done ("wrote in a book", every page) and at Sign ("signed a book", the title and every page). Each is a said line to "anyone who reads it" (`guardian_copy::written_line`). A batch is sent as as many bodies as fit the encryption limit (`guardian_copy::copy_bodies`, at most `MAX_BODY_JSON_BYTES` 32 KiB of escaped body each, a row too long for one body cut into ordered pieces), so no batch is lost to its size.
- **`/give` (device check 2026-12-11).** `/give book_and_quill` (aliases `book_quill`, `writable_book`) gives one blank Book and Quill (it never stacks, so a count is ignored); `/give book` stays the plain Book, the material. Both are offered by Tab. A Written Book is not given: it is a book someone signed, and it names its writer. Test: `give_golden_tests`.
- **The chat keys over a window (device check 2026-12-11).** With the book window open and no page focused, T opened chat over it. The chat and command keys now open chat only in play with no window of player 0's open (`keybindings::chat_opens`, fed `GameState::p0_ui_modal_open`: the book and sign windows, the inventory, a chest, the Plan window and every other), where before only the inventory held them. A focused text field already kept them (`key_route`). Test: `the_chat_keys_open_nothing_while_a_window_is_open`.
- **Multiplayer.** A book's pages never cross the wire. On the wire a book is `item_kind::BOOK` (6), id 0 unsigned or 1 signed, decoding to a body-less stand-in (`BookData::stand_in`) that digests content-free (the Plan's pattern): in a shared container a book neither goes in nor comes out for a joiner (`ClickResult::PlanStays`), a book on the ground is never picked up by a joiner (it stays on the floor), and a correction or grant never carries one. A joiner may craft a Book and Quill but never writes in it. In a steed's pack a book is projected as its stand-in (`pack_state::project`), so one book never makes the pack unavailable: the joiner moves the rest of the cargo, and a book moved inside the pack keeps its body in its live slot (`CargoCommit`, as a Plan); it never leaves the pack by a cargo transition.
- **Save.** `SavedSlot::Book { data }` (appended, layout revision 19); a loaded body is clamped to the caps. An export and an import name no writer (`world_export::book_writers::wash_writers`: every book's writer and every sign's but the game's are taken out), so a washed book or sign reads as another player's words and nobody writes on in a washed book. A live handover's copy is washed the same way (`handover::live::eligibility::neutralise`) and the checkpoint's neutral check refuses a `world.dat` that still names a writer (`book_writers::names_a_writer`). The web build's share (a backup download, a profile bundle: `world_archive::strip_for_web_share`) also carries none of the browser's writing, since no writer is on record there: every sign but the game's is emptied and every book with words and no writer becomes a blank Book and Quill (`book_writers::strip_unrecorded_writing`).
- **Item frames** are pass-through. Right-click an empty frame to mount the held hotbar item (one unit), right-click a filled frame to rotate it (8 steps), break to drop the framed item. Block items render on the frame; any item's name shows on look. Recipe: `ITEM_FRAME` = 8 sticks + 1 leather (→ 1).

**Edge sneaking**: When sneaking, the player's bounding box is tested against the block grid at the next movement position. If the next position would place the player's centre beyond the edge of a solid block (i.e., they would walk off a ledge), horizontal movement is clamped. The player can peer over edges without falling. This is essential — experienced Minecraft players rely on sneak-edge mechanics for bridging (placing blocks while walking backward off an edge). **Bug fix (Tier 3 S8g-1, 2026-12-03):** the guard (`Player::ledge_guard`) tested support with the full half-width (0.3), but a landing needs `FOOT_INSET` (1 mm) of overlap, so a player sneaking into an edge crept until 0.0005 of the box was over the block and then dropped off (from x 56.65 toward an edge at 57.0, at step 23). The guard now uses the ground test's footprint (`PLAYER_WIDTH / 2 - FOOT_INSET`); pinned by `physics::tests::sneaking_into_an_edge_never_creeps_off_it`. **Support is a box, and the corner counts (S8g-1 diff review, 2026-12-03).** Support is a collision box under the footprint whose top lies within `SNEAK_STEP_DOWN` (0.6) below the feet, so the box the feet actually stand on counts: a bottom slab or a stair's lower tread (the old `floor(y) - 1` cell lookup read the cell under the slab, found air on a slab bridge and froze a sneaking body), a half-block step down is allowed and a whole block is not, as before. After the two per-axis checks the combined endpoint is checked too (an inner corner, supports at (x, z) = (0, 1) and (1, 0), keeps a support under each axis alone and none under both; the smaller part goes). Pinned by `sneaking_on_slabs_and_stair_treads_walks_them_and_stops_at_their_edge`, `sneaking_diagonally_into_an_inner_corner_never_drops_off` and, with a rope steering the body, `grapple_tests::the_rope_never_steers_a_sneaking_player_off_a_corner`. **Ramps and the short descent (S8g-1 recheck N2, 2026-12-03).** A rail ramp's track has no collision box and the ramp ride holds the feet up to a block above the step, so support from boxes alone found none on a ramp and the guard zeroed the walk: a sneaking player could not go up or down a rail ramp. Support now also counts a rail ramp (a track with an ascend direction) under the footprint whose tilted surface over it comes within the ride's reach (`RAMP_REACH`, 1.1) of the feet (`physics::ramp_under`). And the guard keeps checking through the short descent of an allowed step down (`Player::in_sneak_descent`: sneaking, airborne, not rising, no rope, not in water, fallen no more than `SNEAK_STEP_DOWN` and support already under the feet within it); before, it ran only on the ground, so sneaking diagonally off a slab onto the corner of a lower trapdoor passed the leaving step and the walk carried the feet past the trapdoor before they landed (from (1.1, 64.5, 0.024) off a slab at (0, 64, 0) toward a trapdoor at (1, 64, -1), the body fell to the floor 9 below). A jump never qualifies: its descent is more than a step above support until it has fallen more than a step. Pinned by `sneaking_up_and_down_a_rail_ramp_travels` and `sneaking_off_a_slab_onto_a_narrow_lower_foothold_never_misses_it` (144 starts). **Recheck 2 (2026-12-03):** ramp support uses the ride's own direction test (`physics::ramp_heading_ok`, one function for both): a ramp approached side-on (off-axis beyond `RAMP_SIDE_TOLERANCE`) is a wall to the ride, so it is no support either (before, sneaking +Z off stone at (0, 65, 0) beside a ramp ascending +X at (0, 64, 1) counted its surface at about Y 64.95, and the body walked off and dropped to the rail bed). The ride's gate lets a body with no heading (standing still) take a ramp, so the ride also never pulls a still body DOWN onto one (`surface < pos.y - LAND_EPS` is skipped): it only holds a body gravity has dipped under the surface it is already on. Without that, the sneaker the guard stopped at the stone's edge was dropped the 1.05 blocks onto the side-on ramp on the next step, standing still. And a slack rope attached is like no rope for the short descent (only a taut one, whose air physics owns the step, turns it off), so a slack hook never lets a sneak miss a lower foothold. Pinned by `a_side_on_rail_ramp_is_no_sneak_support` and `a_slack_rope_never_lets_a_sneak_miss_a_lower_foothold`.

**Head bonking**: When jumping and hitting a solid block above, vertical velocity is immediately zeroed. No bounce, no upward carry. This matches Minecraft.

### 1.5 Fall Damage

**Built 2026-10-05 (audit wave W2).** Rules: `survival::fall_damage` (pure, unit-tested); tracking: `physics::Player::track_fall`.

| Parameter | Value |
|---|---:|
| Safe fall distance | 3 blocks |
| Damage | `ceil(d − 3)` HP — 1 HP (half a heart) per block beyond 3, rounded up |
| Boundaries | 3.0 → 0 HP · 3.1 → 1 · 4.0 → 1 · 4.1 → 2 · 10 → 7 |
| Lethal fall height | > 22 blocks (at 20 HP): 22 → 19 HP, 23 → 20 HP |
| Water negation | Landing in (or splashing into) water negates all fall damage, any depth |
| Hay bale | −80%: `ceil((d − 3) · 0.2)` (Minecraft's formula) |
| Slime block | −100% — **not built: no slime block exists in the registry yet**; add it to `survival::landing_multiplier` when it ships |
| Creative / Spectator | Immune |
| Difficulty | Applies on every difficulty, **Peaceful included** (Minecraft parity); never scaled by difficulty |
| Armour | **Bypassed** — applied straight to `PlayerCombat` (§6.3) |

**Tracking.** `Player::tick` records the foot height before its move and, after integration, accumulates any *downward* motion into `Player.fall_distance` while airborne. Flight, noclip, swimming (`in_water`) and ladders (`World::is_climbable`, so vines too when they ship) reset it. On the tick the body touches ground — or its foot cell becomes water — it emits a `physics::Landing { fall_distance, landing_block }` (`landing_block` is the cell a hair below the foot, or `WATER` for a splash-down) and resets. Only motion *inside* `tick` counts, so a teleport (`/tp`, respawn) is never a fall; respawn and mounting a cart call `Player::reset_fall` explicitly. Upward motion (a jump, knockback) never adds. A small epsilon (1e-3) is subtracted before `ceil` so the accumulated float sum of an exact 3-block drop stays free.

**Who applies it (dual-sim, as built).** One shared driver, `survival::tick_player_survival(player, combat, world, mode)`, consumes the landing and applies the damage. **Local players** (single-player, split-screen, the host's own seat, and a joined client's own body): `game_loop.rs` per-player combat pass. **Server-simulated remote players**: `GameServer::tick_player_physics` → `tick_player_survival`. A remote player's own client and the host each compute it from their own copy of the physics — the client's copy drives that player's HUD and death, the host's copy is what other players see in `PlayerState.health`. **Since MP-D2a (protocol v68) the server's copy is the joiner's health:** the joined client runs `survival::survival_hits` on its own body for breath only and drops the hits; the server's fall / drowning damage arrives in the joiner's own `PlayerState.health` (Spec 04 §5.3.2). (Single-player still bypasses `GameServer` — CLAUDE.md known debt.)

**I-frames.** Fall damage goes through `PlayerCombat::take_damage_from`, so it respects the 10-tick invulnerability window after another hit: a landing within 0.5 s of a mob hit does no fall damage. Deliberate simplification (Minecraft lets the larger hit through); not a bug.

### 1.5.1 Drowning

**Built 2026-10-05 (W2).** Rules: `survival::tick_breath` (pure, unit-tested); state: `PlayerCombat.breath` (transient — never saved, full on respawn).

| Parameter | Value |
|---|---:|
| Trigger | Head (eye cell) in water — `survival::head_in_water` |
| Air supply | 300 ticks (15 s) |
| Out of air | 2 HP every 20 ticks — first hit on tick 320 of a dive from full lungs, then 340, 360… |
| Refill | 8 air per tick with the head out of water → full in 38 ticks (~1.9 s); surfacing clears the drowning counter |
| Armour | Bypassed |
| Creative / Spectator | Immune — lungs stay full |
| HUD | 10 bubbles (`ceil(air · 10 / 300)`), one row above hunger, shown **only** while underwater or refilling (`survival::show_breath_bar`) |

Same two call sites as fall damage (§1.5). Server-side the breath pass runs in its own loop over every connected server-simulated player, so a tick with no queued intent still advances breath.

### 1.6 Ladder and Vine Climbing

- Ladders and vines are climbable blocks. **Implemented 2026-06-16 (#30)**: the `LADDER` block (non-solid, so you stand *inside* it). While the player's feet overlap a climbable block (`World::is_climbable`, mirroring `is_water`), the physics climb branch suppresses gravity and `physics::ladder_climb_vy` drives vertical motion — **jump climbs up, sneak descends, neither clings in place** — at `LADDER_CLIMB_SPEED` 2.5 b/s. Horizontal walking is unchanged so you step off normally; collision still runs after. The climb-velocity rule is a pure, unit-tested function.
- *Alpha simplification*: climb is jump/sneak-driven (not the "hold-forward / slow-descent-on-release" variant originally sketched). Feel = playtest. Vines reuse the same `is_climbable` path when they ship.
- **Crafting and placing (playtest 2026-12-01, owner: "recipe + sticks to the wall").** Seven sticks in an H (stick, gap, stick / three sticks / stick, gap, stick) make **3 ladders** (`crafting::match_recipe`; the "Ladder" card in the recipe book, Building). A ladder goes only on the **side** of a solid block: the clicked face is its wall. A click on a top or bottom face, against air or against a non-solid block (another ladder, a torch; glass is solid and holds one) is refused before the item is taken, with the toast "A ladder goes on the side of a solid block." (`placement_meta::ladder_refusal`, the place arm's refusal match). The placement stamps the wall in the existing meta byte (`support::ladder_meta`: the torch's recorded-face mark, facing = the wall's direction; no new block id, save field or wire change), the panel is drawn against that wall (`mesh::ladder_box`, 0.12 thick, full height), and the ladder **drops as a ladder when its wall goes** (the support pass, Spec 02 §1 "Support"; on a server that pass is also what drops a joiner's ladder whose wall is not solid). A ladder with no recorded wall (world-gen, structures, every ladder placed before this) stands on its own and keeps the old north-side panel. Climbing is by the cell and is unchanged; a ladder on the wall of a 1 x 1 shaft climbs with the body never put in a wall (`physics::mode_tests::a_ladder_on_a_shaft_wall_climbs_with_the_body_never_in_a_wall`, on the P1 collision rules).
- Moving horizontally off a ladder/vine resumes normal gravity.

### 1.7 Creative Flight

- Toggle flight in Creative with two distinct Jump presses less than 450 ms apart, including touch.
- While flying, the player hovers at current Y. Pressing jump ascends; pressing sneak descends.
- Holding sprint doubles flight speed.
- No gravity while in flight mode.
- Collision detection still applies — the player cannot fly through blocks.
- Exiting flight mode resumes normal gravity (and potential fall damage if high up).

### 1.7.1 Swimming

Swimming uses **direct velocity control with drag**, not the acceleration-based model used for ground/air movement. This is a critical design decision discovered through testing: the acceleration model's multiple multiplicative scaling factors (speed_per_tick, accel, drag) made it nearly impossible to produce an upward force that reliably overcame water gravity. The player sank even while holding jump.

**Swimming physics model**:
- **Horizontal movement**: Player intent sets a target horizontal velocity. Water drag (0.80) is applied each tick, creating the heavy/effortful feel.
- **Upward (jump/Space)**: Directly sets upward velocity. The player reliably swims up.
- **Downward (sneak/Shift)**: Directly sets downward velocity.
- **No input**: Water gravity pulls the player down slowly. Drag prevents runaway sinking speed.
- **Sprint-swimming**: Holding sprint while swimming matches sprint speed on land (5.612 b/s).

This is analogous to creative flight but with water drag applied, giving the "heavy" feel of water without the broken arithmetic of acceleration-based swimming.

**Why not acceleration-based**: With the ground movement model (`velocity = (velocity + accel) * drag`), the jump input produced a per-tick upward force of ~0.009 blocks/tick after all scaling factors. Water gravity was 0.02 blocks/tick. Net: sinking. Tuning the constants to fix swimming would have broken ground movement. Direct velocity control sidesteps the problem entirely.

### 1.7.2 Sprint-Jumping

Sprint-jumping requires an explicit **forward velocity boost of 0.2 blocks/tick** applied in the player's facing direction at the moment of jump initiation (when `on_ground && jumping && sprinting`). This boost is in addition to the normal jump vertical impulse.

Without this boost, sprint-jumping covered only ~2 blocks horizontally — far short of Minecraft's ~4 block standard. The sprint speed multiplier alone is insufficient because drag immediately reduces velocity after leaving the ground. The 0.2 boost compensates for the drag-induced speed loss during the airborne arc.

**Sprint-jump is a litmus test** (see section 1.2). If it doesn't cover ~4 blocks, movement is broken.

### 1.8 Client-Side Prediction and Reconciliation

Movement is **predicted on the client and validated on the server**.

1. Client computes next position locally using the same physics simulation.
2. Client sends input state (movement direction, jump, sprint, sneak) each tick.
3. Server runs authoritative physics, produces canonical position.
4. Server sends position corrections to client.
5. If client position diverges from server position by more than **0.1 blocks**, the client snaps to the server position. Divergences under 0.1 blocks are smoothly interpolated over 3-5 ticks to avoid visible rubber-banding.
6. If divergence exceeds **4.0 blocks** (indicative of speed hacking or extreme lag), the server forcibly teleports the player and logs a flag.

**Tick rate**: The server simulation runs at **20 ticks per second (TPS)**, matching Minecraft. The client renders at the display refresh rate and interpolates between ticks for smooth visuals. Client-side physics also step at 20 TPS for prediction consistency, with visual interpolation filling in the gaps.

### 1.9 Controls and key bindings (remapping, 2026-11-15)

**Why.** A tester who plays a lot of Minecraft liked the default controls but wanted to rebind them, the hotbar slot keys first. The owner decided (2026-11-15) to make every keyboard and mouse control rebindable, not just the hotbar. Before this, every key was a hard-coded `KeyCode` match in `input.rs`, `lib.rs` and `game_loop.rs`, and `controls.rs` was a static table.

**One table** (`keybindings.rs`) is the only source of truth for what a key or mouse button does:

- **`Action`**: one per control, 62 in all (51 rebindable; the 62nd, `grapple` on G, Tier 3 S8g). Each has a stable string id (`"drop"`, `"hotbar_1"`), a name for the Settings list, one **context**, a default binding and a fixed flag. Persistence uses the id, never the enum's position.
- **`Binding`**: a **physical** key (`KeyCode`, the key's position: a binding captured on AZERTY is the key the player pressed) or one of five mouse buttons (Left, Right, Middle, Back = "Mouse 4", Forward = "Mouse 5"). A key outside the table's named set (`KEY_TABLE`: letters, digits, punctuation, Space, Tab, Enter, Backspace, Caps Lock, both Shifts, Ctrls and Alts, arrows, the edit block and the numpad) can't be bound. Labels are the US-layout names of the key positions ("Q", "Left Shift", "Mouse 4").
- **`Bindings`**: the defaults with the player's overrides applied, answering `action_for(context, binding)` and `binding_for(action)`.

**Contexts.** Gameplay (movement, jump, sneak, sprint, attack, use, pick block, drop, swap hands, inventory, hotbar 1-9, zoom, free-look, item search, help, map, challenges, Satoshi, chat, command, Rig Studio), Building a plan (turn the ghost clockwise / anticlockwise, E and Q), Workshop painter (pick colour, mirror, pin, wardrobe, mode, undo, redo, colour picker, paint panel, limbs, next brush, fill, grid, straight line) and Director (drop a keyframe, clear the path). **A binding is unique within its context**; the same key may serve two contexts (E opens the inventory and turns a plan ghost). A press sets the flag of every context's action bound to it, and `game_loop` picks by context exactly as before (the ghost takes Q/E, the painter takes B/F/M), so a remap in one context leaves the others alone. The Director flies with the Gameplay movement, jump, sneak and sprint bindings.

**Fixed keys.** Esc (pause / back, and the Android Back key folded onto it) and F1 to F12 (debug F3, replay F4, camera F5, Director F6/F8/F9/F10/F12, spawn overlay F7, fullscreen F11) are listed as fixed and are never offered as a binding, so there is always a way out of every screen. The scroll wheel always cycles the hotbar. Gamepad and touch keep their own input paths and are not remapped.

**Defaults reproduce the old controls exactly** (`keybindings::tests::defaults_reproduce_the_pre_remapping_controls` pins every default against the literal the code used), so a player who never opens the screen plays as before. The skin painter's straight-line modifier keeps one quirk from before: while it is Left Shift, Right Shift works too.

**Readers.** `InputState` owns the live `Bindings`; `key_pressed`, `mouse_button_pressed` and their releases go through one `press(Binding)` / `release(Binding)` path, and the held reads (movement, sneak, sprint, zoom, free-look, the line modifier) ask `action_held(action)`, so any action can be a key or a mouse button (Attack on Mouse 4, Use on a key, a hotbar slot on a mouse button). The double-tap sprint and flight follow Forward's and Jump's binding. The chat keys in `lib.rs` ask `keybindings::chat_prefix`, for keys and mouse buttons alike. While chat is open or an egui text field has the keyboard, no binding fires and only releases go through (`keybindings::route_key`), as before.

**Context ownership (2026-11-15 fix).** The game loop tells `InputState` each frame which non-gameplay contexts are live (`keybindings::ActiveContexts`: a plan ghost is up; the Workshop world or an avatar paint session is open, the painter-only actions needing the session itself; the Director is on). A press that matches a **live** non-gameplay action belongs to that context: the Gameplay action bound to the same key does not also fire (`Bindings::actions_firing`), so the painter's Grid rebound to Q toggles the grid and does not drop the dye. A context that is not live owns nothing, so the same key keeps its Gameplay job there. Ownership covers presses only: a held action (movement, sneak, sprint, zoom, free-look, the painter's line modifier) is still read from its own binding, so a painter action rebound onto W would still walk. The **shipped overlaps** (E, Q, B, F and M, where both actions sit on their default key) keep firing together exactly as before remapping, because `game_loop` already tells those pairs apart (`keybindings::tests::every_default_overlap_keeps_firing_together_with_all_contexts_live`).

**Refused keys.** Esc and F1 to F12 are fixed (above). **Tab** can't be chosen either: egui-winit always consumes Tab to move the menu focus, so a press never reaches the game and a Tab binding could not fire. Controls refuses it with "Tab can't be used: the menus use it." (and refuses a move that would leave another Workshop action holding the Paint panel's shipped Tab), and a Tab override in `settings.json` is ignored with one log line. Paint panel still ships on Tab, unchanged. **Open question (not verified on a real keyboard):** by the same rule that Tab press looks like it never reaches `InputState`, so the panel may only open from its **O** alias (the colour picker); if so the Workshop needs its own way to take Tab from egui. Other keys egui consumes only while a widget holds the keyboard (a text field, or a slot button after Tab or the arrows), not always.

**Mouse toggles.** A mouse button reaches `InputState` only while the cursor is captured, and an open panel frees it, so `lib.rs` also routes a press to the toggle it is bound to while that panel is open (`keybindings::mouse_toggle_closes_panel`: Inventory with the inventory or crafting window or a furnace open, Item search with the explorer, Map, Challenges, Rig Studio, Help). It does not fire when a text field has the keyboard. egui-winit reports a press as consumed whenever the pointer is over any egui window (the freed cursor always is, over the panel it just opened), so egui's "consumed" is not a test for a widget under the pointer: **Mouse 4 and Mouse 5 close the panel wherever the pointer is**, because no widget reads them (egui's `clicked()` is the primary button, and the engine uses no `clicked_by` for them), while **Left, Right and Middle** stay egui's whenever it consumed the press (a widget may take them), so a toggle on one of those closes its panel only from empty space. While a furnace is open the Inventory key closes it even when a slot button holds the keyboard focus (`keybindings::workstation_close_passes`); only a text field keeps the key.

**Settings → Controls** (`keybindings_ui.rs`, a collapsed section of the shared Settings panel, so the lobby and the pause menu both have it, and on a phone it drag-scrolls with the rest of Settings). One row per action, grouped by context: its name, its binding's label and **Change** (fixed rows say "fixed"). Change shows "Press a key or mouse button (Esc to cancel)"; the next key or mouse press is **captured in `lib.rs` before egui or the game sees it** and is swallowed (Enter can't re-press the focused button, Esc cancels the capture instead of closing Settings, key repeats are eaten). A capture only takes presses while the list was drawn in the latest egui pass, and closing Settings or collapsing the section cancels it. A binding already used in the same context **swaps**: the other action takes the old binding and a line says so ("Drop moved to G"). A fixed key, or a key or button the table can't name, is refused with a line. **Reset all to defaults** asks first; its Cancel has the keyboard focus and Reset only takes a pointer click, so Enter never resets. Touch is never captured, and a touch device also gets a Cancel button on the capturing row.

**Persistence.** `GraphicsSettings::key_bindings: BTreeMap<String, String>` (action id → binding name such as `"KeyG"` or `"MouseBack"`), `#[serde(default)]`, in the per-device settings JSON (native `settings.json`, web localStorage `axenstax_gfx`). It is JSON, not the bincode save, so no save or wire format changes. **Only overrides are stored.** On load (`Bindings::from_overrides`) an unknown id or name, a fixed action or a fixed key is ignored, and any actions a bad file leaves sharing a binding inside one context go back to their defaults (repeated until no context has a clash), all logged in one line.

**Shown keys follow the bindings.** The controls card and the H help sheet (`controls.rs`) show each row's static text while its actions have their defaults (the shipped card is unchanged) and build the text from the live labels once one is rebound. Short hints use the plain modifier names ("Shift", "Ctrl", "Alt" for the left-hand keys). The in-game hints that name a rebindable key read it live: the plan ghost line, both Workshop edit hints, the skin paint panel's key labels, the objective panel and Satoshi's intro card ("Press H…"), the Trial-start and Satoshi toasts, the Wardrobe adoption line, the furnace ("Press E or Esc to close"; the inventory key closes the furnace whatever it is bound to), the Rig Studio and Challenges panels, and the Settings zoom and free-look labels. Still static: the desktop trial briefings in `scenario.rs`, the loading-screen tips (`assets/loading_tips.json`, also read by the website's loading screen), the `/scenario` chat reply, and the inventory screen's fixed chords (Shift-click, Alt-click lock, U for uses).


### 1.10 The Grappling Hook (Tier 3 S8g-1, local, 2026-12-03; S8g-2, joined, 2026-12-05)

**Why (owner).** "The creativity and flexibility of flying and building in Creative, while being bound by physics." A
rope, not a rod and not a jetpack: it can only hang you from something solid, and every speed it allows is capped.
Design record: internal `work/tier3/s8b/design-session.md`; plan `s8g-plan-draft2.md`. Owner calls (binding): off-hand
only; never wears; a taut catch saves you from fall damage; G fires and lets go, Space reels in, Shift reels out;
damage keeps you on the rope.

**The item.** `ToolType::GrapplingHook` (appended, variant 14, tool wire byte 14 `GRAPPLING_HOOK_WIRE`), "Grappling
Hook", one tier (`ToolMaterial::Wood` by convention), stack 1, durability 1 that never wears (`Tool::use_tool` returns
early, as for the Spyglass). Workbench column: Iron Ingot / Rope / Copper Ingot. `/give grappling_hook` (alias
`grapple`). In the main hand it is a bare hand (no use, no raise; `hands::non_mob_use` false) and G answers "Hold it in
your off-hand (F)".

**Controls.** `Action::Grapple` (id `grapple`, default G, Gameplay, rebindable). G stays the Workshop's Pick colour:
in the Workshop (and an avatar paint session, the Director, any screen, chat or the pause) a grapple press is dropped.
Touch: a Grapple button above Zoom, shown and hit-tested only while a hook is in the off-hand. Gamepad: D-pad up in
play (menus keep D-pad navigation). Space reels in and Shift reels out while hanging; they keep their own meaning on
the ground, on a ladder, in water and in flight.

**Firing (`grapple::fire`).** From the eye along the look, at most `RANGE` = 24 blocks (exactly 24 holds). The ray
passes every non-solid block (air, water, smoke, torches, flowers, crops, rails, ladders) and stops at the first solid
block id (metadata ignored: doors hook open or shut; glass and leaves hook). Entities are never tested. A cell in an
unloaded column stops it as a miss, and so does a ray that starts inside a solid block (no face). The rope stores the
cell and face; the anchor is derived, the middle of the struck face (`cell + 0.5 + 0.5 * normal`). The length is the
hand-to-anchor distance (`HAND` = 1.2 above the feet), clamped to `MIN_LEN` 1 ..= `MAX_LEN` 26.

**The step (`Player::tick`, in this order).** 1. Edges: a release lets go, then a fire hooks fresh (a fire with a rope
out lets go and refires). Noclip (Spectator) holds no rope. 2. The anchor holds while its column is loaded and its cell
solid (sampled each step: a break and a re-place in one tick keeps the rope). 3. Reel, on the air path only (not on the
ground, not flying, not in water, not on a ladder): Space alone `REEL_IN` 0.15/step (3 b/s), Shift alone `REEL_OUT`
0.2/step, both or neither nothing; clamped 1..=26. The jump step from the ground does not reel. 4. The movement path,
unchanged (its caps for guard, sighting and sprint stand). 5. The constraint (`grapple::constrain_step`). In the air the
step may end the hand no further from the anchor than `max(length, r - PULL_MAX)` (`r` where the hand starts,
`PULL_MAX` 0.25): an endpoint beyond that is moved back onto that sphere along its own radius (nothing sideways). So a
swing never ends a step past its length and never gains energy on a neutral step, a stretched rope pulls the hand in at
most 0.25 a step, and not at all when the body already moves in that fast. On the ground it is a leash across the floor
only, with no pull: the horizontal step is held on the circle the rope allows at the hand's height (never closer to the
anchor than the hand stands, so it never drags a sneaking player over an edge), and gravity's downward step, which the
floor takes away, does not count. An attached airborne body moves at most `ROPE_CAP` 0.9 b/step (18 b/s, scaled
uniformly). The sneak ledge guard runs again after the constraint (a deviation from the plan). **Fix (S8g-1 diff
review, major 1, 2026-12-03):** the first build removed only the outward radial part at the START of the step; a tangent
step then lengthened the radius by its chord, and the next step's stretch pull added inward speed on top of any the body
had, so a neutral swing could gain energy (`½|v|² + g·y` rose 0.017 on step three of the review's case) and end 0.31 past
its length. Pinned by `grapple_tests::a_neutral_swing_never_gains_energy` (49 starts, 300 steps each, no step gains
energy, no step ends past the length) and `taut_holds_the_endpoint_on_the_rope_along_its_radius`; on the ground by
`a_slack_overhead_rope_never_brakes_a_ground_walk` (review major 2: the leash counted gravity's step and braked a slack
walk). 6. Integrate. 7. The rope breaks when the hand ends more than `CUT_SLACK` 2.0 past the length (exactly 2.0
holds). 8. Fall: a step whose rope **held the body up** (the constraint took downward speed away,
`Constrained::held_up`) while hanging steeply above the body (anchor above its centre, within
`ROPE_SUPPORT_MAX_ANGLE` 60 degrees of the vertical), with its anchor outside the hitbox by 0.1 and a clear line from
the hand to the anchor (`physics::rope_supports`, recheck 5 below), SUPPORTS it that step, like a
ladder: `fall_distance` resets to 0 (recheck 4 below), so a taut catch saves you (owner call 3); a slack
rope saves nothing, a taut rope pulling the body DOWN saves nothing, and a fall after a release counts from the release.
**Fix (S8g-1 diff review, blocker 1):** the first build forgave the fall on any taut step, so at terminal speed a
hook fired at the floor with Space held on the last airborne step (the reel shortened the rope below the hand distance,
and the stretch pull dragged the body down into the floor) erased a lethal fall. Pinned by
`reeling_into_the_floor_never_erases_a_lethal_fall` (fire and reel on the last step, and fire one step earlier) and
`only_a_rope_holding_the_body_up_is_a_catch`; `catch_arrests_without_damage` still holds.
**Fix (S8g-1 recheck, N1, 2026-12-03): a catch is judged on the speed the rope leaves.** Holding the body up was
not enough: at terminal speed with the feet at (0.5, 64.2, 0.5) over a stone top at Y 64, a hook fired and reeled at the
west face of (3, 65, 0) (anchor (3, 65.5, 0.5)) is a mostly sideways pull that trimmed the downward speed from 0.78 to
about 0.68 b/step; the floor still did the stopping, and the whole lethal fall was cleared. The rule now rests on the fall
damage model, which counts DISTANCE (§1.5, `survival::fall_damage`, 3 blocks safe). `physics::fall_worth(v)` is the
distance a body falling from rest under this step's gravity (0.08 b/step², no drag) has fallen when it moves at `v`:
`v (v + g) / 2g`, exact at whole steps (pinned against the engine's own free fall by
`grapple_tests::fall_worth_is_the_engines_own_free_fall`). `physics::rope_catch(fall, vy)`, with `vy` the vertical
velocity after the rope on a held-up step: when the downward speed left is worth no more than a safe fall
(`fall_worth <= SAFE_FALL_BLOCKS`, so about 0.654 b/step or less) the rope arrested the fall and the fall becomes
`min(fall, fall_worth(speed))`; otherwise it is no catch and the whole fall stands. So a hang (speed 0) clears the fall,
a lowering by Shift (about 0.2 b/step, worth 0.35) lands unhurt with the rope on, a body caught at a safe speed keeps
what that speed carries if it falls on, and a glancing pull that leaves 0.68 (worth 3.2) saves nothing. It is a threshold
(accepted): a pull leaving 0.66 b/step saves nothing, one leaving 0.65 leaves only what 0.65 is worth. **Superseded by
recheck 2, below.**
**Fix (S8g-1 recheck 2, 2026-12-03): an arrest is near rest, in the air.** The safe-landing threshold was fragile
at its edge: from feet (1.0, 64.2, 0.5) with 40 banked, the same wall shot leaves 0.646 b/step (worth 2.93, under the
threshold) and the floor stops the body on that very step, so the lethal fall was erased; and from (0.5, 65.0, 0.5),
wall (3, 66, 0), a catch at 0.646 banked 2.87 with 0.36 clearance, so Shift on the next step (the rope slack and still
on) landed at 3.23 for 1 HP where holding no key landed unhurt. The rule changed, not the number:
`rope_catch(fall, vy, landed)` is an arrest only when (1) the step ENDED AIRBORNE (on a step that meets the ground, the
ground did the stopping and the landing takes the fall as it stood before the step plus that step's drop), and (2) the
rope left the body coming down no faster than `ROPE_ARREST` = `grapple::REEL_OUT` + gravity (0.2 + 0.08 = 0.28
b/step: the rope's own pay-out, the steady speed of a Shift lowering, plus one step of gravity). The fall then becomes
`min(fall, fall_worth(speed))`, which is at most 0.63 blocks, far under the 3-block safe fall, so an arrest never leaves
anything that hurts and the edge of the rule is between "not yet arrested" and "near rest", never between two
damaging amounts. A real arrest converges to rest in a step or two (the stretch is projected back onto the rope), so a
hang, a swing's low point and every taut step of a Shift lowering (about 0.2 b/step) are arrests, and a lowering banks
at most a few tenths of a block. A glancing pull that only trims a fall (0.68, 0.646) is no arrest, whether the floor
comes on that step or the next, and so Shift after it changes nothing: the fall was never arrested. Why not the simpler
"any upward pull on a step that ends airborne, then the fall is what the speed is worth": terminal speed (0.78) is worth
only about 3.6 blocks, so any tug one step above the floor would cut a 40-block fall to 1 HP, the original exploit one
step earlier. Pinned by `a_closer_side_wall_pull_never_erases_a_lethal_fall` (the recheck's case on its landing step
and one step earlier), `shift_after_a_wall_pull_never_adds_damage` (the review's (0.5, 65.0, 0.5) case: Shift never hurts
more than no key), `a_catch_never_applies_on_the_step_that_lands` (a slow, held-up step that meets the floor keeps the
whole fall) and `a_rope_catch_leaves_the_fall_the_speed_is_worth`; the overhead arrest, Shift lowering and queued
landing tests stay green. **Superseded by recheck 3, below.**
**Fix (S8g-1 recheck 3, 2026-12-03): one smooth rule, no cliffs.** Recheck 2's rule had its own cliff: a taut swing
off a ledge (start (23.4, 84, 0.5), ledge edge X 23, hook at the underside of (0, 86, 0), no key) came down slowly, the
rope slowing it from 0.284 to 0.249 b/step on the step the feet met the floor at Y 64, and the landing-step exclusion
charged all 20 blocks of descent for 17 HP. Every rule so far (a threshold, a landing-step exception, the pay-out speed) put
a cliff on speed, and because fall damage counts DISTANCE while terminal speed is low (0.78 b/step is worth only about 3.6
blocks of free fall), a cliff on speed always has an exploit on one side and a regression on the other. The rule now: on
every step the rope pulls (`held_up`, the constraint took downward speed away), the banked fall is multiplied by
`(v_after / v_before)^2`, the share of the downward kinetic energy the pull left (`physics::rope_scale`): `v_before` the
downward speed just before the pull (after gravity), `v_after` just after it; `v_after <= 0` clears the fall;
`v_before <= 0` changes nothing. The pull comes before contact within the step, so it applies on the landing step too, and
the step's drop is added after the scaling. There is no threshold, no landing-step exception and no pay-out gate (all
removed: no test needed them). Results: a full overhead arrest clears the fall; a glancing pull from 0.78 to 0.646 (or
0.68) keeps about 69% (76%) of a 40-block fall, still lethal; a swing shrinks the bank every step it pulls, so a slow
touchdown is unhurt; a steady Shift lowering (0.28 to 0.2 each step, share 0.51) settles at about 0.4 blocks banked.
Pinned by `a_taut_swing_that_touches_down_slowly_takes_no_damage` (recheck 3's swing, floor at Y 64 and one lower),
`damage_never_drops_below_the_scaled_bank_and_grows_as_the_pull_weakens` (a grid of pull strengths at terminal speed: the
damage is never below `fall_damage(40 * share)` and never falls as the pull weakens), `a_rope_pull_scales_the_fall_by_the_energy_it_leaves`
(the rule, and no jump anywhere along the pull), `a_pull_on_the_step_that_lands_counts_scaled`, and the earlier cases
under the new rule: round 1's and round 2's glancing wall pulls stay lethal (`a_side_wall_pull_never_erases_a_lethal_fall`,
`a_closer_side_wall_pull_never_erases_a_lethal_fall`), `shift_after_a_wall_pull_never_adds_damage` (restated: only a
real drop ever adds to the bank, so Shift after the pull lands lighter than no rope; holding no key keeps the rope taut for
a second pull and may land lighter still, since paying out is braking less; round 2's "Shift never worse than no key"
held only under the cliff rule's erased bank), the overhead
arrest, the Shift lowering to the floor and `a_catch_keeps_an_already_queued_landing`. **Superseded by recheck 4,
below.**
**Fix (S8g-1 recheck 4, 2026-12-04): a steep, taut rope supports the body, like a ladder.** The energy rule
failed too: repeated shallow pulls from a far, low anchor (drop from (0.5, 110, 0.5), fire below Y 71 at the west
face of (18, 77, 0), no key) each multiplied the bank down while gravity restored the speed between them (0.656 to
0.747 b/step all the way down), so a 43 HP fall landed for 7 (and 46 to 11 alternating Space and Shift, 43 to 10
holding Space then letting go). Diagnosis: the engine's fall damage counts the distance since the last SUPPORT, not
energy, and every speed or energy rule fights that model. The rope now uses the model itself, the one ladders, vines
and water use, and the owner's binding rule ("a taut catch means no fall damage"). A rope SUPPORTS the body on a step
when all of these hold: (1) it is taut and pulls the body up that step (`Constrained::held_up`, which implies taut);
(2) the anchor is above the body's centre (feet + 0.9); (3) the line from the centre to the anchor is within
`ROPE_SUPPORT_MAX_ANGLE` = 60 degrees of the vertical, measured at the start of the step. On a supported step the
fall distance resets to 0, the step's own drop included, landing step too. On any other step the rope does nothing
to the fall: no scaling, no reduction. Slack, sideways, level and below-anchor ropes give nothing. `rope_scale` is
removed. **The angle is the only tuning knob**: how steeply a rope must hang to hold you. At 60 degrees the rope's
pull still has at least half of its tension acting upward (cos 60 = 0.5), so it is carrying the body rather than
dragging it sideways; shallower ropes are mostly sideways and are treated as no support. Results: an overhead arrest
resets (0 HP); a pendulum is supported through most of its arc; recheck 3's slow swing is supported near the bottom
(0 HP); a Shift lowering from a hang is supported every taut step (0 HP); a side-wall or glancing pull from a level,
low or far-sideways anchor counts for nothing (the fall stays whole). **Intended:** a fall that swings under a steep
rope just before the floor is saved, like grabbing a vine or a water bucket just before the ground: the rope is a
support, and the last support is where a fall is counted from. Pinned by `repeated_shallow_pulls_never_shrink_a_lethal_fall`
(recheck 4's three traces; every step adds its drop or is a reset on a taut, above, steep step; with no supported step
the landing is the untethered one; the third trace lets go by G before the floor but does not reproduce the wall
clip), `a_rope_within_sixty_degrees_resets_the_fall_and_beyond_it_does_nothing` (59 resets, 61 does nothing),
`rope_supports_is_above_and_within_sixty_degrees`, `a_level_or_lower_anchor_gives_nothing`,
`a_slack_rope_gives_nothing` and `a_supported_landing_step_is_reset`. Restated under this rule: the round 1 and round 2
glancing wall pulls are back to "damage equals the control" (the near-level wall anchor never supports), and
`shift_after_a_wall_pull_never_adds_damage` asserts Shift, no key and no rope all land the same whole fall.
**Fix (S8g-1 recheck 5, 2026-12-04): a supporting rope runs clear and hangs outside the body.** Support never
checked the rope's path: from feet (0.48, 64.06, 0.5) at terminal speed with 40 banked, a hook at the underside of
(2, 71, 0) clears the stone at (1, 66, 0) on the eye's ray, but the rope from the hand runs through it, and the steep
pull on the landing step cleared a 38 HP fall; and from feet (0.8, 64.05, 0.5) the west face of a lone glass pane at
(1, 65, 0) gives an anchor (1, 65.5, 0.5) inside the player's own hitbox. Two more conditions for support: the anchor
lies outside the hitbox expanded by `ROPE_ANCHOR_CLEARANCE` 0.1 (so a rope shorter than that cannot support), and the
segment from the HAND (the rope's attachment, feet + `grapple::HAND`; not the eye, whose ray can clear a block the
rope passes through) to the anchor crosses no solid block (or unloaded column), by the firing ray's own voxel walk
(`raycast::cast_ray_with`), ignoring the anchor's own block and the cell the feet stand in. The walk is at most the
rope's length in cells and runs last, only on a step whose rope is already taut, pulling up and steep. The firing
ray is unchanged: a shot that lands can still hang a rope that does not support. Pinned by
`a_rope_through_a_wall_never_supports` and `an_anchor_inside_the_body_never_supports` (each lands the whole lethal
fall); the overhead arrest, pendulum, swing touchdown and recheck 4's three traces (now asserted still supported,
0 HP) stay as they were. **Recheck 6 (2026-12-04): the clearance walk sees shapes, not cells.** It treated a whole
partial-shape cell as solid, so a rope through the empty side of a lone cobblestone wall's cell (feet (0.48, 64.06,
0.03), hooked under (2, 71, 0), wall at (1, 66, 0): the rope stays below Z 0.21, the post starts at Z 0.25) was refused
and a clear catch landed for 38 HP. A visited cell now blocks only where the segment crosses one of its collision
boxes (`World::collision_boxes_at`, the boxes the body collides with; a slab test per box), and the cell below each
visited cell is asked too, for a post taller than its cell. Unloaded cells still block. Pinned by
`a_rope_past_a_wall_post_through_its_empty_side_supports` (0 HP) and `a_rope_through_a_wall_post_never_supports` (the
rope through the post supports nothing; with no wall the same rope does). A landing
already queued is never touched (only the fall in progress is). Pinned by `a_side_wall_pull_never_erases_a_lethal_fall`
(the recheck's exact case, and one step earlier), `a_genuine_overhead_arrest_takes_no_damage_with_the_rope_on`,
`a_catch_keeps_an_already_queued_landing` and (since recheck 4) `rope_supports_is_above_and_within_sixty_degrees`.

**Thin panels at rope speed (S8g-1 diff review, blocker 2).** The collision passes now sweep the cells a sub-move
crossed, not only the cell its leading face ends in (§1.4 "Swept crossing"), so a slack-attached body at the 0.9 cap
stops at a door panel at the far side of its cell instead of passing it. Pinned by
`rope_speed_never_tunnels_an_east_facing_door` (the review's case: from x 0.51, leading face 0.81, panel 0.8125) and
`rope_speed_never_tunnels_any_shaped_block` (every shaped solid, every meta, six directions, 64 start offsets).

**Local authorisation.** A press is latched per seat by the frame path (`PlayerSlot::grapple_edge`) only in play, typed
by what it meant (`grapple::Edge::Fire` with no rope out, `Edge::Release` with one), and taken by the first fixed step
after it (kept over a zero-step frame, once in a catch-up frame). A frame's steps run BEFORE its input, so a press is
taken by the next frame's first step (pinned by `game_harness_grapple_press_order_over_zero_and_due_step_frames`). The
step takes it only if the seat is still in play then (`GameState::grapple_in_play`, the frame path's predicate: a screen
opened later in the latching frame drops it), and resolves it (`grapple::resolve_edge`): a let-go lets go of a rope out
and does nothing when the rope is already gone (it never comes back as a fire); a fire fires if no rope is out and the
seat may (hook in the off-hand, not seated, not dead, not Spectator, not joined). The pause drops every pending press
(`end_all_use_presses`). **Fix (S8g-1 diff review, major 3):** a press survived the pause, an inventory opened in
the same frame, and a night in bed taken in the same frame (whose release press then came back as a fire). Pinned by
`game_harness_grapple_pending_press_does_not_survive_the_pause`, `..._press_with_the_inventory_opening_never_fires`,
`..._release_press_and_a_night_in_bed_never_refire` and `grapple_tests::a_let_go_press_never_comes_back_as_a_fire`.
**Fix (S8g-1 recheck 2):** freeing the cursor also clears the raw press not yet latched (`InputState::grapple`,
the touch button's `grapple_pressed`), so G pressed, then Esc to pause and Esc to resume, all before the next redraw,
never fires (`game_harness_grapple_a_raw_press_before_its_first_frame_does_not_survive_the_pause`). **Recheck 3:** a G
tapped WHILE paused is refused where it is made: `GameState::press_key` drops the raw grapple press when the seat is
out of play (`touch_suspended`: paused, a screen open, dead, the same gate the touch buttons use), so it never fires on
the first frame after a resume (`game_harness_grapple_a_tap_while_paused_does_not_leak_through_the_resume`). **Recheck 4:**
taking the cursor back clears nothing (recheck 3 had it clear the raw press, which also dropped the first touch
grapple on Android when the native focus reconciliation recaptured the cursor before the frame read it), so a press
made in play survives a recapture (`game_harness_grapple_a_recapture_alone_keeps_a_press_made_in_play`).
**Fix (S8g-1 recheck, N3, 2026-12-03): a press goes when play is left, not when it is next looked at.** The step's
and the frame's checks only see the state at that moment, so a screen opened and shut again between them let a press
through: G and E on a zero-step frame, then Esc before the next frame; Esc to pause and Esc to resume both before the
next frame. Now a pending press is dropped (1) at the end of every frame, after its input and UI
(`GameState::grapple_frame_end`: every seat outside play mode or not `grapple_in_play`, the cursor not read, so touch
keeps its presses); (2) when the cursor is freed (`release_cursor`, the keyboard seat: any screen, the pause, a lost
focus); (3) at the pause for every seat (`pause_game`, the one way in for Esc, Start, a lost controller and a frozen
crafting window); (4) when chat opens from a key; (5) when the hook leaves the off-hand at a window commit
(`grapple_hands_committed`, rope out or not). `grapple_in_play` now also takes every per-seat window
(`PlayerSlot::hud_dialog_open`), so a second seat's dispenser (missing before: a controller seat's cursor always reads as
captured, so D-pad up could fire behind it), shared container, tip jar, bounty board, repair bench, market hub, auction,
bazaar, bell, Plan and commission windows all hold its press. Pinned by
`game_harness_grapple_inventory_opened_and_closed_before_a_step_never_fires`,
`..._pause_and_resume_within_a_frame_drop_the_press` (two seats), `..._pending_fire_goes_when_the_hook_leaves_the_off_hand`
and `..._a_second_seats_windows_hold_its_press`.

**Cuts, committed at the transition (`PlayerSlot::let_go_grapple`: rope, pending press and drawn flight).** A rope on a
seat that may not hold one is also let go at the step and at every frame. Let go at the commit itself: the hook leaving
the off-hand through any local window commit (`GameState::grapple_hands_committed` after a click, a swap, a screen's open
or close and the furnace, dispenser and chest clicks), a horse or cart mount at its acceptance, a death in the tick that
kills (the `just_died` pass, so a landing after the step's physics never draws a dead body on a rope; dead seats draw no
rope), the world exit (`leave_world`, for the retained seat), the island doorway's relocation before its save (a failed
save keeps play on the island), respawn, a night in bed, `/tp`, waypoints (command and map), trial and island moves, the
Place-trial rewind, Spectator, world load / entry / start and handover adopt. **Fix (S8g-1 diff review, major 4):**
these were sampled by the next frame or step, so a swap out and back between two samples kept the rope, and a mount, a
death or a failed island leave drew or carried a rope for a frame. Pinned by
`game_harness_grapple_offhand_swap_out_and_back_lets_go_at_the_swap`, `..._mounting_lets_go_at_the_acceptance`,
`..._a_death_after_physics_lets_go_in_that_tick`, `..._world_exit_lets_go` and
`game_harness_trials_island_failed_leave_lets_go_of_a_grapple_rope`. Q (the main item), damage and opening a screen
keep it (owner call 5).

**The live column (S8g-1 diff review, major 5).** `grapple::column_loaded` is the LIVE column only: a column
streamed out into the evicted store (its blocks still read through for the sims) holds no anchor and takes no shot.
Pinned by `an_evicted_edited_column_holds_no_anchor_and_takes_no_shot`.

**Joined play (Tier 3 S8g-2, 2026-12-05).** S8g-1 refused the hook on a joined seat; S8g-2 makes it work online.
**Supported matrix:** Mirror joiners on lending hosts, dedicated servers and `--no-lend` hosts; Strict joiners on
lending hosts and dedicated servers (Strict is refused on a `--no-lend` host before any body exists, and is internal:
player text never names it). On a joined client only seat 0 has a server body, so a joined split-screen seat 1 and up
keeps S8g-1's refusal ("The grappling hook works in your own worlds for now.").
- **The authority.** The server body's `Player.rope` is the rope. G rides the movement input as two edges
  (`InputPacket.grapple_fire`, `grapple_release`, with `body_epoch`, the body the fire was authored for), mapped by
  `PlayerIntent::from_input_packet` and replayed with the step they belong to; it is not an `ItemAction`. The server
  authorises each step from its copy's EFFECTIVE off-hand (`server::authorise_grapple`): a fire needs a hook there and
  a finite look, a rope out with no hook there lets go. A hook is never believed (`window_ops::never_believed`: no
  Q-drop, container deposit, frame or block-use pay of a hook the copy lacks). Every commit that can change the
  effective off-hand is watched (`hook_watch` / `hands_committed`): a hook that left lets go and clears queued fires.
- **Life and seat fence.** A death, respawn (Hearth too), seat, dismount and accepted sleep fence the body: the epoch
  moves, the rope is cut, queued fires are cleared, and a fire authored for any other epoch is dropped at intake.
- **The client predicts** with the same shared step and reconciles against `own_body` (the per-owner echo: epoch,
  velocity, flags, rope; no fall distance, since the server lands a joiner's falls). A local cut is never re-hung by a
  late echo (the release fence); replay never crosses a life or a mount (the epoch fence); after a transition the
  first G waits up to 10 steps for the new body. An anchor in a column the client has not been sent is held, not let go.
- **Other players' ropes** are drawn straight from the hand to the anchor (a cell and a face per rope, the peer list,
  Spec 04), a picture only: they move nothing. A host's own seats (lending and `--no-lend`) are sampled into the same
  list.
- **Owner calls kept (accepted gaps).** (1) Swing reach is deferred to S8g-3: an edit made at the edge of reach while
  swinging fast can be refused and rolled back; stationary building at the edge of reach while hanging is accepted in
  both modes. (2) A fire the server's copy cannot back is refused silently (one server log per attach); the client
  converges to no rope and to the server's motion. (3) Peer ropes are straight lines; a peer list can wait several
  ticks behind continuous chunk streaming (visual only). (4) The Keep checkpoint carries the rope and the epoch for a
  bit-for-bit restore in the test harness only; a returning player attaches with a fresh body and no rope. The rope is
  never in a save, a sidecar, an export or a replay, and a restore refuses a rope or an epoch no server could have
  left (Spec 04). A fire evicted from a full input queue by a host stall is cancelled, never applied late; a seat and a
  dismount heard in one poll never fire the shot sent before them.
Pinned by `test_integration::{grapple_authority, grapple_joined, grapple_peers, authority_checkpoint_rope}`,
`prediction_rope_tests`, `rope_wire_tests` and the GPU batch `test_game_harness::tests::grapple_joined`.

**Survival bounds (measured, `grapple_tests::route_*`).** Flat ground and open sky: no anchor, no gain. A cliff: the
climb is at most 3 b/s with no step faster than the cap, and a release at the top rises at most 6.3 above the anchor.
A line of trunks: peak speed at most the cap, height at most the trunks' tops + 6.3. The loaded edge: nothing hooks
across it, and a rope to a column that leaves lets go.

### 1.11 The Blimp (Tier 3 S8b, 2026-12-08, on `tier3-s8b`)

**Why (owner).** A slow way to ride the sky in Survival that runs on what a place makes: gas from a working Gas Works.
It sinks gently and never drops. Plan: internal `work/tier3/s8b-lean-plan.md`; as built: `s8b/lean-notes.md`. Module
`blimp.rs` (one constant per number).

**The Envelope.** `MaterialId::BlimpEnvelope` (wire 169), "Blimp Envelope", stack 1, complexity tier 2 (its trade
value; Barter only, never for sats: `economy::never_for_sats`, Spec 06). Crafting grid (3 x 3),
`crafting::BLIMP_ENVELOPE_PATTERN`: wool, wool, wool / wool, Iron Ingot, wool / Lead, wool, Lead (6 wool, 1 Iron Ingot,
2 Leads). Spec W's 12 wool, 4 leads and 1 iron does not fit a 3 x 3 grid (owner call 1). Shown on the Transport card.
`window_ops::never_believed` includes it: a joiner never places one the server's copy of its bag does not hold.

**Placing.** Right-click a block with the Envelope in hand where the play mode lets you edit: the blimp's foot cell is
the block above the one clicked. The hull is 3 x 3 x 3 (`Hitbox` 2.0 wide x 3.0 tall, `Flying`: no gravity, block
collision kept). `blimp::can_place` needs every hull cell to be AIR (tall grass, snow layers and water block it), every
hull chunk present, foot y 0 to 252, and no other blimp's hull overlapping (foot cells within 2 on every axis). A refusal
is the existing "You can't use that here." (`ItemNote::NotHere`). One Envelope is spent. **A new blimp has no gas**, so
place-then-punch is never a free refill. A blimp is a vehicle, not a creature: `MobType::Blimp`, no AI, no Health, no
spawn table, no drops. A joiner places by `ItemAction::PlaceBlimp` (Spec 04 §4.2h).

**Recovering.** Punch a blimp that is unridden, grounded (the cell under its foot is not AIR; a water or lava surface
counts) and not held by a rope: it is gone and one Envelope drops. **Its gas is lost.** A ridden, airborne or hooked
blimp takes no harm from a punch. A Strict seat's typed attack at a blimp does nothing (Mirror seats recover).

**Riding.** Right-click to sit (`mob::is_rideable`; the hint "WASD to steer, Space up, Crouch down. Land to get off.").
Steering is per tick (`blimp::steer`, via `riding::steer`): WASD along the camera at 0.10 b/tick (2 b/s; a horse is
0.30), Space climbs and Crouch descends at 0.05 b/tick. Crouch on the ground gets off. The ceiling is foot y 252 (the
world top 256 less the hull). A blimp is exempt from entity drag in `entity::tick_entities`: steer and rest set its
velocity each tick, and that is its displacement in blocks per tick.

**Gas.** Full is 24,000 ticks (one world day of riding). A ridden blimp burns 1 a tick; an unridden one burns nothing.
At or below 2,400 (10%) it cannot climb and sinks at 0.02 b/tick until it stands on something (no sink when grounded);
the one toast "Low on gas: it will come down gently." shows when the gas falls to that band. A grounded blimp with a
working Gas Works (§16, S8a) within 3 blocks (Chebyshev) refills at 20 a tick, full in 1,200 ticks (1 minute), ridden
or not; never in the air. The HUD shows four gas segments and "low" (`hud_ui::draw_blimp_gas`); a joiner reads the band
off its mount's `EntityUpdate.state`. Gas is saved in the blimp's pet row (`SavedTamedPetData::Blimp { gas }`, Spec 02
revision 18).

**Wind.** A ridden, unhooked blimp drifts 0.01 x the derived wind speed b/tick along its 8-point direction
(`wind::sample` at the blimp's foot height; no sync, no save). An unridden blimp stands still.

**The hook (§1.10).** A grappling hook fired at a blimp hooks it: any face of the hull counts, and the rope always hangs
from the keel's underside (the keel is the foot cell; the rope is `{keel, FACE_DOWN}`, so the rope's wire form does not
change). The game keeps a transient list of hulls (`World::sky_hulls`, never saved or sent; a joined client rebuilds it
from its mirror) and `grapple::fire` takes the nearer of the block and the hull. **A hooked blimp holds still** (no
steer, no wind, no sink) and **cannot be recovered**. If the blimp moves or is gone, the rope lets go as Broken.
**G from the seat** with a hook in the off-hand climbs out onto a rope from the keel (`blimp::rope_down`: unmount,
no settle, rope length hand to anchor); with no hook the usual off-hand hint shows and the rider stays seated. A joiner
sends the existing `grapple_fire` bit and follows the server's dismount (no wire change).

**Accepted gaps / owner notes** (plan defaults taken; the owner may change any):
1. "Grounded" is the cell under the foot not AIR (water and lava surfaces count), not `OnGround`, which a `Flying`
   entity never sets.
2. A hull that is not clear is refused with the existing "You can't use that here."; hull clear means AIR only.
3. The Envelope's complexity tier is 2 (its default trade value, Barter only).
4. A Strict seat's typed attack at a blimp does nothing; Mirror seats recover. No joined-punch integration test yet.
5. Crouch while grounded gets off even when hooked (so a rider is never stranded).
6. With low gas, Crouch descends at 0.05, faster than the 0.02 sink.
7. The low-gas toast fires only on the fall into the low band; mounting an already low blimp shows the bar, no toast.
8. Wind direction 0 is north (-z), clockwise; the nudge is sampled at the blimp's foot height.
9. A blimp's broadcast yaw follows its heading, 0 when still.
10. A rope fired at a moving ridden blimp hooks where the last species pass put it; if the blimp crosses a cell boundary
    that tick the rope lets go at once. A held blimp does not move, so a held rope is stable.
11. A ridden, hooked blimp still burns 1 gas a tick.
12. Rope-down does not settle the body; the rider hangs from the keel on a rope about 1 to 2 long.
13. A joined client does not predict the climb-out from the seat; it follows the server.
14. A rope knows its anchor by cell only. Two blimps that fly into the same keel cell are both held by one rope, and a solid block put in a gone blimp's keel cell keeps the rope (review, accepted).
15. A Strict seat has no typed blimp place or punch: its place click is untyped and refused (the action session pauses), and a typed attack does nothing to a blimp. Trigger: Strict seats get typed place and use.
16. On a `--no-lend` host, a blimp the host places lives in the host's world copy only and never reaches joiners (the bridge mirrors blocks, not blimps). Goes with the `--no-lend` bridge.

Review fixes (12-08): the host's own rope (a lending host's `trusted_rope`) holds a blimp; a blimp is grounded on any block under its 3 x 3 hull; a climb stops under a roof (`roof_clamp`, since entity physics collides only downward); an Envelope needs the block it was used on to still be there; Creative takes no Envelope on either path; an auction refuses a never-for-sats lot before it leaves the inventory and will not start one.
---

## 2. Block Interaction

### 2.1 Block Breaking

Block breaking is **progressive** — the player holds the attack/break input, and the block gradually cracks over time until it breaks.

**Break time formula**:

```
base_break_time = block_hardness / tool_speed_multiplier
```

If the tool is the wrong type for the block (e.g., pickaxe vs dirt), `tool_speed_multiplier` = 1.0 (hand speed). If the correct tool is used, the multiplier depends on tool tier.

> **Proof-of-play credit (Spec 6 §2.2).** Breaking a block tallies `block_work` into the world's `total_work` / scenario score on a successful harvest — **except** for blocks a *player* placed, which yield **no** work or hash-driven drop when re-mined (you still recover the item). This closes the chop-restand-rebreak / place→break farming loop. The origin is tracked by a per-voxel "placed" bit (Spec 2 §4.3). BUILT 2026-06-08.

| Tool Tier | Speed Multiplier | Example |
|---|---:|---|
| Hand (no tool) | 1.0 | Punching anything. |
| Wood | 2.0 | Wooden pickaxe on stone. |
| Stone | 4.0 | Stone pickaxe on stone. |
| Iron | 6.0 | Iron pickaxe on stone. |
| Diamond | 8.0 | Diamond pickaxe on stone. |
| Satori | 9.0 | Top-tier tool on stone. See §3.8 for material provenance. |

**Hardness values** (selected blocks):

| Block | Hardness | Hand Break Time | Best Tool | Best Tool Break Time |
|---|---:|---:|---|---:|
| Dirt | 0.5 | 0.75s | Shovel | 0.1s (instant feel) |
| Sand | 0.5 | 0.75s | Shovel | 0.1s |
| Wood (log) | 2.0 | 3.0s | Axe | 0.5s (wood tier) |
| Stone | 1.5 | 7.5s (hand cannot harvest) | Pickaxe | 0.375s (iron) |
| Iron Ore | 3.0 | Cannot harvest by hand | Pickaxe | 0.5s (iron) |
| Obsidian | 50.0 | Cannot harvest by hand | Pickaxe | 6.25s (diamond) |
| Bedrock | Infinity | Indestructible | None | N/A |

**Logs keep their tree type (as built, 2026-11-15; supersedes the species-neutral GreenLog drop of Wave 29 and Spec 28b).** The tester broke birch and oak and got the same olive "Green Log" from both, a placed "birch" came out oak, and oak took far longer to break than birch. Cause: every species' log mined to the one material `GreenLog`, which always placed as an oak log and crafted oak planks, and only `OAK_LOG` had a hardness entry. Now:
- *Drops.* Breaking a log of any species, natural or placed, by any path (hand, tool, tree felling, explosions, a joiner's break the server judges) drops that species' log **block**, one per block (`BlockRegistry::mine_drop`: a log is a self-drop; a tapped rubber log drops the plain rubber log). Nothing drops `GreenLog` any more, a Drying Rack broken with logs on it spills oak log blocks (the rack is species-neutral), and there is no save or wire change: the `GreenLog`, `SeasonedLog` and `KilnDriedLog` materials stay, so a legacy `GreenLog` stack still places as oak, crafts oak planks, hangs on the rack and burns.
- *Placing logs.* Click the top or underside to stand the trunk upright. Click an east or west face to lay an east–west beam, or a north or south face to lay a north–south beam. The clicked face sets the axis for all seven species, including tapped rubber. Changing the view leaves it fixed. A Plan keeps that axis, a quarter turn swaps the two horizontal directions and a guided build checks the axis. Picking up the log returns its usual species and the next placement chooses its axis afresh.
- *A log block is fresh (green) wood.* `block::is_any_log_block` is the one predicate. The Drying Rack takes any species' log block or a legacy `GreenLog` and seasons it into the species-neutral `SeasonedLog` (`drying_rack::species_of_green_item`; the joiner block-use rule and its pay path use the same check). The campfire and furnace share `campfire::fuel_value`. A log block gives the same 600 machine steps as a `GreenLog`, half the fuel of a `SeasonedLog` and a quarter of a `KilnDriedLog` (§3.10). Fresh wood also makes the campfire smoke. Recipes that take "any log" (the campfire, the 1x1 plank recipe, `crafting::is_logish_slot`) accept every species log block and the three materials; a species log block crafts its own species' planks (`block::species_for_log`, `planks_block_for`; rubber included). **The matcher's one wood rule (`crafting::match_recipe`).** The grid is matched exactly first, so a tree-specific recipe wins (birch planks make a birch fence post; a birch log makes its own planks). If nothing matches, it is matched again with every species' planks read as `OAK_PLANKS` and every species' log block as `OAK_LOG` (`materials_normalised`, which since pt1124 also applies the stone rule below), mixed species included, and that result is returned, unless it is species-dependent (any species' planks or log, a fence post, or a wooden slab, stairs, door, trapdoor or fence gate: `crafting::species_dependent_output`), in which case the grid makes nothing: those come from an exact match alone, so a mixed row of birch, spruce and birch planks is still rejected rather than read as oak slabs. So wherever the tree doesn't matter (wooden tools, a crafting table, sticks, a chest, a door...) any planks and any log work, and a birch-plank pickaxe is a wooden pickaxe; the three log materials keep their own rules (`is_logish_slot`). The recipe book's "can I craft this" (`crafting_catalogue::can_craft`) and Fill from bag share one test (`crafting::affordable_grid`), so all three agree. **"Fill from bag" substitutes the wood species** (`crafting::affordable_grid`): the exact card grid is tried first; if the bag can't pay for it, every `OAK_PLANKS` cell becomes one species' planks (or, last, planks taken species by species from a mixed bag) and every `OAK_LOG` cell that species' log block or one of the three log materials, in `ALL_WOOD_SPECIES` order (oak first), and the first grid the bag affords whose `match_recipe` output equals the card's output (item and count) is laid. So a bag of birch planks fills the Crafting Table card and a bag of birch logs or legacy Green Logs fills the Campfire card, while a species-specific card (Oak Fence Post) never quietly makes another species' item. It is deterministic from the example and the bag alone, so a joiner's client and the server's window choose the same grid (no wire change).
- *One hardness.* Every log block (any species, the tapped rubber log) breaks in oak's owner-tuned 4.5 s by hand and gets the same axe speed-up (`crafting::block_hardness` and `best_tool_for` over `is_any_log_block`). The "Wood (log) 2.0" row below is the original design number; 4.5 s is what is built. Every species' planks break like oak planks (2.0 s, axe) and every species' leaves like oak leaves (0.2 s), over `is_any_planks` / `is_any_leaves` (before 2026-11-15 they fell to the 1.0 s default).
- *Icons.* The three log materials are no longer a flat colour swatch: the hotbar, off-hand box, inventory, crafting grid and cursor draw the oak log's icon with a per-stage tint (`item::log_material_icon`). The held and dropped log materials use their 32-texel artwork (Spec 03 §7.5a). (pt1124) The same one painter (`item_icon::paint_item_icon`, Spec 03 §5.10) now draws tools as their held shape, armour as a per-slot silhouette in the material's colour, a Plan as a blueprint scroll, every other material as its own texture layer, and shaped blocks (slabs, stairs, doors, trapdoors, gates, walls, fence posts) as their shape: no slot shows a flat colour square and a letter any more.
- *Pick block.* A carried birch log answers for a birch log (the exact item); the log materials remain alternates for an oak log, for legacy stacks.

**Cobbled Deepslate and the one stone rule (pt1124, 2026-11-25).** Mining pure deepslate, or any of its three
visual variants, placed or natural, now drops **Cobbled Deepslate** (block 385, `BlockRegistry::mine_drop`), as stone
drops cobblestone; before it dropped pure deepslate itself, which no stone-tier recipe took. The Satori roll is
unchanged and separate (`break_drops::satori_drop`, only the pure-deepslate family rolls; cobbled deepslate is not in
it), and it is untouched on purpose: a qualifying vein hit gave pure deepslate plus its Satori before, and now gives
Cobbled Deepslate plus its Satori (the Satori is never instead of the block's drop; the vein hash, eligibility and
exposure are as they were). Pick block on deepslate still picks pure deepslate
(as on stone it picks stone). Cobbled Deepslate breaks in 3.5 s by hand (cobblestone 2 s, pure deepslate 15 s), wants a
pickaxe, drops itself with a wooden one or better, and resists a keg like cobblestone (6.0, `explosion::blast_resistance`). **The stone rule** is the
wood rule's twin, in the same retry of `crafting::match_recipe` (`materials_normalised`): if the exact grid makes
nothing, cobbled deepslate is read as cobblestone (`block::is_stone_crafting_material`), mixed or not, so it makes
stone tools and the stone bow, the furnace, lever, dispenser, dropper, piston, salt lick and Commons Stone; a
cobblestone-made output (cobblestone, the cobblestone wall, a cobblestone slab or stairs: `crafting::cobblestone_output`)
comes from real cobblestone alone. Three cobbled deepslate in a row make deepslate slabs, and its stairs and wall
shapes make deepslate stairs and walls (`building_variants::id_for_base` reads it as the deepslate material), so the
deepslate variants stay craftable in Survival. The recipe book's "can I craft this" and Fill from bag substitute it
too (`crafting::affordable_grid`: every `COBBLESTONE` cell as Cobbled Deepslate, all or stone by stone from the bag,
cobblestone first, under the same "same output" check), and so do the deepslate slab, stairs and wall cards, whose
grids show pure deepslate: each `PURE_DEEPSLATE` cell may be Cobbled Deepslate, all or stone by stone from the bag (pure
first), and the substituted grid must make the card's own variant (pt1124 review 14). Not smeltable: the furnace smelts ores only (cobblestone does
not smelt to stone either). The recipe book cards still name cobblestone. `/give cobbled_deepslate` needs the
registry-wide `/give` fallback (another pt1124 lane); its display name is "Cobbled Deepslate".

**Bedrock in Creative (pt1124).** Bedrock the world generated is unbreakable for everyone, in every mode. Bedrock a
player placed (the per-voxel placed bit, `World::is_placed`, which every placement sets and the save keeps) can be broken
in Creative, by a local seat or a joiner; in Survival it holds like the world's. One rule, `block::unbreakable(id,
creative, placed)`, read by the break arm (`game_loop`) and the server's edit checks (`validate_block_edit`,
`cell_permitted`). A joiner still cannot place bedrock. A joined client learns the placed bit with a pushed chunk, not
with a single `BlockChange`, so in Creative a joined client never refuses a bedrock break itself
(`block::break_gated_locally`): it asks, and the server's own check decides (natural bedrock is refused and sent
back; bedrock a host placed after the joiner's chunk arrived breaks; review 7). It asks only where it has a request
the server answers (`block::can_ask_bedrock_break`: the native Mirror seat's queued edit). The web build (no request
path; it is an offline taster) and a Strict seat (whose movement packet may carry no edit: the server would close the
session) refuse every bedrock break themselves before predicting the hole (0.2.42, review 3 items 2 and 3; BRIDGE:
a typed Creative break action for Strict seats). Known gap (review 3 item 9, not fixed): a Mirror joiner's refused
natural-bedrock prediction still fires its `BreakBlock` event and counts a block mined before the server sends the
bedrock back. Bedrock a `/we set` or a `/we paste`
writes is player-placed too, so the same Creative player can mine it, and a cell `/we` writes to AIR keeps no placed
bit (`worldedit::write_cell`, review 8). A `/we` cell outside the column's height (Y below 0 or at `WORLD_HEIGHT` and
above) is skipped before anything is touched: no block, meta, placed bit or changed cell (0.2.42, review 3 item 5: a
placed bit at Y 384 used to conjure a phantom section 24 that the save omitted and the checkpoint refused).

**Harvest rules**: Certain blocks require a minimum tool tier to drop items. Mining stone without a pickaxe breaks the block but drops nothing. Mining iron ore without at least a stone pickaxe drops nothing. These rules are defined in the block registry and are plugin-extensible.

**Drops — one set of rules, two places they run (as built, C1 2026-10-07).** What a survival break yields lives in one module, `break_drops` (`break_yield`), read from the world *before* the block leaves it: a harvested crop's drops and replacement (`growth::crop_break`); **lava, water, fire, smoke and air yield nothing to every breaker** (`break_drops::yields_drops`, since 0.11.0 a Survival ray may still target lava, but the mining gate refuses both fluids before a strike, leaving collection to an empty bucket); otherwise, when `crafting::can_harvest` allows the held tool, the mine drop (`BlockRegistry::mine_drop_with_seed`) plus any bonus stack (`bonus_mine_drop`); and a Satori alongside when §3.8's conditions pass, never from a player-placed block. Chance rolls are seeded by tick and cell (`drop_seed`). Single-player and a host's own players run it in the client's break arm and take the yield straight into the breaker's inventory (`take_yield`; **what doesn't fit spills as ground items at the breaker's feet** (`spill_at_feet`, FU2 2026-10-07), the rule a joiner's overflowing grant has — the pickup pass takes it back when space frees up, so nothing is lost; a crop harvest that overflows also says "Inventory full — harvest dropped at your feet", because players repeat-harvest; a Satori that finds no slot spills too and is still counted as found). **A joiner's break is the server's to yield:** the joined client still breaks the block in its own world, tells the server it mined it (and with which tool) and takes nothing itself; the server runs the same `break_yield` on its world and Proof-of-Play secret and grants the stacks by `InventoryGrant` (Spec 04 §4.2e). The joiner gets each drop exactly once; a stack that doesn't fit comes back as a real ground item at its feet (the grant rule: since C3a-fix-1 the client reports the unfit part, `ItemAction::GrantUnfit`, and the server spawns it where everyone sees it — never a ground item only the joiner sees). Face attachments recovered on a break are the server's to spill since C3c-3b (below, §2.9 "Joiners"): the joined client grants itself none; tool wear stays client-side. (A drying rack's logs, an item frame's item and a composter's contents broken by a joiner spill from the server's block as ground items since C3b-2.)

### 2.2 Break Animation

Breaking is displayed as a 10-stage crack overlay on the target block:

- Stage 0 (0-10% progress): Hairline cracks.
- Stage 9 (90-100% progress): Heavy fracturing.
- Block breaks (progress ≥ break_time): particles emit, block entity spawns (or item goes to inventory if close enough).

The crack animation is **client-predicted**. The client knows the block hardness and current tool, so it can animate locally without waiting for server confirmation. If the server determines the break should not happen (moved too far, wrong tool, anti-cheat flag), the crack animation resets.

**Implementation (delivered 2026-05-24)**: The stage is a pure function
`crafting::crack_stage(break_progress, break_time) -> Option<u8>` —
`floor(progress / break_time * 10)` clamped to 0-9, returning `None` before any
progress accrues (so the overlay only appears once mining starts) and for
instant/creative breaks (`break_time == 0`). The ten crack textures are
procedurally generated (`texture_gen::gen_crack_stage`, atlas layers
`block::TEX_CRACK_BASE`..+10): near-black cracks on a transparent ground that
grow in count, length, thickness and opacity with the stage. Rendering: a
slightly-inflated textured cube over the targeted block
(`renderer::build_crack_cube` + `set_crack_overlay`), drawn by a dedicated
alpha-blended, depth-read-only crack pass (Pass 2.6, after the wireframe and
before the viewmodel) using the chunk shader's `fs_crack` entry. The game loop
recomputes the overlay each frame next to the block highlight
(`game_loop.rs`, alongside `set_block_highlight`), so it tracks the existing
`break_progress` state and clears the moment mining stops. Per-player, so
split-screen works. **Deferred**: crack stages for *remote* players mining are
not broadcast (single-viewport/split-screen only); break particles on
completion are a separate feature. See
`docs/foundations/2026-05-24-block-break-crack-overlay.md` and the rendering
detail in `docs/spec/03-rendering.md §"Block-break crack overlay"`.

### 2.3 Block Placement

**Placement rules**:

1. The target block must be air (or a replaceable block like tall grass or water).
2. The player must be targeting an adjacent solid face (ray-cast from eye position).
3. The placed block must not overlap any entity's bounding box (including the player). Exceptions: (a) the player can place blocks at their feet if they have room to be pushed up (e.g., pillar-jumping — placing a block below yourself while jumping); (b) **non-solid blocks (cable, track, torch, sapling…) are exempt entirely** — they have no collision, so they may share a player's cell. Fixed 2026-07-04 ("you cant put the cables on the ground"): the overlap guard used to reject *all* blocks in an occupied cell, which silently no-oped the natural lay-a-cable-at-your-feet gesture. Pure rule: `placement::placement_blocked_by_player` (unit-tested); solidity of the would-be block is peeked via `Inventory::hotbar_placeable_id` before the guard runs. The "step back a little" toast now fires only when a *solid* placement is actually blocked.
4. The player must have the block in their active hotbar slot.
5. Placement reach: **5.0 blocks** from eye position (single value in code: `REACH_DISTANCE = 5.0`, in `lib.rs` and `server.rs`; the server gate adds a small tolerance margin, see §2.5). There is no separate survival (4.5) and creative (5.0) reach; both game modes use 5.0.

**Placement direction**: Blocks that have directional variants (furnaces, stairs, pistons) orient based on the player's facing direction and the face they clicked. Logs orient based on the face clicked (place on top = vertical, place on side = horizontal).

**Server validation**: Every place action is validated server-side:
- Is the target position within reach?
- Does the player have the block in inventory?
- Is the target position valid (air/replaceable, no entity overlap)?
- Is the placement rate reasonable (anti-spam: the client paces normal placements via a 6-tick cooldown ≈ 3.3/s — see §2.8; the server enforces a ceiling no looser than this)?

### 2.4 Immediate Feedback with Server Confirmation

Block placement and breaking use **optimistic client-side prediction**:

1. **Client places block**: Client immediately renders the block at the target position and decrements the local inventory count. Client sends a `PlaceBlock` packet to the server.
2. **Server validates**: Server checks all placement rules. If valid, the block is committed to the world state and the server broadcasts the change to all nearby clients (including the placer, as a confirmation).
3. **On rejection**: Server sends a `RejectPlace` packet. Client removes the predicted block and restores the inventory count. A subtle "pop" animation makes the block vanish cleanly rather than just disappearing.
4. **Latency window**: Under normal conditions (< 100ms RTT), the player never notices the round-trip. The block appears instantly. Under high latency (> 200ms), there is a brief window where the block is "ghosted" (slightly transparent) until confirmed.

Breaking follows the same pattern: the client predicts the break, plays the particle effect, and removes the block. If the server rejects, the block reappears.

### 2.5 Block Reach and Ray Casting

The player's eye position is calculated as:

```
eye_pos = player_pos + (0, 1.62, 0)   // standing
eye_pos = player_pos + (0, 1.27, 0)   // sneaking
```

A ray is cast from `eye_pos` in the look direction up to the reach distance. The ray is tested against the voxel grid using a **DDA (Digital Differential Analyzer)** algorithm, which steps through voxels one at a time along the ray. The first non-air block hit is the target. The face of entry determines the placement side.

**Eye-anchored-aim invariant (CRITICAL — must survive rebuilds).** Every gameplay ray —
block break, block place, combat, item-drop — originates from `player.eye_pos()` + the look
direction (`camera.forward()`), **never** from the third-person render camera's pulled-back
origin (`camera.render_eye()`). In third-person the view is rendered from a moved-back (and,
under free-look, decoupled) render eye, but the crosshair still means exactly what it shows
because aim keeps raying from the true eye + look. A `TestHost::crosshair_target()` integration
test asserts the hit cell is **identical** in `FirstPerson`, `OverShoulder`, and `OrbitBehind`
for the same yaw/pitch/position, and re-runs on every build so the split can't silently
regress. See §1.1.2 and `docs/foundations/2026-06-09-third-person-camera.md`.

**Reach cap and multiplayer anti-cheat (hardened 2026-07-07).** *Superseded for block
edits by the C3d run-10 reach rule below (2026-10-11): a remote player's Reach Claw now
counts from the server's own copy of the edit's slot, so the "flat cap for remote players"
in this paragraph no longer holds for block place/break. It still describes reach checks
that read only a claim (a device interact). Kept as history.* Base block place/break
reach is `5.0` blocks (server gate: `(5.0 + 0.5)^2` squared-distance, the 0.5 a
tolerance margin). The **Reach Claw** tool (§9.7) adds `REACH_CLAW_BONUS = 2.0` blocks
while held. On a hosted session, this bonus is honoured **only for the position-trusted
local/hosting player** — a remote (`server_simulated`) player's block-change reach is a
**flat cap, independent of whatever held item the client claims**. This is deliberate:
the server has no authoritative knowledge of a remote player's actual inventory (only
the client-asserted `held_kind`/`held_id`, used for broadcasting the visible held item —
see Spec 08 §9.0.1), so trusting it for a reach *bonus* would let a modified client claim
a Reach Claw it doesn't have and grief at +2 blocks. (This was a real regression: an
earlier fix widened the server-side gate using the unchecked client claim; re-flattened
for remote players in the 2026-07-07 hardening pass. `// BRIDGE` in `hosted_server.rs`
notes the bonus returns for remote players once remote inventory becomes
server-authoritative.) Melee/combat reach is unaffected — this gate is block-edits only.

**A joiner's Reach Claw counts from the server's copy (C3d run 10, 2026-10-11; run-9b
review MEDIUM-2).** A remote player's block edit now reads the held item from the
server's own copy of the edit's hotbar slot (`validate_block_edit`), in both inventory
modes: a Reach Claw that copy holds gives the full `+2.0`, and the client's claim is
never read. Before this, a joiner's claw break or placement 6.37 to 7.0 blocks away (in
the client's reach, past the server's flat cap) was refused and sent back. **This is a
deliberate fix of a pre-existing default-path (Mirror) bug**, shown red on the old code
by `test_integration/joiner_inventory.rs`
`a_joiners_reach_claw_break_counts_from_the_servers_copy_of_its_slot`; Strict:
`c3d_strict_reach_claw_break_counts_from_the_servers_copy`. Other reach checks that read
only a claim (a device interact) keep the flat cap.

### 2.6 Continuous Breaking

Holding the break button mines continuously. When one block breaks, the system immediately begins breaking the next block the crosshair is pointing at (if within reach). The break progress does **not** carry over between blocks — switching targets resets progress to zero. This prevents exploits where players wiggle between blocks to accumulate break progress.

If the player moves the crosshair off the current target and back, break progress resets. This matches Minecraft behavior and is intentional.

### 2.7 Survival vs Creative Breaking

**Survival mode**: Block breaking is progressive. The player holds the break input and a `break_progress` counter increments each tick. The target tick count is computed by `break_time_ticks(block_type, held_tool)` which uses the break time formula from section 2.1. When progress reaches the target, the block breaks. Progress resets if the player looks at a different block or releases the break input.

**Creative mode**: A targeted block breaks in one tick (instant) regardless of tool — no progressive break timer. **But** instant breaking is rate-limited by a **break cooldown** (`PlayerSlot.break_cooldown`, `BLOCK_BREAK_COOLDOWN_TICKS` = 5 ticks ≈ 0.25s ≈ 4 breaks/s). Without it, a held break button destroyed one block **every tick (~20/s)** — the tester flagged this as "breaking too fast" in creative (2026-06-07). The cooldown is armed when a creative break is committed (`arm_break_cooldown`) and ticked down every frame (`tick_break_cooldown`), exactly mirroring the placement cooldown. **Survival is exempt** — it's already paced by `break_time` (block hardness), so the cooldown only gates the otherwise-instant creative path. Mechanically: the creative branch is `else if is_creative && break_ready()`; while it's on cooldown the survival branch (now guarded by `else if !is_creative`) is also skipped, so the held button simply does nothing that tick.

This distinction must be implemented from the start. A common bug is implementing instant breaking first and forgetting to add the timer for survival mode. The `break_time_ticks()` function (in `crafting.rs`) is the source of truth for break durations.

### 2.8 Placement Cooldown

Block placement has a **6-tick (300ms) cooldown** between successive placements for normal blocks, regardless of input source. After placing a block, the next placement is blocked for 6 ticks (~3.3 placements/s). This prevents:
- Controller trigger spam (triggers report as held every tick, producing ~20 placements/second without cooldown).
- Click-spam on mouse.
- Macro/autoclicker abuse.

This was **4 ticks (200ms)** through Wave 25; the tester found held-placement too twitchy in creative (2026-06-07), so the generic block-place path (`game_loop.rs`) was raised to 6 ticks. Special placements set their own cooldowns on the same `place_cooldown` field — e.g. saplings/campfires stay at 4 ticks, beds at 16 — so this change only affects ordinary building. (Bow and slingshot shots are paced on their own game-tick cadence since C3c-2-fix: `PlayerSlot::shot_ready`, 8 ticks, 2.5 shots a second at any frame rate; they still set `place_cooldown` to 8 so the rest of the right-click chain keeps its pacing.) The cooldown applies equally to keyboard+mouse and gamepad inputs.

The 4-tick workstation cooldown (campfire, drying rack, blueprint stamp, furnace slot-clicks, etc.) is a named constant, `player_slot::PLACE_COOLDOWN_TICKS`, used at every `place_cooldown = ...` call site of that value (2026-09-06 hardening pass, replacing a repeated bare `4` literal). Decrementing happens through `PlayerSlot::tick_place_cooldown`, mirroring `tick_break_cooldown` above. **Known debt (C3c-2-fix):** `tick_place_cooldown` runs once a FRAME (the per-frame block-interaction loop), not once a game tick, so every "N ticks" above is N frames and the right-click arms it paces run faster at a higher frame rate (the bow's cadence was moved off it; eating already counts fixed ticks); both are pinned by unit tests in `player_slot.rs` (a cooldown of 4 reaches 0 after exactly 4 ticks, never underflows).

### 2.9 Blueprint Paper — paper-thin floor attachment and build capture

Blueprint Paper (`BLUEPRINT_PAPER`, id 56) is the **capture surface** for the Build
Schematics system (see `docs/foundations/2026-06-04-blueprint-face-attachment.md` for
the face-attachment design; `docs/foundations/2026-06-04-blueprint-column-capture.md`
for the capture semantics and Drafting Stamp; `docs/foundations/2026-05-27-blueprint-cyanotype.md`
for the cyanotype/develop mechanic).

**Lay.** Holding Blueprint Paper and right-clicking the **top face of a floor block**
lays a `BlueprintBlank` face attachment — paper-thin, zero physical height, zero
collision. A held Blueprint Paper **never** places a solid block-56 cube; right-clicking
any non-floor face is a no-op. The paper is purely a render-layer marking, not a world
block: builds above it sit at the correct world height (one block above the floor),
with no unwanted offset.

**Build.** Build the desired structure **directly on the paper, connected to the ground**.
The attachment does not impede movement or block placement. This is a 1:1 drawing: the
paper is the footprint, the structure you build above it is what gets captured.

**Lock-in (capture).** Use the **Drafting Stamp** (`ToolType::DraftingStamp`) — a
craftable, reusable tool (recipe v1 placeholder: Iron Ingot over Blueprint Paper; hotbar
abbreviation "Ds"; `/give drafting_stamp` works). Right-click **any block of your build**
(or the paper directly) with the Stamp: the helper `blueprint_attach::paper_tile_under`
scans straight **down the clicked column** until it finds a floor tile carrying a
`BlueprintBlank` attachment. That tile anchors the capture and `plan::capture` runs from
there. Clicking a column with no paper underneath is a no-op and shows a "no blueprint
here" feedback toast. The old empty-hand right-click trigger has been **removed**.

**Capture rule (`plan::capture_connected_volume`).** The capture algorithm seeds from
every solid block sitting directly on a paper tile (`base_y + 1`), then floods
6-connected (face neighbours) through **solid blocks only**, constrained to the columns
above the paper footprint and the height cap (`MAX_HEIGHT` = 32). **Air breaks the
flood.** The footprint/height envelope guards (`MAX_FOOTPRINT`/`MAX_HEIGHT` = 32,
`CaptureRefusal::TooLarge`) and the `EmptyVolume`/`Disconnected` refusals remain. This
rule produces the expected exclusion behaviours:

| Case | Result |
|------|--------|
| Connected build over the paper | ✅ captured |
| Cave ceiling above an air gap | ❌ excluded — the gap is the protection |
| Overhanging tree / stray disconnected block | ❌ excluded — air gap cuts the flood |
| Neighbour's wall over non-papered ground | ❌ excluded — outside the footprint |
| Open-floor gazebo/pergola (no floor blocks) | ✅ structure captured; floor cells are air → not captured |

6-connected only; diagonal-only joins are not captured (acceptable edge case — real
builds are face-connected).

**Room to capture.** Every seat needs a free slot for the Plan before confirming
a stamp or taking a wall print. If the bag is full, close the stamp dialogue,
show “Make room for the Plan first” and leave the original paper on the floor
or in hand. Free a slot and try again. A refusal creates no mark or folio entry.
On success, confirm the Plan is in the bag. The next local autosave is still to come.

Since Tier 3 S6a the licence is not shown or chosen anywhere: the capture dialog has no picker, the first-time licence screen is gone, and a new capture always carries the default licence (§16.13).

**Block state (2026-12-11).** A capture keeps each block's state with its id (a log's axis, a stair's facing and upside-down bit, a slab's half, a door's facing, hinge and open bit, a bed's way, a torch's or ladder's wall: `plan_meta::kept`; Spec 02 §8 "Block state in a Plan"), and leaves out a door's top half and a bed's head when their first cell is captured too. Every path honours it: the four turns turn each state with its cell (`plan_meta::rotate`; a door's hinge is chosen again so it swings to the turned wall); the stamp writes each cell's state and writes a door's top half or a bed's head with its first cell, at no extra cost (one door item, one door); the ghost and the guide draw each block in its own shape, turned (`plan_meta::ghost_boxes`); a guided build marks the right block standing the wrong way as wrong (`plan_meta::guide_matches`: the facing and the stair, trapdoor or door half a hand chooses, never a door's hinge or an open bit); the keep, `.axeplan` files and packets 81 and 86 carry it (protocol 119). A Plan with no state (every Plan made before) builds as before, except that a stamp now writes state 0 under every block it places rather than leaving a stale byte, and its guide matches by block alone (a hand-placed stair completes it). The placement check judges a bed's head and a door's top with the Plan's cells (clear, nobody in them, in the builder's Plot); an automated build settles a cell only when it stands as designed, so a stair a hand turned the wrong way is put right; and a Plan whose state its block cannot stand in (a facing code past the six faces, a door facing Up) is not sound (Spec 02 §8, "Fixes").
- **Creative mode** → `DevelopState::Developed` immediately (blue; usable now).
- **Survival mode** → `DevelopState::Latent { exposure_ticks: 0 }` (pale; requires
  sun-develop, see below).

The `BlueprintBlank` attachments are **consumed** on lock-in (`remove_face_attachment`);
the underlying floor blocks **survive** (the old implementation incorrectly set them to
air — fixed in the face-attachment build).

**Survival sun-develop.** To develop a Latent plan, lay the `Item::Plan` back on any
floor top face (`blueprint_attach::lay_blueprint_on_floor`). This places a
`Blueprint(Latent)` face attachment. `latent_print::tick_develop_attachments` advances
the exposure counter while the attachment is in **full daytime sky-light**; shade, a
roof, or night pauses it. At `DEVELOP_THRESHOLD_TICKS` (1800 ticks ≈ 90 s) the state
flips to `Developed` and the decal recolours pale → blueprint-blue. Peel it to recover
the finished `Item::Plan(Developed)`.

**Two-stage peel.** First mining strike on any face attachment peels it and returns the
right item: `BlueprintBlank` → `Item::Block(BLUEPRINT_PAPER)`, `Blueprint(plan)` →
`Item::Plan(plan)`. Second strike breaks the underlying floor block. Destroying a block
clears and returns all its attachments.

**One rule for every seat (C3c-3b, 2026-10-09).** Painting a wallpaper and laying blank
paper follow one shared rule (`blueprint_attach::attach_rule`): the target block is solid,
the face is bare, and blank paper goes on a Top face only. *Behaviour change:* blank paper
no longer covers a face that already carries wallpaper or a laid Blueprint (it used to
replace it, losing what was there); it does nothing instead, as on any other face. What a
broken block's attachments give back is one rule too (`take_recoverable_attachments`).

**Joiners (C3c-3b, Spec 04 §4.2f "Face attachments").** On someone else's world the
attachments are the server's. A joiner's wallpaper paint and blank-paper lay ask the server,
which applies the same rule in its world (plus reach and plot rules) and takes the block
(nothing in creative); the joiner sees the paper appear when the server's update arrives,
like everyone else. Its first-strike peel asks too: the server removes the wallpaper or
paper and gives the block back. A laid Blueprint still can't be lifted by a joiner
(C3c-3r). When a joiner breaks a block that carries attachments, the server drops each one
once as a real item at the block (a laid Blueprint as a Plan only a host can pick up), so
nobody gets a copy twice. A capture a joiner confirms spends its paper in the server's
world, so the same paper can't be captured twice, and laid Blueprints develop in the sun on
the server, so every player sees the same print turn blue.

**Persistence.** Attachments are saved as `SavedFaceBlankPaper` / `SavedFaceBlueprint`
rows (`#[serde(default)]`). Existing saves without these rows load safely.

**Block ids kept for decode compatibility.** `BLUEPRINT_PAPER` (56), `LATENT_PRINT`
(158), and `CYANOTYPE_PRINT` (172) remain defined so legacy saves that contain full-cube
versions of these blocks continue to decode. Migration to face attachments is deferred
(Phase G, no live alpha saves yet). The block-based `latent_print::tick_develop` path
also still exists for legacy cubes.

---

## 3. Inventory System

### 3.1 Inventory Layout

In 0.5.5, touch players use **Explore** from the inventory on phones and tablets.
Survival shows counts. In Creative a choice requests one item through the same
path as the keyboard explorer. Selecting a recipe pins a guide. **Fill from bag**
is a separate action. Search and Back stay visible. Back closes one layer.
The grid’s Close button follows the same crafting reservation as Escape. A
refused close keeps the grid open and its pointer free. A frozen session can
still reach Pause. In a joined quest a refused Close also leaves Pause available,
keeps the quest and any private Plan, and waits for the host’s reply.


The player inventory is an ECS component (`Inventory`) on the player entity, containing:

| Slot Group | Slot Count | Purpose |
|---|---:|---|
| Hotbar | 9 | Quick-access bar, always visible at screen bottom. |
| Main inventory | 27 (3 rows of 9) | General storage, accessible via inventory screen. |
| Armour slots | 4 | Helmet, chestplate, leggings, boots. |
| Offhand | 1 | Any item (Minecraft's second hand): a torch placed while a pickaxe is held, food eaten while a sword is held. **Built for local players and for joiners** (see §3.4); the hand lantern is built (§4.7); the shield is built (§3.4a); the spyglass looks from either hand (§3.4b). |
| Crafting input (player) | 4 (2x2 grid) | Small crafting, always available in inventory screen. |
| Crafting output | 1 | Result slot for the 2x2 grid. |

**Total player slots**: 9 + 27 + 4 + 1 + 4 + 1 = 46.

**HUD vital counts (#44)**. A compact read-out above the hotbar shows `Inventory::free_slot_count()`
(empty slots across the 36-slot main+hotbar) and `Inventory::arrow_count()` (plain + Nostrich
arrows). Survival-only (Creative-suppressed like hearts/hunger); the free-slot figure warms
green→amber→red as the inventory fills. Per-tool durability is shown as a bar overlay on the
hotbar slot. AppleSkin-style saturation overlay is deferred until the food model tracks a
saturation value.

### 3.2 Item Stacking

| Category | Max Stack Size | Examples |
|---|---:|---|
| Standard blocks | 64 | Stone, dirt, planks, ores. |
| Special items | 16 | Ender pearls equivalent, signs, banners. |
| Tools and weapons | 1 | Pickaxes, swords, bows. Each is unique (durability tracking). |
| Armour | 1 | Each piece has independent durability. |

**Stack merging**: When picking up items or moving stacks, partial stacks of the same item type merge automatically. Shift-clicking in the inventory moves the full stack to the first available slot in the other section (hotbar to main inventory, or vice versa). Double-clicking an item gathers all matching items into one stack (up to max stack size).

### 3.2.1 Inventory QoL (#45)

The 2026-06-16 QoL pass (`docs/foundations/2026-06-15-inventory-qol.md`) added the most-installed
Minecraft inventory conveniences. The **load-bearing invariant** is count conservation — no path
creates or drops items (covered by unit tests).

- **Sort** — `inventory::sort_slots(slots, locked)` is a pure function: it merges partial stacks of
  the same item (filling to `max_stack`), orders by `Item::sort_key()` = `(category, id)` with larger
  stacks first (blocks → materials → tools → armour → plans), and re-lays the result into the
  **unlocked** positions only. `Inventory::sort_region(start, end)` applies it; the player Sort button
  tidies the main region (9..36) and the container Sort button (`chest_ui::sort_chest`) tidies the
  chest.
- **Locked slots** — `Inventory::{is_locked, toggle_lock}` + a per-slot `locked: [bool; 36]` flag.
  A locked slot keeps its item + index through a sort and is skipped by quick-stack and auto-refill.
  **Alt+click** a slot toggles its lock (amber corner marker). **Persisted** (Wave 3, 2026-06-19) via
  `WorldSave.locked_slots` (player 0's `Inventory::locked_indices`, appended LAST in the bincode wire
  order; reapplied on load with `Inventory::set_locked_from`). Split-screen players' + dedicated-server
  locks aren't persisted yet (single-player is the primary case).
- **Quick-stack family** (`chest_ui`) — **Sort / Dump matching / Restock / Take all** buttons on the
  chest dialog. "Dump matching" moves every (unlocked) player stack whose item the chest already
  holds; "Restock" pulls back kinds the player already carries; "Take all" empties the chest into the
  bag. All re-insert only the genuinely-unplaced remainder (no dupes).
- **Trash** (#28) — a Trash button in the inventory screen destroys the stack currently held on the
  cursor (`WindowClick::Trash`). It only ever bins the held item — you must pick something up
  first, so it can't nuke an inventory by accident.
- **Auto-refill** (`Inventory::auto_refill`, default on) — when a hotbar **stackable** is exhausted by
  placing, the next matching stack is pulled from the bag (main region first), skipping locked
  sources. Tools never stack, so they aren't auto-refilled. Setting toggle in the graphics/device
  settings panel.
- **Scroll-wheel transfer** (Wave 3, 2026-06-19) — with a container open, scroll over a slot to
  transfer between the two inventories: a chest slot scrolls items **out** to the bag, an inventory
  slot scrolls them **into** the chest (shift = whole stack). Capped at one move per frame so a flick
  never dumps a stack; `chest_ui::{withdraw_chest_slot, deposit_to_chest}` keep the count conserved.
- **Cursor-drag paint** (2026-06-19) — Mouse-Tweaks parity in `craft_ui`: **RMB-drag** across slots
  deposits one carried item into each (grid + inventory); **LMB-drag** gathers matching items into the
  cursor. Count-conserving (the cursor is the only buffer); each slot painted once per gesture via a
  visited set; `click_and_drag` sense so a drag-paint never also fires a single-slot click. Feel =
  playtest-tuned.

### 3.3 Item Data Model

Each item stack is represented as:

```rust
struct ItemStack {
    item_id: ItemId,        // Registry ID (namespaced: "genesis:stone")
    count: u8,              // 1-64 (or item-specific max)
    durability: Option<u16>, // Only for tools/armour
    metadata: ItemMetadata,  // NBT-like data (enchantments, custom name, etc.)
}
```

`ItemMetadata` is a key-value store (similar to Minecraft's NBT). It supports nested structures for complex items (written books, maps, etc.). The metadata is opaque to the inventory system itself — item behaviours are handled by the item's registered handler.

### 3.4 ECS Integration

The `Inventory` component lives on the player entity:

```rust
#[derive(Component)]
struct Inventory {
    hotbar: [Option<ItemStack>; 9],
    main: [Option<ItemStack>; 27],
    armour: [Option<ItemStack>; 4],          // BUILT elsewhere — as-built it lives on PlayerSlot.armour_slots (see below), not in Inventory
    offhand: Option<ItemStack>,              // BUILT elsewhere — as-built it lives on PlayerSlot.offhand (see below), not in Inventory
    crafting_input: [Option<ItemStack>; 4],  // 2x2 — DEFERRED — handled via separate crafting-table UI today
    crafting_output: Option<ItemStack>,      // DEFERRED — see above
    selected_slot: u8,  // 0-8, active hotbar slot
}
```

**Current ship state (as of Wave 25):** the engine implements the **hotbar + main = 36 slots** flat (`game/engine/src/inventory.rs:11`). The `armour`, `offhand`, and `crafting_*` fields above are spec'd for the destination shape but not yet wired — armour is **built** but stored as `PlayerSlot.armour_slots: [Option<ArmourItem>; 4]` (equip UI in `craft_ui.rs`, HUD readout, damage reduction, saved), not inside `Inventory`; the **off-hand is built for local players** (below), stored as `PlayerSlot.offhand: Option<ItemStack>` beside the armour; crafting-input/output land when their respective UI surfaces do.

**The off-hand (as built, local players; 2026-11-13).** `PlayerSlot.offhand` holds one stack of any item (not slot 36 of `Inventory`: the 36-slot window rule, the server's shadow and the joiner save are untouched). It is saved as the appended `WorldSave.player_offhands` (field 63, Spec 02) and goes into the grave on an ordinary death with the bag (changed 2026-11-15: a tester died with a shield in the off-hand and expected it to drop like everything else). **Held things drop, worn things stay:** the bag and the off-hand item are held, armour is worn and stays on the body, as do a joiner's cursor stack and craft grid. `keep_inventory` and a death in a lively Hamlet or above keep the bag and off-hand, and Creative buries nothing. The grave holds the off-hand as one extra slot (`GRAVE_SLOTS` 37: indices 0-35 the bag, `GRAVE_OFFHAND_SLOT` 36 the off-hand; `death::bury` is the one rule both death sites use); a grave is saved as a `Vec`, so there is no save or protocol change, and a 36-slot grave from before still loads and reclaims. Reclaiming a grave on the local path puts the off-hand item back in the off-hand when it is empty, else into the bag by the usual rule; with no safe grave cell it scatters with the rest. A joiner's reclaim is a bag grant (`InventoryGrant` has no hand), so its off-hand item comes back into the bag, and a joiner's Plan in the off-hand stays with it (the keep-Plans rule).
- **Which hand a right-click uses** (`hands::use_hand`, Minecraft's rule): the main hand (the selected hotbar slot) first; only when its item has no use for what is aimed at does the off-hand item's use run. `hands::item_has_use` answers "does this item do anything for THIS target" (place a block against a block, eat food when hungry or hurt, fire a bow or slingshot with ammo, a Lead, buckets, the food or taming item of the mob aimed at...), and for every tool or material whose arm is target-specific it asks the arm's own predicate (`tool_uses.rs`, one function per tool, called by the arm in `game_loop` and by `item_has_use`, so they cannot drift): a hoe tills only the top face of dirt or grass where the play mode can edit (`hoe_tills`), an Eraser lifts Blueprint Paper (`eraser_erases`), shears cut a sheep (`shears_cut`; a hive keeps the click through `block_takes_held_item`), flint and steel lights an unlit campfire (`flint_lights`), salt, bone meal and fertiliser work on their blocks (`salt_paths`, `bonemeal_grows`, `fertiliser_grows`), a reed goes on the top of dirt, grass or sand (`reed_plants`) and a seed on tilled soil (`seeds_sown`); the Drafting Stamp and a fishing rod answer every click (`stamp_captures`, `rod_answers`). The target carries the face clicked, whether edits are blocked, whether sneak is held and the mob under the crosshair with the state its actions need (`UseTarget.face`, `.edit_blocked`, `.sneak`, `.mob_facts`: `mob_uses::MobFacts`, the species, whether it can breed, whether its milk or wool is ready, whether it is tethered, tamed, and tamed by you). A hoe, shovel, shears, flint and steel, eraser, salt or bone meal aimed at stone therefore has no use and the off-hand item gets the click (a torch is placed); a hoe on the top of grass still tills. What a predicate cannot see stays the arm's own refusal (the Commons rule's toast, papyrus's water check, a full bag). `hands::hand_with_use(main, off, target) -> Option<Hand>` is the decision (which hand, if either, has a use); `use_hand` defaults it to the main hand and `hands::either_hand_has_use` asks whether any does. What a hand does to a MOB is one predicate per action in `mob_uses.rs`, shared the same way by the chain's arms (`local_mob_click::plan_right_click`, `mob_interact::feed`, `lead_attach`, `tame_companion`, the villager arm) and the joiner's mirror (`remote_mobs::MirrorTarget::right_click_action`): a Lead on a passive mob (`lead_attaches`), breeding food for an adult that can breed (`feeds`; the horse family only while sneaking), a bucket on a cow whose milk is ready (`milks`), shears on a sheep whose wool is ready (`shears`), taming food for an untamed mob (`tames_with`: a bone for a wolf, berries for a Nostrich, a companion's food), and three that read no item: a steed is mounted, a villager trades, a tethered mob has its Lead taken off by any item but a Lead, plus an EMPTY main hand's command to your own tamed pet (`commands_pet`). **One hand's whole mob action is worked out at once, in the chain's own order** (`mob_uses::hand_mob_use(item, facts, sneak) -> MobUse`: a Lead on a passive mob, breeding food, a bucket or shears, taming food, riding, a Lead taken off, a trade, an empty hand's pet command), and a bucket on a cow that is not ready, or shears on a sheep still growing wool, answers `Refused`, which ends THAT hand's mob arms exactly as `local_mob_click::MobArm::Refused` does in the chain (so shears main, wool growing, shield off, on a tethered sheep: the main hand has nothing, and the Lead comes off through the off-hand). `hands::pick` asks the main hand first (its whole mob action, then its non-mob uses) and only if it has nothing the off-hand, so wheat main and a Lead off on a free horse mounts from the main hand and the Lead is not spent; an empty off-hand never takes a click. A bucket's non-mob use survives a mob under the crosshair: `UseTarget.bucket_fills` says the empty bucket's fluid ray (`GameState::bucket_fill_target`, the ray `try_bucket_fill` fills from) reaches a source the play mode lets it fill, and a rubber log is tapped, so a fish under the crosshair or a cow just milked does not hand the click to a shield. A hostile mob, or a mob that nothing held does anything to, is not a use for any item: a plain material is no longer "for" a mob just because one is aimed at. A pickaxe, sword, axe, shovel (the chain has no shovel path), armour or a plain material has no use, so a torch in the off-hand is placed while a pickaxe is held, and food in the main hand is eaten from the main hand. The chain reads the chosen hand's item through one accessor, `PlayerSlot::held_for_use(hand)`, and takes from it with `consume_one_material_for`, `take_one_for`, `take_block_for`, `take_placeable_for`, `try_eat_for` and `use_tool_for` (the same one-cell rules as the hotbar's, `inventory.rs`). The off-hand never auto-refills from the bag. In Creative a placement does not spend the off-hand item, as it does not spend the main hand's.
- **Swap:** **F** (`PlayerIntent.swap_hands`, edge, shares the key with the skin painter's Fill tool, which owns it during a paint session) or a tap on the off-hand box (touch) swaps the selected hotbar slot's stack with the off-hand.
- **UI.** The off-hand box sits left of the hotbar by default, right with left-handed touch controls. Drawing and tapping use `TouchLayout::offhand`. In the inventory its slot stays beside the boots, with a faint shield outline when empty. The usual slot rules apply (`hands::click_offhand`).
- **Joiners (v101, protocol 101; 2026-11-13).** A joined client has the off-hand: the HUD box, the inventory slot and **F** work on a joined client. Right-click uses the main hand first, then the off-hand, by the same `hands::use_hand` rule, and the use packets carry the hand (`ItemAction`, `EntityInteract`, a placement's `EditHand` and a use tag's `hand`, Spec 04 v101). The authority is the server's possession shadow, which holds an off-hand copy (`ServerPlayer.offhand`): a placement, an eat, a feed, a cast or a tool's wear made with the off-hand is taken from, and worn in, that copy, with the same log-only check and the same believed-units and believed-ammo bounds as the main hand (never looser: a take the shadow can't cover is counted and, past the bound, refused). F and the slot click are window clicks (`WindowClick::SwapHands { slot }` and `WindowClick::Offhand { right }`), mirrored on the server's copy by the client's own rule and digested with the window. A bow or slingshot takes its ammo from the off-hand first, on both copies (a Strict seat's shot too, since the off-hand review). A chest in the off-hand never takes a click aimed at a mob, in local play or joined: a steed's pack goes on from the main hand (`hands::use_hand`; a joiner's pack request names the hotbar slot). A world handover carries each participant's off-hand in its own seed (Spec 04 v101). The off-hand is saved in the joiner's sidecar (v6; an older sidecar loads with it empty) and comes back in the join sync. The avatar wire carries the held item's tool type and the off-hand item (presentation only, for drawing the left hand and, later, a carried light). **Strict seats (BRIDGE):** a Strict seat's typed actions carry no hand yet, so its client keeps the main hand, the F swap and the slot click still work as window clicks, and the server closes the action session if a Strict seat claims an off-hand use instead of believing it (`// BRIDGE: off-hand use for Strict seats — replace when Strict seats get the off-hand use path`).
- **Not done:** shift-click and drag-paint into the slot (the window rule's `WindowClick`/`WindowSlot` are wire data; the player window has no shift-click quick-move at all, armour included), and a remote player's off-hand swing is not on the wire (their left hand holds still). The left hand is drawn (Spec 03 §5.10), the lantern is built (§4.7) and the shield is built (§3.4a). The off-hand is a separate field, so the inventory stays 36 slots.

#### 3.4a The Shield (off-hand plan slice 5, 2026-11-13)

**The item.** `ToolType::Shield`, appended last in the tool enum (saves store the variant index) and at wire tool byte 12 (the table is append-only). One tier (`ToolMaterial::Wood` by convention, like the Slingshot), **336 durability** (`crafting::SHIELD_DURABILITY`), worn and broken by the ordinary tool path (`Inventory::use_tool_at`, gone at 0). No save revision moves: layout revision 9 and footer 72 already cover it. `/give shield` and the creative explorer list it.

**The recipe.** At the workbench, Minecraft's Y: planks, an iron ingot, planks over a row of three planks over a single plank under the middle (any plank species; `crafting::match_recipe`'s 3x3 arm, so the 2x2 player grid cannot make it). It has a card in `crafting_catalogue` (Combat, workbench, with a usage line).

**Raising.** Hold the use button (right-click; on touch, hold the Place button, `PlayerIntent::use_held`) with a shield in either hand **when the click has no other use**. One decision, `hands::seat_shield_raises(strict, main, off, target)` (`hands::shield_raises` is its unrestricted reading; a Strict seat's is below), which is the last claimant of the click's order (`hands::pick`): the block that takes whatever is held, then each hand in turn, the main hand's WHOLE action first (the mob chain in its own order, `mob_uses::hand_mob_use`, then its other uses) and, only if it has nothing, the off-hand's, and only then a shield, the main hand's first. So **the target's own use wins**: a door, a chest or any block with a right-click use of its own (`hands::block_has_use`) toggles or opens and the shield stays down; **the OTHER hand's real use wins whichever hand holds the shield** (a shield in the main hand and torches in the off-hand aimed at stone place the torch; aimed at the air the shield raises; the same for food when hungry, a hoe on grass, a bow with arrows); and a mob wins **only when a hand really does something to it** (`mob_uses`, §3.4): feeding it its food, taming it, a Lead, a bucket on a ready cow, shears on a ready sheep, riding or saddling a steed, a villager's trade, a Lead taken off a tethered mob, an empty hand's command to your own pet. **A hostile mob (the brigand, the marauder, the berserker), or a mob that nothing held does anything to, never takes the click: the shield raises at the enemy in front of you.** A shield alone in the main hand has no use at a door, and `use_hand` falling back to the main hand is not a use. The target is asked **when the press starts**; **once raised the shield stays raised while the button is held, whatever comes under the crosshair** (`hands::shield_press`, a pure function over the seat's `hands::Press`). **A press is classified once**: the outcome of the press frame, a decision to keep the shield DOWN included (a cow fed on the press frame is in love on the next, and the wheat no longer claims it, but the button is still held: the shield stays down), is kept in `GameState::shield_press` until the button is released and nothing re-asks the target while it stays held; the next press asks again. **A press also ends wherever the frame path cannot see its button** (review 5, should-fix 2): every press ends while the game is paused, and a seat's press ends on any frame it is not holding use in play (the button up or the cursor free, dead, seated, a panel over its view, `GameState::seat_modal_open`, the same per-seat gate the tick's `menu_open` reads, which covers a pad seat whose cursor never frees; a seat with no frame intent while a handover holds play; a fresh press of the mouse button). `GameState::use_press_ends` asks this before the frame path's dead and seated skips, and `end_use_press` clears the classification, the raised latch and the off-hand swing together, so a release behind the pause menu, a panel or the death screen is never lost: the next press asks the target again (a cow fed with the shield down, then paused, released and pressed again, raises on Resume). A held-on shield takes the whole click: the use chain does not run on whatever is under the crosshair now (the press frame's chain ran once, and nothing in it used the click), and releasing lowers it, so the next press asks the target again. A shield swapped out of both hands mid-hold, or a menu opened, drops it. The frame path latches the result (`GameState::local_guard`), the tick turns it into `PlayerIntent::guarding` and counts the raise (`PlayerSlot::shield_ticks`, `shield::next_raised_ticks`). The click is never swallowed (a shield has no arm that takes it), and raising is not a use swing: the swing arming skips it. While raised the body walks at **sneak speed and does not sprint** (`physics.rs`: `guarding` picks `SNEAK_SPEED` over sprint and the sprint-jump boost), with none of sneak's ledge protection, ladder descent or crouch pose. The cap holds on every movement path, as the spyglass look's does (§3.4b; pt1124 review 4 item 6): on the ground; **on a ladder** across at sneak speed, the climb (jump up, sneak down, cling) unchanged; **swimming** with no swim sprint (the plain 2.5 swim), up and down unchanged; in **Creative flight** across at sneak speed with no sprint, rising and sinking at flight speed (`FLY_SPEED`). `Player::tick` is shared, so a joiner's server body moves the same. Until this fix (found by review 4, open in 0.3.1 and 0.2.43) a raised shield capped only the grounded path and moved at full speed on a ladder, swimming and in Creative flight; it is **fixed in 0.3.1's successor on the Tier 3 branch**. A queued input's guard survives the authority checkpoint (bit 12 of the input's existing `u16` flag mask, `authority_checkpoint/players.rs`, the next bit after the spyglass look's bit 11; the layout is unchanged and an old checkpoint's inputs read as no guard), so a handover restores a queued guarded input guarded. No protocol or save change. The shield becomes effective on the **5th consecutive raised tick** (0.25 s; `shield::RAISE_TICKS`); the viewmodel eases the pose in over those five ticks. **No attacking or mining while raised** (as in Minecraft): while the shield is up a left click does nothing, a break in progress stops (its progress resets) and the swing is not armed (`GameState::shield_hold`, resolved in the frame path before the attack and mining step; it only reads the press, the click path commits it). It is a client gate, local and joined; the server enforces nothing for it this release (there is no PvP, and a modified client gains only mob-damage cover while it mines).

**Blocking (`shield.rs`, one pure rule).** `shield::blocks(attacker_pos, victim_pos, look, raised_for_ticks)`: the shield is effective and the attacker is within **90 degrees of the victim's horizontal look** (the front half, exactly 90 excluded; height is ignored, an attacker straight above or below has no direction). The local player (`PlayerSlot::shield_guard`), a joiner's server body (`ServerPlayer::shield_guard`) and a lent world's host slot all build a `Guard` and ask it. A blocked hit does **no damage and no knockback**, starts no i-frame window and is not "landed" (no armour wear, no revenge, no kill credit). A mob pressing its attack does not push the body either: it stops at the body's box (§9 Mob AI, "Chase"; playtest 2026-11-24). The shield loses **`1 + floor(damage)`** durability (`shield::wear_for`; the damage is the hit before armour, after the difficulty scale: hostile melee 3 on Normal, a keg's blast after falloff) and a clack sounds (the block-place sound, reused). The guarding hand is the main hand's shield, else the off-hand's (`shield::guard_hand`).

**Effective durability.** Whether a body can block is read from the shield's EFFECTIVE durability, never the raw one: the durability a block already owes comes off first. A `Guard` carries the guarding `hand` and that `durability`; `PlayerCombat::shield_blocks` refuses a block once the pass's own tally (`BlockTally::wear`) has used it up, and a shield with none effective blocks nothing, inside the old block window or after it. A local body wears at once, so its raw window is its effective one between hit passes. A joiner's server copy reads it from the window with its owed wear folded in (`ServerPlayer::effective_shield`: when ANY event is waiting (a wear, but also an item frame's `Take` of its only shield, a move or a drop), the window with every waiting event folded in, then this tick's blocks that are not queued yet, `ServerPlayer::shield_owed`; the raw shortcut is only for an empty queue), so a modified client that keeps `shield_raised` set and withholds the acknowledgement gets no protection from a shield owed broken, on a Mirror seat or a Strict one (up to 200 ticks of withholding were open before).

**Tick order.** One raise state per tick. The raise latch and count are updated once per logical tick, before the first damage phase a shield can block (`GameServer::run_shield_phase`: a lent world runs it from its clock phase, ahead of the host's early machine blasts; an owned or dedicated world from `GameServer::tick`, right after the clock phase; a second call in the tick does nothing). Early machine blasts, species hits and hostile melee all read the same count, and a release (the flag down) is in force for all of them: the fifth raised tick blocks a sting, a bite and a blast alike, and the tick after a release none of them. (Lent host, two documented one-tick effects: its inputs are drained inside the server tick, after the early beat, so **a raise may count one tick late**, and **an early blast may still see the previous tick's raise**. A release is not late: `ServerPlayer::shield_guard` also requires the CURRENT latch, so a release already processed lowers the shield for every damage phase that runs after it, a species hit and a hostile melee hit included, though the tick's count was taken before it. The lent host's input drain is not reordered.) A block's wear is queued before the deaths settle (`HostedServer::queue_joiner_shield_wear`, ahead of `handle_joiner_deaths`), so a joiner who dies in the blocking tick has the wear in the window its grave is made from: a shield owed broken is not carried into the grave intact. The same wear is queued for a seat that LEAVES in the inbound pass after its blocking tick (a lent host's early blast, then the disconnect, before the end-of-tick queue): `settle_leaving_life` queues every seat's owed wear before it settles deaths, and `release_slot` queues the leaving seat's before capturing its pending record (Spec 02 §8.2.1), so neither a grave nor a surviving signed joiner's saved record carries the broken shield intact.

- **Hostile melee has no attack cooldown** (only the victim's i-frame window limits it), so a mob standing in front would wear the shield every tick. A wearing block therefore opens a **block window** the length of the i-frame window (10 ticks, `PlayerCombat::shield_window`): a front hit inside it is still blocked, for free and silently. One mob in front costs one wear and one clack per half second.
- **What it covers:** hostile melee (`combat::land_hostile_contacts`), species hits (bee sting, goat charge, shark bite: `SimEvent::Hit` now carries `from`, the attacker's position; `PlayerSlot::take_hit_from`, `GameServer::land_hit_on_joiner`) and blasts whose centre is in the front half (`explosion::apply_player_blast_damage` takes the blast's cell; `apply_joiner_blast_damage` already had it).
- **What it does not cover:** lava, fire, falling, drowning, starvation and poison (no attacker, never asked); the Nostrich's kick-back (the player's own swing, passed no position). No mob disables a shield.
- **Projectiles and player melee.** The brief's "projectiles that hit a player from the front half" and "player melee, if those damage paths exist": they do not. `entity::tick_projectiles` hits blocks and mobs only (never a player) and attacks hit mob entities, not players, so there is nothing to hook; `shield::blocks` takes any attacker position, so a future projectile or PvP path uses the same rule unchanged.
- **Joiners (Spec 04 v101).** The joiner's input carries `shield_raised`; the **server** counts the raise itself, honours the flag **only while its copy of that joiner's inventory effectively holds a shield** (the wear already owed taken off; otherwise the joiner is unprotected and it is logged once), lands the hits through the rule and sends the wear back as a numbered window event (`ShieldWorn`, applied to the server's copy and the client's in the client's order, like `ArmourWorn`). The wear names the shield that blocked by its **hand and the durability it had** (a swing's wear names its tool the same way) and both copies find that shield wherever it is when the event lands (`shield::wear_blocking`, on the hand-aware resolution a swing's wear uses, `joiner_actions::where_now_hand`): the shield with exactly that durability first, searched across EVERY eligible place (the named hand's place, the other hand's, then the whole inventory), then by kind. F, or any window move, between the block and the `ShieldWorn` therefore wears the blocking shield wherever it went, and not the sword or the spare shield that took its place. Shields of EQUAL durability are interchangeable: the first found pays, both copies find the same one (one rule), and no lineage is tracked for it.
- **Joined facts (review 4).** A joiner routes by the server's facts, not by guesses. `EntityUpdate` gained an appended `flags2` byte (protocol 101, before any build, no version bump; `protocol::entity_flags2`): `BREED_BLOCKED` (1) on an adult in love or on its breeding cooldown (`breeding::InLove`, `BreedCooldown`; a baby has `entity_flags::BABY`), and `OWN_PET` (2), which is per recipient: `ClientInterest::events_for` sets it in the updates sent to the client whose verified npub is the mob's pet owner (`tameable::pet_owner_of`), never in the shared update or anyone else's copy. `MirrorTarget::can_breed()` (not a baby, not blocked) feeds both `facts()` and the feed request, and `own_pet` feeds the pet command, so a joiner holding wheat and a shield facing a cow in love sends no feed request and raises, and an empty main hand facing someone else's tamed wolf sends no command and the shield raises.
- **Strict seats:** the shield works on them as on a Mirror seat (the wear is a numbered window event the Strict staging passes like armour wear); a Strict seat's raise has no typed action, it is the input flag. Raise selection and execution agree on what a Strict seat can do (`hands::seat_shield_raises(strict, main, off, target)`, `hands::pick` with the off-hand's actions switched off): its main-hand bridge means no off-hand action ever runs there, a shield's own Lead removal included, so only the main hand's actions are asked when choosing a raise, and a shield in either hand is a raise candidate. Shield main, torch off, clicking stone: the shield raises, nothing tries to place the torch. Shears main (the wool growing) and a shield off on a tethered sheep: the shears refuse and the shield raises, where a Mirror seat takes the Lead off with its off-hand (review 5, should-fix 1: the click used to do nothing, the raise declined for a Lead removal the seat cannot run). A shield MAIN on that sheep takes the Lead off, which the main hand runs on a Strict seat too.

#### 3.4b The Spyglass (pt1124, 0.3.1)

**The item.** `ToolType::Spyglass`, appended after the Shield (saves store the variant index; no save-layout change) at wire tool byte 13 (main protocol 103, 107 since the Tier 3 merge). One tier (`ToolMaterial::Wood` by convention), stacks to 1, and **never wears**: `Tool::use_tool` leaves it alone, so mining or hitting with one costs nothing on any copy (`SPYGLASS_DURABILITY` = 1 only gives it a value to serialise; no durability bar shows). `/give spyglass` (alias `telescope`) and the Creative item search have it.

**The recipe.** At the workbench, a vertical column: glass on top of two copper ingots (`[GLASS, CopperIngot, CopperIngot]`, the 1-wide 3-tall arm of `crafting::match_recipe`, any column; a 3-tall column does not fit the 2x2 player grid). Yields 1. The recipe book has its card (Tools).

**Looking through it (`spyglass.rs`).** Two triggers, one look:
- **Hold the use button** (right-click; touch: hold Place) with a spyglass in a hand **by the shield's rule exactly** (§3.4a): it is the click's last claimant, so a real use of either hand, a block with a use of its own (a chest, a door, a workbench) or a mob a hand works on wins; the off-hand's spyglass looks only when the main hand has no use. One rule picks what a raise lifts, `hands::raised_item`: the main hand's shield or spyglass first, else the off-hand's. So a spyglass main with a shield off **looks** (the shield does not guard), and a shield main with a spyglass off raises the shield. The press is classified when it starts (`hands::shield_press`) and kept until release.
- **Hold the Zoom key** (C) or the touch Zoom button with a spyglass in **either** hand. The press is classified when it goes down: C pressed with no spyglass does nothing until it is pressed again. A Zoom-key look blocks the use button (nothing is placed).

While looking (`PlayerSlot::sighting`, set each frame by `GameState::frame_spyglass_look` from the pure `spyglass::look_frame`):
- the view zooms to the Zoom FOV setting (`Camera::set_zoom`, the existing 15-45 degree range and the existing mouse sensitivity) in first person, behind a round lens (Spec 03 §5.10b), and the first-person hand hides;
- the body walks at **sneak speed with no sprint** (`PlayerIntent::sighting`, like a raised shield's `guarding`, with none of sneak's ledge guard, ladder descent or crouch), on every movement path (review 4 item 6): on the ground; **on a ladder** across at sneak speed, the climb (jump up, sneak down, cling) unchanged; **swimming** with no swim sprint (the plain 2.5 swim), up and down unchanged; in **Creative flight** across at sneak speed with no sprint, rising and sinking at flight speed (`FLY_SPEED`). `Player::tick` is shared, so a joiner's server body moves the same (the raised shield's guard is capped the same way since the fix noted in §3.4a, review 4 item 6, fixed in 0.3.1's successor on the Tier 3 branch);
- nothing is mined, attacked or placed (the frame path's gates and the tick's).

**What ends it.** Letting go ends it at once. So do opening any screen (the inventory, a container, chat, the map...), the cursor freed, death, a seat, and the pause (`end_spyglass_look`; a trigger still held when play comes back is a new press), and a **hotbar slot change** or **the hand swap (F)**: `look_frame` keeps the slot the look began at and ends the look when it changes or F swaps, and the trigger then stays down until it is let go (a use press is kept at `Press::Decided { raised: false }`). **Both triggers held through it** (review 4 item 8): each is kept down until it is let go. `LookFrame::use_held` is the use button as physically held, read before a Zoom-key look masks it, so a right-click held under a C look is kept at `Decided { raised: false }` too and is never taken as a fresh raise when F or a slot change ends the look; C is kept down by its own press. A trigger let go and pressed again is a new press of its own. **A use-button look needs a spyglass in a hand in the current frame** (review 4 item 9: `looking = key || (raised && spyglass_in_hand)`), so a Q-drop of the last spyglass ends the lens that frame, not the next. **F5 while looking** re-derives the zoom right after the perspective changes (`PlayerSlot::cycle_camera`, `apply_spyglass_zoom`; review 4 item 10), so no frame draws third person at the spyglass's FOV or the lens at the normal FOV.

**Joiners.** `InputPacket.spyglass_raised` (v103) carries the look: the server builds the queued input's intent with it (`PlayerIntent::from_input_packet`), so a joiner's server body walks at sneak speed as its client predicted. A queued input's look survives the authority checkpoint (bit 11 of the input's existing `u16` flag mask, `authority_checkpoint/players.rs`; the layout is unchanged and an old checkpoint's inputs read as no look; review 4 item 7; the shield's guard took bit 12 beside it, §3.4a). **The server takes ONE raised pose** (`ServerPlayer::raised_pose`, review 4 item 4): the two latches (`shield_latch`, `sighting_latch`) are claims, each checked against the server's copy of the hands, effectively (waiting window events and owed shield wear applied): a look needs a spyglass in the selected slot or the off-hand, a guard a shield there. Both claims valid: the client's rule decides (`hands::raised_item`, the main hand's first). The protection (`shield_guard`), the raise count (`tick_shield`) and the relayed pose (`collect_player_state`: `player_flags::SIGHTING` or `GUARDING`, never both) all read it, so an empty-handed claim is never relayed and a shield under a look never protects. A local slot's client resolved its own pose (a look takes the place of a guard) and its latches are taken as they are. The zoom and the lens are client presentation only; the look never protects.

**Known gaps.**
- **Downgrade (review 4 item 2).** A world saved with a spyglass in it cannot be read by 0.2.42, nor by the Tier 3 build 0.3.0 (which predates the spyglass): the tool's variant index is past their enum. Those builds fall back to an older save of the world and set the newer one aside as damaged; its bytes are kept, so play resumes from older progress until a build with the spyglass opens it. No save-revision bump: that is the precedent the shield set, and Tier 3's 0.3.1 carries the spyglass.
- **A joiner's Q-drop of a spyglass (review 4 item 3)** falls under the existing believed-units bound for drops (Spec 04, Q-drop): within it a modified client can drop a spyglass its server copy does not hold, and past it an honest client whose copy is short gets no correction. Part of the C3 possession-check debt.
- **The look gates nothing on the server (review 4 item 5).** The server does not consult the look when it takes a joiner's block edits or attacks, so a modified client can still mine or attack while its peers see it sighting. Part of the C3 possession-check debt (action validation).

The inventory system is a dedicated ECS system that:
- Processes `InventoryAction` events (move, swap, drop, pick up).
- Validates all actions server-side.
- Sends delta updates to the client (only changed slots, not the full inventory).

### 3.5 Inventory Synchronisation

> **Current local delivery (2026-10-13, protocol 89, `c280f41f`; no push).** Mirror remains the default, with server-mirrored windows and join/death `InventorySync` (v86–88). Strict is **PARTIAL / PARKED**, internally selectable only; supported typed admission is documented in Spec 04 `Action`, including runs 23–25's entity interactions, eating, devices, creative gives, Q-drop and sleep. Remaining unsupported mutations fail closed before their effects. Canonical recovery installation, durable-body release and exact suffix replay remain pending; the operator flag remains unexposed and there is no default flip. The C1 and dated run notes below record earlier stages, including limitations later superseded in Spec 04.

> **As built (C1, 2026-10-07).** None of the design below exists yet: there is no join-time inventory send, `SlotUpdate` or resync. A joined client's inventory is its own; the server learns only the changes it decides itself and grants them by `InventoryGrant` (pickups, the joiner's break drops, interaction products), and keeps a drifting **shadow** of each joiner's inventory from those plus the consumes it accepts (plain placements, interaction outcomes), with a log-only possession check on placements. **Strict (C3d run 6, opt-in, unexposed):** a typed placement is refused unless the server's copy holds the block in the hotbar slot it was made with, and a typed break yields at the tier of the tool the server's copy holds there, never the one the client names (Spec 04 `Action`). Since C2b (v74) the shadow also mirrors a joiner's crafting and Q-drops (the C2b-fix grants the client the whole stack whatever the shadow holds); since C3a-2a (v75) it mirrors the whole window click for click, and since C3a-fix-1 (v76) the server's own changes to it (grants, owed takes, armour and weapon wear) apply in the client's order, and what doesn't fit the client's inventory comes back as a real ground item (`GrantUnfit`). What is server-computed and what is still client-trusted: Spec 04 §4.2e.

- On join, the server sends the full inventory state to the client.
- During gameplay, only **delta updates** are sent: `SlotUpdate { slot_id, new_contents }`.
- The client predicts inventory changes (e.g., placing a block decrements the count) and applies them locally. Server confirmations reconcile.
- If the server and client inventory diverge (detected via sequence numbers on inventory actions), the server sends a full inventory resync.

### 3.6 Drag-and-Drop UI

The inventory UI supports standard drag-and-drop interactions:

- **Left-click**: Pick up full stack / place full stack.
- **Right-click**: Pick up half stack (rounded up) / place one item.
- **Shift-click**: Move full stack to the other inventory section (hotbar <-> main).
- **Number keys (1-9)**: Swap hovered item with the corresponding hotbar slot.
- **Q key**: Drop one item — from the cursor-held stack when the inventory UI is open, or from the active hotbar slot during gameplay. The dropped stack spawns as an `ItemEntity` in front of the player's eye with a small forward + upward velocity. Tools and other unstackable items drop the whole stack regardless. (Implemented via `Inventory::take_one_from_hotbar` + `entity::q_drop_launch` + `entity::spawn_thrown_item`; Q is the Drop action's default binding, wired through `InputState::press_action` (§1.9) and surfaced through `PlayerIntent.drop_item`.) *(As built: only the hotbar drop exists — the panel ignores Q while open. Q is edge-triggered, one drop per press. A joiner's drop is spawned by the server as a real item, at most one every `DROP_INTERVAL_TICKS` = 4, C2b — §6.4.1, Spec 04 §4.2f.)* World drops and hand swaps pause while that seat has a modal window open.

  **Pickup delay**: A Q-dropped item has `ITEM_DROP_PICKUP_DELAY_TICKS = 30` (1.5 s @ 20 TPS) before its dropper can pick it up again, so the player can't instantly hoover their own throw. The `ItemEntity.dropper` field carries the dropper's player index and is honoured per-player by `tick_item_pickups` — **other players bypass the delay and pick it up immediately**. Natural drops (mining, mob death) use `dropper = None` + the shorter `ITEM_PICKUP_DELAY_TICKS = 10` (0.5 s), which blocks every player during the window. The slice signature is `&mut [(real_player_index, position, &mut Inventory)]` so the real index — not the alive-player slot — is what gets matched against `dropper`.
- **Ctrl+Q**: Drop the entire held stack. (Not yet implemented.)

**Inventory-open input gate**: while a player's crafting/inventory UI is open, their gameplay intent (movement, look, jump, break, place, drop, flight toggle) is zeroed in `game_loop` before physics ticks. Without this gate, WASD reads `keys_held` unconditionally and the world visible through the 82%-opaque overlay scrolls behind the panel — a held movement key can walk the player off a cliff or into water while they're menu-clicking. `toggle_inventory`, `pause`, and `toggle_debug` are deliberately preserved so E, Esc, and F3 still work to close the panel / pause / toggle debug.

**Rendering pitfalls (egui 0.31)** — guard against two layout traps that have caused the crafting UI to disappear entirely:

1. **Full-screen overlay must use `ctx.layer_painter`, not `Area + ui.painter()`.** An `egui::Area` with no widgets has zero layout size; `ui.painter()` is clipped to that zero rect, so painting a 1280×720 `rect_filled` produces no pixels. The current implementation paints the overlay via `ctx.layer_painter(LayerId::new(Order::Background, ...))` which is unclipped.

2. **Pin Area widths with both `set_min_width` AND `set_max_width`.** `set_min_width` alone is a *post-layout* constraint — it only affects the Area's reported size after children finish rendering. While children are laying out, `ui.available_width()` still returns the parent Area's *current* (essentially zero) width, so `(ui.available_width() - 300.0) / 2.0` is a large negative space and `horizontal` children collapse onto one another. Result: the entire panel renders into a zero-pixel column and is invisible. Use `ui.set_min_width(W); ui.set_max_width(W);` together so children layout against the final width on the first pass.

3. **Cursor-following decorations must use `ctx.layer_painter`, never an `Area`.** The cursor-held item icon is drawn at the pointer position and *moves with* every click. If it's a `egui::Area` it claims hit-test space even with `interactable(false)`, which silently swallows the next click instead of letting it reach the destination slot — pick-up works, place-down does nothing. Paint directly via `ctx.layer_painter(LayerId::new(Order::Tooltip, ...))` so there's no widget and no hit-test region.
- **Double-click**: Gather all matching items from the inventory into the cursor stack.

**Inventory clicks follow Minecraft left/right semantics (2026-06-07).** Across **every** slot in the inventory/crafting screen — the 36 inventory+hotbar slots, the 3×3 table grid, and the inventory 2×2 grid — **left-click works on the whole stack, right-click works on a single item**. This is the Minecraft Java convention, so a veteran's muscle memory carries over (the tester's call after the buttons were initially described the other way round). Concretely, with the **cursor holding** items:

| | Empty target slot | Same item (room) | Same item (full) | Different item |
|---|---|---|---|---|
| **Left** | place the whole stack | merge whole, remainder stays on cursor | no-op | swap |
| **Right** | place one | add one, cursor keeps the rest | no-op | swap |

…and with an **empty cursor** clicking a filled slot: **left** picks up the whole stack, **right** picks up the ceil-half (e.g. 5 → 3 to cursor, 2 left behind). All paths are lossless (swaps exchange full stacks; the cursor never strands items). The merge/cap respects `Item::max_stack()` (64 for blocks/materials; tools/plans/armour are 1 and never stack).

This means **crafting-grid cells can hold more than one item** — fill the grid with stacks (left-click to dump a whole stack into a cell, or right-click to place one) and pull many results out in a row (batch crafting), instead of re-laying the recipe after every craft. The tester flagged "you can't stack blocks in the crafting table or inventory grid" (2026-06-07) — left/right stacking is the fix. The button is plumbed via `ClickTarget::{GridSlot, InventorySlot}(.., right: bool)` (egui `secondary_clicked()` → `right=true`) and turned into a `WindowClick::{Grid, Slot}` for `window::apply` (below).

**Crafting-panel interactions are lossless (engine audit 2026-06-04, A; revised 2026-06-07).** Two paths used to delete items: (1) dropping a multi-count cursor onto an *occupied* grid cell placed one and discarded `count-1` — now left/right merge-or-swap (see the table above) never discards anything; (2) closing the panel returned grid+cursor items to the inventory but dropped whatever didn't fit — now `CraftingUi::close` keeps un-returnable items in the grid/cursor and **stays open** (returns `false`), so the player frees space rather than losing items. The E-press close surfaces a "make room" toast on a blocked close; the pause path simply leaves the panel open under the menu.

**One window model (C3a-1, 2026-10-07).** Every item move the inventory screen makes is one pure transition, `window::apply(&mut WindowMut, &WindowClick, &ClickCtx) -> ClickResult` in `window.rs`, over a borrowed view of the state that screen touches: the 36 slots (with locks and `auto_refill`), the four armour slots, the cursor, the crafting grid, and an open container's slots (`None` until C3b). `ClickCtx` carries what the view can't: the station (the player's 2×2, or the 3×3 of the crafting table at a cell — `Station::Table { cell }` since C3a-2a — which bounds a grid click and what the result click matches against), the acting body's eye, the block the acting side's world holds at the table's cell, and creative. `ClickResult` reports what the caller does outside the window: `Crafted(stack)` (challenge events, first-craft hints), `Binned(stack)` (the trash toast), `NeedsTable` (its toast) or `Refused`. The transitions (`WindowClick`): `Slot`, `Grid`, `Armour`, `Result`, `Trash`, `DragDistribute`/`DragGather` (a slot list over inventory and grid cells; the screen sends one slot per paint), `Sort` (the bag 9..36), `ToggleLock`, `Autofill` (recipe-book "Fill from bag", carrying the card's example grid) and `Close` (grid and cursor back to the inventory). `craft_ui.rs` keeps all egui drawing, hover and open state and maps a `ClickTarget` to a `WindowClick` (`ClickTarget::window_click`); `CraftingUi::apply_click` builds the view from the player's inventory and armour plus the screen's grid and cursor (and the context from the player's eye and its world), applies it and refreshes the result shown. Every rule is unit-tested on plain values in `window.rs`. The same rules are what the server runs on its copy of a joiner's window (C3a-2a, below; `docs/foundations/2026-10-07-c3-server-owned-inventory.md` §2). A slot, lock or drag index past the end is refused (the screen never sends one; `Inventory::set_slot` would have dropped the cursor).

**C2b-verify fixes in the window rules (2026-10-07)** — the server will run them too:

- **The 2×2 stays 2×2 (M3).** At the player's grid an item in row or column 2 crafts nothing (`window::recipe_output`), and "Fill from bag" refuses a recipe bigger than 2×2 with the toast "Needs a crafting table" before anything moves (`ClickResult::NeedsTable`); a smaller one is laid in the 2×2's corner. Fill from bag used to lay a 3×3 recipe into the 2×2's hidden cells, so a player crafted a table recipe with no table.
- **A non-ingredient blocks a craft (L1).** A tool, armour piece or Plan anywhere in the grid makes the result empty. The matcher used to read it as an empty cell, and the craft destroyed it with the ingredients.
- **The result click re-matches the grid (L2).** `WindowClick::Result` crafts what `recipe_output` matches at the click, never a cached result, and a refused close refreshes the result shown. A close that returned only part of the grid used to keep offering what the grid had held (three planks crafting a table).
- **A table's screen closes when the table goes (L3).** Each frame, an open table screen whose cell no longer holds a crafting table, or is beyond the body's block reach (`window::table_in_reach`: `item_actions::cell_in_reach`, the rule the server judges a joiner's table craft by, measured from the eye to the cell's centre, no Reach Claw bonus), closes as E would and returns the grid; a full inventory keeps it open, as on any close; that refused close is retried at most once a tick and only once the window has changed (`CraftingUi::force_close`, C3a-fix-2 B-M1), not every frame. Minecraft does the same.

**An open never discards grid items (C3d run 8, 2026-10-10; run-6 review H1).** A whole-window replacement (a join from a saved record, a death sync, a correction) can leave items in the grid behind a closed screen: the server's grid survives death, the joiner save keeps the grid, and a replacement never opens the screen. Opening a crafting screen (E, or a table) over a grid that holds items first sends a real `Close` at the current station, digested over the real grid, so the grid goes back to the bag on both copies; then the screen opens. `CraftingUi::reset_screen` no longer empties the grid, and a Strict open (`open_joined`) digests the real grid, never an empty one. If a full bag refuses that `Close`, nothing new opens: the screen shows what is left at its own station, never the asked one, and nothing is sent. That station can be the player's 2×2 while a table's leftovers sit beyond it (a joiner record keeps the grid but not the table, and a death sync can restore a 3×3 grid behind a closed screen), so the screen draws every cell that holds an item (`CraftingUi::view_grid_size`, C3d run 10, run-8 review LOW-A): a 3×3 whenever a cell beyond the station's 2×2 is occupied. This is view only. The station, its digest and the click rule are unchanged, and a cell the station doesn't have takes no click. Once the bag has room, E (a `Close` on the open screen) returns those cells too. **Both modes.** In Mirror (the default) this is a deliberate fix of a pre-existing bug on `bdd4fe87`: the open emptied the grid locally, so a restored grid was lost to the client at its next E while the server's copy and the save kept it. In Strict the empty-grid digest was refused and tore the session down at the first E or table open of every later session. Tests: `hosted_server/c3d_grid_tests.rs`.

**A frozen Strict window sends no close (C3d run 8; run-6 review LOW-1).** While a Strict joiner's body is dead or its Respawn is unanswered, its crafting screen sends no `Close`. One gate (`GameState::strict_window_frozen`) is read only inside `close_crafting`, `force_close_crafting` and the return-the-grid `Close` of an open, so Esc, E, the touch and gamepad pause and the table force-close all reach it. Esc on a frozen crafting screen pauses instead of closing (never the generic panel close, which reached the same `Close`), so a Respawn the server never answers can't trap the player in a modal with no pause menu.

**A Strict joiner's placements and breaks are typed actions (C3d run 9, 2026-10-10).** In a Strict session the survival place arm and break arm never put a plain placement or a mined break on the movement packet. Each is one reserved, numbered `Edit` (Spec 04 `Action`): it is judged on the client's own window by the server's own rule, reserved before anything is predicted, then predicted with the same window operations the server stages (a placement takes the block from its hotbar slot, auto-refilling the slot from the bag when it was the last; a break wears the tool in its slot, removing it when it breaks), so an honest client's window matches the server's by construction. A break is reserved, and its tool worn, before the cell changes; its yield arrives as the server's numbered grants. If the reservation fails (recovery pending, the action history full) nothing changes: the block isn't placed, or it stands and the break restarts, with a short "Block action is waiting" note. **Placement meta is one rule.** The meta a hand placement stamps (a slab's half, a stair's facing and top bit, a fence gate's or trapdoor's facing, a door's, sign's, button's, lever's or item frame's facing, a snow layer's first layer, a piston's, dispenser's or dropper's look facing with pitch, a directional power device's dominant horizontal axis; a cable or signal input keeps its clicked-face facing) is `placement_meta::placement_meta(block, face, forward)`, computed before the placement. A block it stamps nothing for keeps the cell's meta, as before. Mirror and single-player write the same values in the same order as before. The paused edit classes (creative edits, same-block edits, doors, non-yielding manual breaks such as fire or fluids, every use-tagged edit) still go on the movement packet and close a Strict session until recovery lands.

**A crop harvest's replacement meta (C3d run 12, 2026-10-11).** In Strict the server writes its own cell's meta on a typed crop harvest's replacement, never the `change.meta` the client sends (`hosted_server/strict_edit.rs`). Mirror still writes the client's claimed meta (`apply_edit_world`'s `set_meta(bc.meta)`): a pre-existing bridge, believed until Mirror's edits are typed.

**A refused Strict action is corrected, not a disconnect (C3d run 12b, S1, 2026-10-11; Spec 04 `Action`).** When the server refuses a Strict joiner's placement or break (the world changed under it: a block already there, a leaf that already decayed, a crop already harvested; or a rule: reach, protection, an item it doesn't hold), a personal window click, a shot, or opening its own or a table's crafting grid, the player stays in the world. The server puts the cell back and sends ONE whole-window correction that restores the window it really has (an item placed is back in the hand, a tool's predicted wear is undone, nothing is granted for a refused break); anything the client did after the refused action in the same moment is undone with it (superseded, not replayed: a BRIDGE until recovery replays it). Opening or clicking a shared container and changing the auto-refill setting still disconnect with a plain sentence when refused, as does a correction too large for the pending window events (1024 events, 2 MiB). A refusal is a measurement, never a cheating count: each session logs how many were stale-world and how many were other. Mirror (the default) is unchanged.

**The table's reach is part of the rule (C3a-2a, 2026-10-08).** `ClickCtx::table_present`: the player's 2×2 always; a table only while `window::table_in_reach` holds for the acting body. The result click at a table out of reach (or broken) is `Refused` and `Autofill` there is `NeedsTable`, both before anything moves; grid clicks still work, so a screen whose forced close couldn't return everything can be emptied by hand but can no longer craft at, or lay a recipe into, a table that's gone. A table opens only while `table_in_reach` holds too (right-click on a crafting table, in every mode): a Reach Claw's longer ray (7 blocks against the rule's 6.37) used to open a table whose screen L3 then closed. A close that returns everything clears the screen's table (`CraftingUi.table = None`), as the server's station resets. A drag paints at most `window::MAX_DRAG_SLOTS` = 45 slots (36 + 9); a longer list is refused, and a painted grid cell the station doesn't have (the hidden row and column at the player's 2×2) is skipped, as a click there is refused (C3a-fix-2 B-L3). The client's table rule is exact; the server judges a joiner's with half a block more reach and ten ticks of grace after the table changes, so its verdict is a superset of an honest client's (B-L2, Spec 04 §4.2h). `window::wear_armour` is the one armour-wear rule (a player's own hits through `PlayerSlot::wear_armour`, a joiner's `ArmourWorn`, and the server's copy of a joiner's armour).

**A joiner's window is mirrored on the server, click for click (C3a-2a, protocol v75, log-only).** Every window transition a joined client applies — each `WindowClick`, the close included, opening its inventory (`OpenPlayer`) or a table (`OpenTable { cell }`), and its auto-refill setting (`SetAutoRefill`, at join and whenever it changes) — is logged by `CraftingUi` (`window_ops::OpLog`) with `window::digest` of the window after it (since C3a-fix-1 the digest covers the locks and the station too) and sent as a `WindowOp` in the order the client made it relative to its edits and requests (C3a-fix-1: the ops logged before the tick's first unsent edit go before that input, the rest after it, and a request sent mid-frame sends the ops logged before it first). The server applies the same `window::apply` to its copy of that joiner's window (the shadow's 36 slots plus `ServerPlayer.armour`, `cursor`, `craft_grid` and `station`), judging a table's reach from the server body in the server's world, behind the client's waiting edits and in order, and tallies digest mismatches (`PossessionTally::window_mismatch`; a creative joiner is mirrored, not tallied). Nothing is refused or sent back. The result click is the craft: `ItemAction::Craft` is unused since v75. Single-player and a host's own seats send nothing. Spec 04 §4.2h.

All drag-and-drop actions generate `InventoryAction` events that are sent to the server. The client applies them optimistically. The server validates (e.g., cannot place a helmet in the boot slot; cannot exceed max stack size) and either confirms or reverts. *(As built, C3a-2a: they are `WindowOp`s, applied on the server by the client's own rule. That alone did NOT make the two windows agree: the server's own changes to the window — grants, owed takes, armour and weapon wear — landed at a different point among the ops than on the client (C3a verify B-H1). Since C3a-fix-1 (v76) those are numbered window events the server applies only up to the count the client reports having applied (Spec 04 §4.2h, "Ordered window events"), so an honest joiner's window stays in lockstep with the server's; what still diverges is what is not mirrored yet (local uses, containers, death, the arrival inventory). The server neither confirms nor reverts yet — a mismatch is only tallied. Refusal and resync come with C3d.)*

### 3.7 Container Inventories

Non-player inventories (chests, furnaces, hoppers) are ECS components on their respective block entities. When a player opens a container, the server streams the container's current contents to the client and locks it for that player (or allows shared access with contention handling).

**As built — one click rule, and shared containers for joiners (C3b-1, 2026-10-08, protocol v77; C3b-fix-a, v78; Spec 04 §4.2h).** Every move a chest, dispenser/dropper or furnace screen makes is one pure transition, `container_window::apply_container` over the inventory window plus the open container (`ContainerClick`: Withdraw a slot — click one, shift the stack; Deposit from an inventory slot; Sort; Dump matching; Restock; Take all; a furnace slot click, `SlotKind` × `ClickMode`, loaded from any inventory slot or taking back; Spec 05 §4.5). The chest and furnace dialogs only draw and report clicks; single-player and a host apply them to the real block entity, unchanged. A **joiner** opens the server's REAL container, never a private copy: its right-click asks (`OpenContainer`), the screen opens on the server's answer and draws from a mirror of it; each click is predicted on the mirror and mirrored on the server by the same rule; when the real container changes the outcome (another player got there first) it corrects just the slots involved, and other players', hoppers' and the furnace's changes reach the open screen live. Sharing is unlocked access with contention handled per click: two joiners racing for one stack end with one stack between them, and the loser gives back exactly what it predicted it gained (whatever else its slot held stays). A correction of the joiner's own window is the click re-run over what the joiner says those slots held before it (never over the server's copy of its inventory, which lags until local uses are mirrored, C3c: so an item the joiner caught or filled itself and puts in a chest reaches the chest and is not handed back), minus the joiner's own prediction on exactly the view of the container it clicked on. **C3b-fix-a (protocol v78):** that correction moves items, never sets a slot — "take 16 stone", "give 1 cobblestone" — resolved on the joiner's window when it arrives, so a click made while it was on its way keeps its effect; a stack the server already refused can't be deposited back for real while its correction is on its way, and a take that finds the item gone is owed against that click's own correction. So two players looting one chest as fast as they can click never duplicate or lose an item through the chest (a stack lost in a race but placed, dropped, eaten or crafted before its correction arrives is not covered until C3d; the server counts it, `correction_short`). **C3b-fix-c:** the correction's take looks where the joiner may have put the item meanwhile, armour included — a chestplate lost in a race and put on before the correction arrives is taken off again — and takes the exact item first wherever it is (durability included; C3b-fix-e: the slot it was predicted into is no exception), and only then one of its kind, so while the lost tool is still unchanged in its window a joiner never loses its own better one in its place. Items a joiner deposits that the server's copy of its inventory doesn't hold (a locally caught fish) are believed up to 64, refilling at 4 a second; past that the deposit is refused and handed back (a tool or armour piece counts as held only at its own durability, C3b-fix-c; one whose durability drifted from the server's copy — worn by a use the server doesn't mirror yet — is swapped for the copy's own piece, so nothing is duplicated, C3b-fix-e). A joined client's Bulk vendor pulls no stock from an adjacent chest. Breaking a chest, dispenser or furnace as a joiner spills its contents once: the server's real ones (the joiner's own copy is cleared without spilling). The screen closes when the container leaves reach or changes kind (the server's rule). **Plans stay with their holder:** a joiner can't put a Plan in a shared container ("Plans can't go in shared containers yet"), and a Plan the host put there shows as a placeholder it can't take. A worldgen loot chest a joiner opens shows the server's contents, so it can't be looted privately. A joined client runs no furnace sweep, hopper tick or chest autocollect: the server, or the lending host, runs them. Not yet shared (C3b-2): composter, drying rack, campfire, item frame, hive.

**As built — composters, drying racks, campfires, item frames and bee hives for joiners (C3b-2, 2026-10-08, protocol v79; Spec 04 §4.2f "Block uses").** These five have no screen: a right-click does one thing, chosen by what is in hand. Each has ONE rule (`block_use`), and every path runs it: single-player and a host's own players apply it to their world exactly as before; a **joiner** asks the server, which applies it to the REAL block — there is no private copy on a joined client any more, so what one player puts in, everyone sees and anyone can take out. *Composter:* a compostable loads one; anything else (or an empty hand) collects what has aged. *Drying rack:* a green log (any species' log block, or a legacy Green Log) hangs in the first empty slot ("Rack full" when all eight are taken); an empty hand takes down the first seasoned log ("Not ready yet — N%" when none is). *Campfire:* fuel burns (a smouldering fire relights at once, and leaves or green logs smoke); raw food cooks in the first empty slot; an empty hand takes cooked food off. Lighting it (a stick, flint and steel) is unchanged. *Item frame:* an empty frame mounts one of what is in hand; a filled one turns it a step; breaking it drops the item. *Bee hive:* a bucket scoops a Honey Jar (the bucket is used up), shears cut three Honeycomb (they wear); either needs honey. Nothing changes on a joiner's screen until the server answers: then it pays (the item or the shears' wear), gains what the use gave, and hears the same sound and words single-player shows; a refusal says why (too far away, someone else's plot, rack full, no honey…). In single-player a seasoned log or cooked food that doesn't fit stays where it was ("Inventory full"); a joiner is given it anyway and what its inventory can't hold drops at its feet. Every joiner sees each of these blocks as the server holds it — a framed item and its turn, what is cooking on a fire and how much fuel is left, a rack's logs, a composter's fill, a hive's honey — whoever changed it (another joiner, the host, or the world's own cooking and ageing). A joiner can't use them with a Plan in hand ("Put the Plan away first."). Breaking one as a joiner drops what the server's held, once. **One break rule for every player (C3b-2-fix, 2026-10-08):** breaking a composter, drying rack or item frame drops what it held the same way in single-player, for a host and for a joiner (`block_use::take_on_break`): the frame's item and — new in single-player — **a broken composter's contents (what was ageing and what was ready) drop at the block**, in survival and creative; a drying rack's green logs go into the breaker's inventory in single-player (what doesn't fit drops at the block) and drop at the block for a joiner, and a creative break discards them for everyone (a creative joiner's server too). Every one of the five leaves no state behind, so a block placed there later starts empty (a re-placed composter or hive used to inherit the old one's state); a placed hive starts with an empty state of its own, so bees fill it again (C3b-fix-e, `World::set_block`). A use that does nothing (no honey, nothing ready, a full rack or fire) changes nothing at all. Single-player's fuel feed refills an emptied hotbar slot again when auto-refill is on (feeding the last plank or log of a slot pulls the next stack in, as placing it would). A joiner on a slow link can't place, sow or spend a block it just asked a frame, rack or fire to take: the hand waits for the answer, so one block can't end up in a frame and in the world. A joined client runs no composter, honey or seasoning tick of its own. Dedicated servers also cook and season under the shared machine rule (D4 slice 5).

**As built — a joiner's block-edit uses, whole doors and check-first refusals (C3c-1, 2026-10-08, protocol v80; Spec 04 §4.2e "Block-edit uses").** The right-clicks that change one block and the hand together — filling a bucket at a source or emptying it, sowing a seed, planting a papyrus reed, bone meal on grass or a crop, fertiliser, salt, an Eraser on blueprint paper, tapping a rubber log with an empty bucket, tilling with a hoe — work as before for every player; each still acts at once on the player's screen. For a **joiner** the server now follows each one on its copy of the joiner's inventory (the item spent, the tool worn, the bucket, sheet or rubber gained), by the same rule the joiner's client ran; nothing is refused for it yet. Each rule is written once (`use_edits`: the seed a crop is sown from, bone meal on grass, the hoe, the Eraser and the door's top half moved out of the click code into shared rules). A joiner whose bag is full when a use gives something back (a filled or emptied bucket, rubber, a sheet) sees it drop at its feet from the server, as a real item everyone can see; in single-player a full bag still drops the bucket or rubber at the block, and still loses the Eraser's sheet. A tapped rubber log a joiner tapped regrows on the server's clock. **Doors are whole for joiners:** a joiner's door reaches the server and every other player as both halves (before, only the bottom half did, so everyone else saw half a door). Breaking one half as a joiner still leaves the other half standing for everyone else (open; closed by C3c-1-fix below). **Check first, single-player and joined alike:** a door with no room for its top half ("No room for the door — needs 2 blocks of height.") and a Plot Marker whose claim would overlap another player's plot ("Too close to another player's plot.") are refused before anything is taken: the item stays in hand untouched (it used to be placed, taken back and refunded, which could move it to another slot), no block flashes in and out, and no placing sound plays.

**As built — what a joiner can't do with Plans and economy blocks yet (C3c-3r, 2026-10-08; Spec 04 §4.2e "Plan and economy refusals").** On someone else's world these are refused with a toast and change nothing: dropping a held Plan with Q, laying a Latent Plan flat, lifting (peeling) a laid Blueprint, Plan Build's Auto choice (Guided build-along still works), and opening a vendor, tip jar, auction, market hub, bazaar, bounty board, repair bench or commission. Why: a Plan has no wire form, so the server cannot see or pay for it, and the economy blocks hold a private copy of their state that the server does not own, so anything done there would vanish on leaving or duplicate items. Breaking a block that carries attachments gives a joiner nothing itself: since C3c-3b the server drops each one once as a real item at the block (§2.9 "Joiners"). A Blueprint's sun development does not run on a joined client (the server runs it). In your own worlds, alone or as host, all of it works as before. These refusals lift as the server learns to own the thing: Plans and attachments (C3c-3a and C3c-3b shipped the marker, the mints, wallpaper, blank paper and their peel; a Plan laid flat and a Blueprint lifted wait for Plan transfer), the economy blocks (a later economy lane).

**As built — a joiner's bow, slingshot, carts, fishing and campfire lighting are the server's (C3c-2, 2026-10-08, protocol v81 provisional; Spec 04 §4.2f "Use requests").** Each of these uses now has ONE rule every seat runs (`shot`: the ammo search — the first Arrow or Rubber Ball stack anywhere in the 36 slots — and the launch: the bow always at full speed, the slingshot at full charge; `cart::cart_here` and the cart item's hull; `fishing::finds_water`, the bite's wait and the catch roll; `campfire::friction_strikes`, 70 %; `block_use::light_block`: every lighting needs fuel, a stick is spent on every resolve and lights on a strike, flint and steel wears on every strike — with no fuel too — and the Magnesium Firestarter never wears). In single-player and on a host's own seats they behave as before, apart from the two fishing changes below. For a **joiner** each is a request the SERVER runs, and the joiner's client changes nothing until the answer: **a shot** is the server's arrow or rubber ball, fired from where the server has the joiner's body at eye height along the joiner's aim — it flies, strikes mobs, stuns, provokes Bears and Hyenas and credits kills exactly as the host's own shots do, and every player sees it; the arrow (or ball) and the weapon's wear are taken when the answer comes back (one shot per 0.4 s of game ticks — since C3c-2-fix the cadence every seat keeps; before it, single-player's counted frames). **A cart** placed on a rail is the server's cart (one per rail cell, checked against the server's own carts: "There's already a cart there."). **Fishing** is rolled by the server: the cast needs water ahead of the server's body ("Aim at water to fish."), the bite comes when the server says, an early reel catches nothing ("You reeled in early — nothing bit."), and the catch is the server's roll, given to the joiner (what doesn't fit drops at its feet); the rod wears on a catch. **Lighting a campfire** — a stick after its five-second hold, flint and steel, the Magnesium Firestarter — is rolled and applied by the server on its real campfire: the stick is taken hit or miss ("The stick wasn't dry enough." on a miss), flint and steel wears even on a fire with no fuel ("The campfire needs fuel first."), and the lit fire (and its smoke) reaches everyone as a block change. **Single-player changes (both seats):** a Fishing Rod now wears through the ordinary tool rule, so a rod at 0 durability **breaks** on its next catch (it used to sit at 0 for ever); and a catch that doesn't fit a full bag **drops at the player's feet** ("Caught something — but your bag is full! It dropped at your feet.") instead of vanishing.

**As built — a cast line is drawn (pt1124, 2026-11-25; presentation only, no wire or save change; Spec 03 §5.10 "Held tools").** Casting the rod used to leave the rod's baked line, float and hook on the rod and draw nothing on the water. Now the cast keeps the point it found: `fishing::cast_target(eye, dir, is_water) -> Option<Vec3>` is the first water along the same 24-step ray, snapped to the top of that column of water (at most 8 cells climbed, at `water::water_surface_height(0)`), and `fishing::finds_water` is exactly `cast_target(..).is_some()`, so every seat's rule (single-player, a host's seat, the server's `Cast`) is unchanged. The client's `FishingLine` carries `target: Option<Vec3>` and `cast_tick` beside `catch_at_tick` and `hooked`; nothing reads them but the drawing. A joiner computes its own target with the same function over its own world (`send_fishing`); a joiner whose world shows no water there draws no bobber (the server's rule still decides the cast). `fishing_view` (pure, no texture layers: flat texels of the string, red dye and wool tiles) builds a small bobber (red over white, 0.14 wide) floating on the target with a gentle bob, a line of 12 boxes sagging from the rod's tip to the top of the bobber (more slack when long, a taut 0.4 of it when hooked), and a fly-out: for `FLY_TICKS` (6) the bobber travels from the tip to the water on an arc. **A bite** (`FishingLine::hooked`, the existing tick check) pulls the bobber 0.07 under the surface with a quick jitter until the line is reeled in, and fires one `particles::burst_splash` at the bobber for every local seat. **The rod tip** is the rod's own: third person from the avatar builder's hand transform (`entity_model::build_player_avatar_vertices_framed`, `SkinRenderOpts::rod_cast`, `self_avatar_with_rod`), first person from the viewmodel placement (`viewmodel::rod_tip_view`) carried to the world pass by `fishing_view::unproject_tip` (the same screen spot, `FIRST_PERSON_LINE_START` = 0.6 in front of the eye, since the viewmodel is drawn in its own view space). The line and bobber go into the viewport's entity vertices (`game_loop`, lit where the bobber floats). **While a line is out the rod in that hand is drawn without its baked line, float and hook** (`HeldItem::line_out`, `held_tool_model::tool_model_with`), so the line is never doubled; reeling in (or the rod leaving the hands) brings the rigged rod back by itself, as nothing is stored. **The line leaves the rod it was cast with (pt1124 fix):** the cast records its hand and hotbar slot (`FishingLine::hand`, `slot`); the line is drawn from that rod only (`fishing_view::cast_view`, `FishingLine::rod_in_place`), so selecting a second rod, or putting the rod away, leaves nothing drawn (and the original rod's baked line stays hidden only while the line is drawn), and the bite's splash is gated on the same test. A line does not survive its player's death (the tick check drops it), so a respawn never draws the last life's line from the new spawn. **A joiner's cast carries its request's sequence number** (`FishingLine::request`, set from `JoinerActions::last_pending_seq`): the server's outcome applies only to the line whose request it answers (`FishingLine::answers`), so a late refusal of an earlier cast, reeled in meanwhile, cannot erase a newer accepted cast, and a late acceptance cannot rig the wrong one. **The bobber floats at the surface cell's own height:** `fishing::cast_target_levelled` reads the top water cell's level (`water::level_at`) and uses `water::water_surface_height(level)` (a level-7 flow is 1/9 of a block, not a source's 8/9); the server's rule (`finds_water`, source height) is unchanged. In the Director (F6) the render camera is detached, so the line starts at the avatar's own world-space rod tip (`self_avatar_with_rod`) rather than a point unprojected from the Director camera. The main hand's rod carries the line, else the off-hand's, as it was cast; with no rod there nothing is drawn (the line stays out in the rules). Every local seat's own cast is drawn in its own viewport only. **Not built (known gap):** another player's cast. A peer's rod still shows its baked line, and its bobber is not drawn, because the water point and a "line out" flag are not on the wire (`player_flags` 0x20 is free; the target needs a trailing field and a protocol bump). `// BRIDGE:` in the `remote_players` loop of `game_loop`; replace when that protocol bump ships.

**As built — fixes to joiners' uses (C3c-2-fix, 2026-10-08; no wire change; Spec 04 §4.2e, §4.2f).** **Doors break whole on the server too:** when a joiner breaks one half of a door, the server takes the other half with it itself, so a door broken at the very edge of reach (where the far half is just out of the server's reach) no longer leaves a floating half and a second door. A joiner's door top half over another door's top half is refused (a top half stands on a bottom half only). **A refused use never mints:** when the server refuses a joiner's use whose product the joiner has already used up (a bucket filled, then emptied before the refusal comes back), the joiner no longer gets the spent item back as well; several refusals arriving together are undone newest first. **WorldEdit hives fill:** a bee hive set or pasted with `/we` fills with honey like a placed one. **One shot cadence:** holding right-click with a bow or slingshot fires every 0.4 s of game time (2.5 shots a second) on every seat and at any frame rate; a joiner's held shots are all accepted (two in three used to be silently refused). A joiner's bow on its last use fires once, not again before the server's answer breaks it. **Believed shots and tools are bounded:** a joiner whose shots spend arrows the server's copy of its inventory doesn't hold gets 16, then one every 4 seconds; a rod, bow or Firestarter the server's copy doesn't hold counts against the joiner's believed allowance, and past it the cast, reel, shot or lighting is refused. **Single-player change:** the bow and slingshot fire 2.5 shots a second at any frame rate (before: every 8 frames — 7.5 a second at 60 fps, 18 at 144). Nothing else changes in single-player.

**As built — doors break whole on every seat, a joiner's refused uses are undone, and a full bag's overflow is never lost (C3c-1-fix, 2026-10-08, protocol v82 provisional; Spec 04 §4.2e "Block-edit uses").** **Doors break whole:** breaking either half of a door — creative or survival, single-player, a host or a joiner — takes the other half with it on every screen (the server, every joiner, a lending host's joiners), and gives back one door (before, a joiner's break left the other half standing for everyone else, and breaking it gave a second door). A joiner's door top half with no bottom half under it on the server is refused. **A joiner's refused use is undone:** a bucket filled, a seed sown, a log tapped, a sheet erased… that the server refuses (out of reach, inside someone else's plot, a mode that forbids building) is put back on the joiner's screen and in its bag — what it spent comes back, what it got is taken back — with the reason's toast ("That's too far away." / "You can't use that here."); a joiner holding right-click on a rubber tree in another player's plot no longer collects rubber from nothing. Tool wear is not given back. **Overflow:** when a joiner's bag is full, what a use gives back (a filled or emptied bucket, rubber, an Eraser's sheet) drops at its feet from the server as a real item, always (before, a joiner whose server copy was out of step could lose it, or gain a second). **Claims:** a bucket a hive is about to take can't also be filled from water (or emptied), and bone meal or salt on its way into a frame can't also be used, inside the round trip. **One rubber clock:** a joiner's tapped rubber log regrows when the server says, for everyone at once. **Single-player:** unchanged, except that doors already broke whole there.

**As built — doors open for everyone (C3d run 19, 2026-10-12; Spec 04 `0x44` "Doors open for everyone").** A door, fence gate or trapdoor click opens (or closes) the same footprint as before — the door's other half and each horizontally adjacent door with its other half (`strict_doors::toggle_footprint`) — and in multiplayer every player now sees it: a joiner's click is a typed `ToggleBlock` the server applies under the joiner's own rule (Mirror flips each cell, Strict sets the primary's canonical bit), validated like a block edit (reach with the held item, so a Reach Claw counts; foreign plot; economy owner) except the play mode: a click is a use, not an edit, so an Adventure (or Spectator) player opens doors in multiplayer as in single-player (C3d run 20), and a host's click is broadcast like its other edits. Before, the click was local to the clicking machine. A refused click (a foreign plot, out of reach) puts the door back as the server holds it.

**Fix — Plan bodies are durable before they are cached (C3d, 2026-10-10; Spec 04 "Plan store").** A client remembers a Plan body under `plan_store/<marker hex>` only once the write is durable (on Unix its directory sync succeeded too; on Windows the file is fsynced and then given a plain rename (no write-through and no directory sync), run 5 — that branch is uncompiled on the development host); a failure is not cached and the next store retries. The 16 MiB limit counts the encoded body exactly as before (a body encoding to exactly 16 MiB is stored), with no residency cap on this single-body store.

**As built — a joiner's Plans, tracked by marker (C3c-3a, 2026-10-08, protocol v83; Spec 04 §4.2f "Plans").** A Plan's body never crosses the wire; the server's copy of a joiner's inventory holds each Plan it knows of as a body-less stand-in carrying the Plan's marker (a hash of the whole Plan), which moves with the joiner's clicks and is spent by marker. A joiner's capture (the Drafting Stamp's dialog Confirm) and art capture (Blueprint Paper on a wall) mint the Plan exactly as in single-player and tell the server; a joiner whose bag has no empty slot is told "Make room for the Plan first" and nothing happens (the tiles keep their paper, the paper stays in hand). The same bag check applies locally. A joiner's art capture whose only paper is promised to a request still in flight (an item frame it just clicked) does nothing. Hanging a developed Plan as a cyanotype print reaches the server as a use; if the server refuses it (someone else's plot, the play mode) the print comes down and the joiner gets its Plan back whole. Single-player behaviour is unchanged.

**Container slots cap at the item's `max_stack` (64), never `u8::MAX`.** Chest `try_insert` and the furnace input/fuel placers used to stack to 255 — a cap violation that (a) let furnace placement consume-then-`saturating_add`, silently eating items the slot couldn't hold, and (b) produced >64 stacks which then overflowed the `u8` add in `click_inventory_slot` (debug panic / release wrap) once withdrawn onto a normal inventory slot. All container stacking now caps at `max_stack` and spills the remainder into further slots; the inventory-merge path uses `saturating_sub`/`min` so an over-max legacy slot is a safe no-op. Regression tests: `chest::try_insert_caps_slot_at_max_stack_not_255`, `furnace::furnace_input_caps_at_max_and_does_not_over_consume`, `craft_ui::click_inventory_slot_does_not_overflow_on_overfull_slot`.

**`add_item` is non-atomic — it returns the unplaced remainder, and every transfer/recovery path MUST honour it.** `Inventory::add_item` places what fits and hands back an `Option<ItemStack>` carrying the leftover (`None` = all placed). This is a hard contract, not a convenience: a `bool` cannot distinguish "all placed" from "some placed", and that ambiguity was a **live item-duplication bug** (2026-06-04 engine audit, finding A#1). The chest-withdraw recovery treated the old `false` return as "nothing landed" and re-inserted the *whole* withdrawn stack into the chest while part had already reached the inventory — duplicating exactly the amount that fit. The same class of bug lived in the ground-item pickup path (a partially-picked stack stayed whole on the ground, re-granting itself next magnet tick). **Rule:** any code that withdraws/transfers a stack and then recovers on failure must re-insert *only the remainder* `add_item` returns, never the original stack. Container withdrawal goes through `chest_ui::withdraw_chest_slot`; ground pickup updates `ItemEntity.stack` to the remainder. Regression tests: `chest_ui::withdraw_partial_fit_conserves_total_no_dupe`, `entity::partial_pickup_leaves_only_remainder_on_ground_no_dupe`.

Container types and sizes:

| Container | Slots | Notes |
|---|---:|---|
| Chest | 27 | Single chest. |
| Double chest | 54 | Two adjacent chests. |
| Furnace | 3 | Input, fuel, output. |
| Crafting table | 10 | 3x3 input + 1 output. |
| Hopper | 5 | Transfer pipe. |
| Dispenser / Dropper | 9 | Redstone-activated. |

---

### 3.8 Special Materials — Satori

**Satori** is the game's Bitcoin-themed gem (the code calls it the orange Bitcoin gem): a luminous orange gem that drops from pure deepslate at depth. It is a regular `Item` from the inventory system's perspective (stacks to 64; tradeable in-game) but has unique drop rules distinguishing it from every other material.

> **Satori is a gem, not a sat (2026-11-08).** It carries **no sats value anywhere**. It is a chance drop (the exposure roll), and the code refuses it, and everything crafted from it, at every sats entry point (`economy::is_chance_drop`; the vendor says "Satori and Satori-made items can't be sold for sats. Try Barter."). It trades in the game by Barter only. The older text below that matched one gem to one sat is retired.

**Etymology.** *Satori* (悟り) is the Japanese Zen term for sudden awakening — the moment understanding crystallises. It fits the gameplay beat where a player strikes deep deepslate and the first orange flash appears. The name is also a phonetic nod to Satoshi Nakamoto without being a literal naming-after — the gem is Bitcoin-themed, not a worship object. Pronunciation: *sah-toh-ree*. Singular and plural are both "Satori" (mass noun); use "Satori gem(s)" only when grammar forces a count.

**Status across server modes:**

| Server mode | Gem behaviour |
|---|---|
| **Sandbox / non-Bitcoin** | Gems drop as collectible items only. No real-money tie. Usable for crafting (tools / armour) and in-game trading (Barter). |
| **Bitcoin-enabled (operator layer)** | The same. The gem has no sats value on any server: it is not matched to a sat, not priced in sats, and not withdrawable. (RETIRED 2026-11-08 (owner): the earlier \"each drop is matched 1:1 with a sat\" and \"withdraw to Lightning\" rows. They were never built.) |

The gem is **universal** — possession, in-game trading (Barter) and crafting are the same on every server. See Spec 6 §2.2c.1 for why it never carries a sats value.

**Drop trigger — high-level (full algorithm in Spec 6 §2.2c):**

A gem drops when a player breaks a **pure-deepslate block** that the Proof-of-Play hash determines to be part of a deterministic vein. Conditions:

- Block type **must be pure deepslate**. Deepslate variants (deepslate-coal-ore, deepslate-iron-ore, deepslate-diamond-ore, polished deepslate, etc.) are **not eligible**. The block has one identity; ore-bearing deepslate cannot also bear a gem.
- Depth **must be at or below** `Y_dp - 21`, where `Y_dp` is the Y level at which pure deepslate begins in world generation (server-configurable; default `Y_dp = 0` per Minecraft baseline, so default gate is `y <= -21`; reduced further into any custom deepslate layer the operator configures).
- The vein-generation hash must produce a positive result for this block — deterministic from `server_secret + world_seed + epoch + position`.
- The block's **exposure age** (time since the block gained an air-facing neighbour) must not exceed the decay threshold (default: 1 in-game day, server-configurable).
- Player's **pickaxe tier must be Diamond or higher** — under-tier pickaxes still break the deepslate (the block still mines normally) but **no gem drops**. Progression-gated reward.

**Vein behaviour:**

- Veins are **spatially coherent**, not per-block independent. Adjacent eligible blocks reached by the same vein origin all drop gems. Find one, dig around → find more. Like real-world ore.
- Vein origins are **rarer near the top** of pure deepslate, more common with depth. Reward for committing to depth.
- Veins have a **finite extent** (default radius ~8 blocks from origin, with probabilistic decay). No single vein is a runaway.
- **Find-one-find-more is natural**: when you hit a gem, you've hit one block in a vein; the rest are adjacent.

**Exposure decay (oxidisation):**

- A gem block's drop probability decays once the block is **exposed to air** (gains at least one air-facing neighbour, e.g., when the player mines an adjacent block or a natural cave intersects it).
- **Default decay duration**: 1 in-game day = 20,000 ticks at 1× world-time speed. At current alpha `world_time_step = 4` this is ~5 real minutes; at the post-alpha 1× default (per CLAUDE.md technical-debt note) it is ~20 real minutes.
- **Default decay curve**: linear — 0% decay at exposure, 100% decay (zero gem chance) at full duration.
- Server operators can override both duration and curve via the bitcoin-economy config (see Spec 6 §6 — server economy modes, TBD).
- Practical effect: mine into deepslate quickly to keep the gem; cave-spelunk past gems and the value oxidises away. Encourages real mining commitment over opportunistic cave-walking.

**Crafting recipes — tools and armour:**

The gem can be combined into tools and armour at the top tier (above diamond — see §5.1 and §6.6):

| Recipe | Inputs | Output |
|---|---|---|
| Satori Pickaxe | 3 Satori + 2 sticks (pickaxe pattern) | 1 Satori Pickaxe (durability 2031, mining speed 9.0, level 4) |
| Satori Sword | 2 Satori + 1 stick (sword pattern) | 1 Satori Sword |
| Satori Axe | 3 Satori + 2 sticks (axe pattern) | 1 Satori Axe |
| Satori Shovel | 1 Satori + 2 sticks (shovel pattern) | 1 Satori Shovel |
| Satori Hoe | 2 Satori + 2 sticks (hoe pattern) | 1 Satori Hoe |
| Satori Helmet | 5 Satori (helmet pattern) | 1 Satori Helmet |
| Satori Chestplate | 8 Satori (chestplate pattern) | 1 Satori Chestplate |
| Satori Leggings | 7 Satori (leggings pattern) | 1 Satori Leggings |
| Satori Boots | 4 Satori (boots pattern) | 1 Satori Boots |
| Block of Satori | 9 Satori (3×3 fill) | 1 Block of Satori (round-trip recipe, same as diamond storage) |

The full armour set provides **20 total armour points** with **12 toughness** — same armour points as diamond, more toughness (greater protection against heavy hits per Spec 6 §6 damage formula). Notably: in a future meteor-survival mechanic (the tester's must-have from `docs/research/2026-03-06-blocks-qa-round2-gameplay.md`), the gem-tier armour set would be the survival threshold.

**On-chain note (RETIRED 2026-11-08, owner):** an earlier draft made the gem equal to one sat at drop time, with an internal balance that moved with it and a Lightning withdrawal. That was retired on 2026-09-27 (Satori carries no sats value) and the withdrawal path was never built. Crafting consumes the gem and nothing else; trading it moves the gem and nothing else.

**X-ray defence:** vein-membership bitmasks are computed server-side at chunk-load time from `server_secret`; never sent to clients. Plus the chunk-stream obfuscation per `docs/spec/08-security-anti-cheat.md §5.2.2` hides buried deepslate just like every other buried block. The gem mechanic preserves the architectural anti-X-ray property by construction.

### 3.9 Farming — Tier 1

> **Status (2026-05-18):** Tier 1 DELIVERED on main, foundation `docs/foundations/2026-05-14-farming-system.md` Phases 2-9. Tier 2 (animal-drawn plough + breeding + fences) is sketched in the foundation doc and needs its own spec post-T1 playtest.

Tier 1 farming starts with wheat, carrots and potatoes. Till the soil, plant, grow and harvest, then bake bread or eat the produce. Harvest clears the plant cell above the tilled soil for immediate replanting.

**Blocks (ids 30, 31..=42):**

| Block | ID | Purpose |
|---|---:|---|
| Tilled Soil | 30 | Hoe-tilled dirt or grass. Solid, opaque; top face renders the furrow texture, sides + bottom render as plain dirt so a partly-tilled patch blends cleanly. The substrate crops plant into. |
| Wheat / Carrot / Potato stages 0-3 | 31..=42 | One block ID per stage (4 stages × 3 crops). All transparent + non-solid + no-gravity (walk-through). Visual progression encodes growth. |

**Tool — Hoe (5 tiers):** wood, stone, iron, diamond, satori. Recipe pattern: 2 head pieces top-left + 2 sticks vertical (and mirrored). Attack damage 1.0 regardless of tier (utility tool, not a weapon). Per-tier durability matches the pickaxe ladder: 59 / 131 / 250 / 1561 / 2031.

**Items added:**

| Item | Food value (HP) | Role |
|---|---:|---|
| Wheat Seeds | — | Plant on tilled soil. Found by breaking tufts of tall grass. Mature wheat also gives 1–3 seeds. |
| Wheat | — (bake first) | Harvest output of mature wheat. Craft into bread. |
| Bread | **5** | 3 wheat horizontal → 1 bread. Staple food, kid-friendly survival arc. |
| Carrot | 3 | Dual-purpose: plant directly on tilled soil and/or eat raw. |
| Potato | 1 | Dual-purpose. (Baked-potato variant is post-Tier 1 polish.) |

**Till action:** right-click dirt or grass top face with any hoe → tilled soil. Side-face clicks fall through. Hoe loses 1 durability per till.

**Plant action:** right-click tilled-soil top face with wheat seeds / carrot / potato → stage-0 crop in the air block above. Consumes 1 seed. Requires the air block above to be empty.

**Natural crop growth (0.11.0).** Planting to harvest takes **15–25 minutes at 20 ticks per second**, centred on 20 minutes, while the plant is loaded and has enough light. This covers wheat, carrot, potato, corn, papyrus, cotton, hemp, cornflower, field poppy and buttercup. Each planting chooses its own duration from the cell and active world tick. The number of other plants has no effect on its timing. Rain and nearby water still register as “Watered” on the hoe. Dry and watered plants follow the same timetable. Bonemeal and fertiliser retain their explicit stage advances.

The authority scans the farm every 100 ticks. Each cell falls into one of four phases, so it gets one check every 400 ticks (20 seconds). The duration is 46, 50, 54, 58, 63, 67, 71 or 75 checks. The first check can be immediate or up to 20 seconds away. Even at those extremes the range is 45–75 full intervals. Each of the first two stages takes one third of the checks rounded down. The final stage takes the remainder. A dark or unloaded plant misses checks without catching up. Saplings retain their separate 200-tick scan.

For a growing crop the saved `crop_clocks` byte (Spec 02, field 72) holds the duration band in the upper three bits and the number of checks completed in the stage plus one in the lower five. The authority restores these into `World::crop_clocks` separately from visible metadata. Only changes of stage or block travel in `BlockChange`, so growth between stages leaves a visitor’s pending interaction valid. Old crops without a clock start from their current stage. Maturity, blight or removal ends the clock. Planting again, including papyrus regrowth, rolls a fresh one.

**Growth cadence after a reload (bug found and fixed, Tier 2 S4/S8 review).** Growth, saplings and blight run in the machine phase, which fires on every fourth beat of a beat counter (`falling_tick_counter`, the same counter that paces falling blocks and fluids), and the growth cadence reads the world clock (`tick_counter`) for multiples of 100 and 200. A new world starts both at 0; a loaded world restored the clock but restarted the beat counter at 0. A clock restored at a tick that is not a multiple of 4 (three saves in four) then never put a multiple of 100 on a machine beat, and crops, saplings and blight never advanced until the next load. The cadence is now robust to the phase: wherever a saved clock is restored (the client's `restore_saved_clock`, the server's) the beat counter is set to `sim_clock::beat_counter_for(tick_counter)`, `tick_counter % 4`, so the two stay in lockstep for the whole session (both advance once per tick). Growth stays deterministic. Tests: `test_integration/growth_after_reload.rs` (a dedicated server saved at ticks 90,000 to 90,005 and restarted) and the headless-game test `game_harness_a_crop_grows_after_a_reload_at_a_tick_off_the_machine_beat` (standalone and lending, run with `--ignored`).

**Harvest:** breaking a mature crop drops:

- Wheat: 1 wheat + 1-3 wheat seeds (random per position+tick).
- Carrot: 1-4 carrots.
- Potato: 1-4 potatoes.

Mature crops leave air above the existing tilled soil, ready for replanting at the same height. Immature crops also leave air and drop nothing.

**Light gate:** **active as of Spec 30 (2026-05-21).** Crops require `world.effective_light_at(pos) >= 9` to advance. Sky-light is 15 at noon and decays to 4 at midnight, with a −4 offset baked into `effective_light_at`, so a sky-lit crop's effective light stays well above 9 round the clock and grows naturally outdoors. Indoors/under-roof crops need a torch (block-light 14) within range to keep advancing.

**No Bitcoin economy hook:** Tier 1 farming does not interact with Proof-of-Play. You don't "mine" dirt with a hoe in a way that should yield Bitcoin. Tier 2's plough-on-tilled-soil is a future open question.

**Papyrus Reed — Spec 23 (wild plant; not a tilled-soil crop).** Foundation A of Build Schematics. 4-stage water-adjacent plant (`PAPYRUS_STAGE_0..3` = ids 52..=55). Placed by right-clicking `dirt`, `grass`, or `sand` with a `PapyrusReed` material in hand, provided `block::WATER` is within 1 block (4-orthogonal neighbours + cell-below). Water is required at placement. The reed follows the same 15–25 minute growth window as the field crops. Harvest is **sugarcane-style**: mining a mature stage drops 1-2 reeds and replaces with `PAPYRUS_STAGE_0` (the root keeps growing — distinct from field crops, which leave air above their original soil and require replanting). Recipe: `3 reeds horizontal → 3 Papyrus Sheets` (first paper material; Plan Tile in Spec 24 consumes it via the new `crafting::is_paperish_slot` predicate). See foundation `docs/foundations/2026-05-19-papyrus-reed.md`.

### 3.10 Campfire

> **Status (2026-05-18):** Wave 27 DELIVERED on main, foundation `docs/foundations/2026-05-18-campfire.md` Phases 2-8. Phase 9 (playtest) is the remaining gate.

The Campfire is Tier 1's cooking workstation and doubles as a light source.

**Blocks (ids 43, 44):**

| Block | ID | Purpose |
|---|---:|---|
| Campfire | 43 | Lit. Cooks meat. Emits light (level 14). |
| Campfire (unlit) | 44 | Inert. Right-click with stick or flint-and-steel to ignite (Phase 6). |

**Recipe:** 3 sticks across the top, 3 logs across the middle, 3 sticks across the bottom. Output is **unlit**.

**Fuel and cooking times.** The authority advances the campfire once per machine phase (every four logical ticks, five steps per second at 20 TPS). Stored fuel, cooking, smoke and smoulder counters all count these steps. A lit fire consumes one unit of fuel per step. When it goes out, adding fuel during its 600-step smoulder window (about two minutes) relights it.

| Fuel | Burn time | Role |
|---|---:|---|
| 1 leaf (any species) | 4 s | Adds 12 s to the smoke reserve |
| 1 stick | 8 s | Fuel on a lit fire, friction ignition on an unlit one |
| 1 plank (any species) | 48 s | Enough for a batch loaded before ignition |
| 1 log (any species) or Green Log | 2 min | Adds 4 min to the smoke reserve |
| 1 Seasoned Log | 4 min | Clean burn |
| 1 Kiln-Dried Log | 8 min | Clean burn |
| 1 coal | 16 min | Longest burn |

**Cooking (0.5.5).** Place / Use at a lit or unlit campfire takes the selected main hand, even when it is empty. For a recipe input (`campfire::is_raw_cookable`), `block_use::food_for_eating` passes the press to block use before the hunger, injury and bite cooldown checks. A successful press puts one item in the first empty slot. A full fire or refused request spends nothing and never falls back to a bite. Other food, including bread and cooked meat, follows the ordinary eating rule. A joiner asks for the same block use and waits for the usual server checks and outcome.

All four slots advance together while the fire burns. Each item needs 200 steps (about 40 seconds). Partial progress survives the fire going out. An empty main hand takes the first ready item. Only successful collection fires `ChallengeEvent::CookAtCampfire`, including for First Light. Loading a porkchop before striking the flint leaves 40 steps of the kit plank's 240 after cooking.

The initial chunk snapshot carries burn state. Joined players receive the slots with the server's block view. That view rounds remaining fuel, smoke and smoulder up and cooking progress down to multiples of 20 machine steps (about four seconds, or 10% of a recipe). The ready threshold is exact at 200. Clients wait for the next view and never advance cooking locally.

**Block-entity state**: per-campfire `(fuel_ticks, [CookSlot; 4])` lives in `World::block_entities`. Saves/loads with the world. T1.5's full block-entity framework will absorb this in a one-line refactor.

**Fire-starting** (added as a deliberate beat, separate from fueling — see §5.5):

| Method | Trigger | Speed | Reliability |
|---|---|---:|---|
| Friction | Right-click hold with a stick on an unlit **fuelled** campfire | 5 s hold | 70% success per attempt (`campfire::friction_strikes`; a joiner's is rolled by the server, C3c-2). Stick consumed regardless. |
| Flint and Steel | Right-click on an unlit campfire | Instant | 100%. Tool durability -1 per use (65 uses total). Refuses on unfuelled with toast. |

**Ignition requires fuel (both methods).** Lighting an unfuelled campfire would extinguish on the very next fuel-burn tick (it's lit only while `fuel_ticks > 0`), so neither method lights a fuel-less fire. Striking an unfuelled campfire with a stick shows *"Add fuel first (wood), then strike to light."* — it does **not** start the 5-s friction hold and does **not** consume the stick (so the stick can't be silently spent as fuel by the fuel-add fall-through). Flint-and-steel behaves the same with its own toast. Gate helper: `campfire::can_ignite(Option<&CampfireData>)` — true iff `fuel_ticks > 0`. (2026-06-22 bugfix: the friction path had drifted from this spec and would light empty campfires that snuffed out instantly — "lit it, stayed cold". Now realigned.)

**Hover panel states** (`campfire_ui::campfire_hover_text`, shown when the crosshair targets a campfire within reach). Four states walk the player through *add fuel → light → cook*:
- **Lit** — fuel seconds left, heat radius, smoke, + per-slot cooking lines.
- **Ready to light** *(unlit but fuelled)* — shows the fuel and *"Strike with a stick, or use flint & steel"*. (Previously this state read "Cold" and hid the fuel, so players couldn't tell their fuel went in.)
- **Smouldering** — warm-window countdown + *"Drop fuel to relight"*.
- **Cold** *(no fuel)* — *"Add fuel (wood), then light…"*.
- **Cooking lines** appear in every state (so meat on an unlit fire is never invisible): `Cooking: Raw Beef — 45%` while cooking, `Ready: Cooked Beef (empty hand to take)` once mature. Placing raw meat also toasts *"On the fire — cooking…"* (lit) or *"…light it to start cooking"* (unlit).

**In multiplayer (FU3, 2026-10-07).** The authority runs fuel burn, cooking and smoke in one shared machine phase. A joined client never runs that sweep. When a joiner breaks, lights or puts out a campfire it sends the one block edit; the server runs `campfire::on_block_edit` on it — the rule the client's own break and light arms run (`cleanup_campfire`, `smoke_on_light`) — clearing a broken fire's smoke and spilling what was cooking, raising a smoky fire's pillar from the server's own campfire state, and broadcasting the cells. (The client used to send the campfire plus up to six pillar cells; the server's 4-edit budget refused three, and the refused smoke floated in the shared world for good, untargetable.) **A joiner's own pillar clear is skipped too (FU4b, L5):** a joined client whose edits reach the server breaks a campfire with `campfire::cleanup_campfire_keep_smoke` (the entry removed and the cook slots spilled, the smoke cells left), so a refused break (reach, plot) cannot leave a restored fire with no smoke on its screen; the server's derived clear arrives as block changes. **C3b-2 (v79):** a joiner's fuel, raw-food and cooked-pickup clicks are requests the server applies to its real campfire (§ shared containers above, "composters, drying racks, campfires…"), and every joiner sees the fire's fuel, smoke and cooking slots.

**Block drops** (Wave 27 additions):

- **Gravel → Flint at 15%** (per break). Deterministic per (tick × position). 85% chance still drops gravel itself.
- **Oak Leaves → Oak Leaves at 100%** on direct break. (Default `mine_drop` already returned the block; behaviour confirmed.) Leaf decay still drops nothing in the current code — a 25% decay-drop is in scope for a future polish phase but did not ship in Wave 27.

### 3.11 Items Added by Campfire (Wave 27)

| Item | Source | Use |
|---|---|---|
| **Flint** (material) | 15% drop from gravel | Recipe ingredient for Flint and Steel |
| **Flint and Steel** (tool) | 1 Flint + 1 Iron Ingot (1×2 vertical) | Instant campfire ignition; 65 durability |
| **Campfire** (block, unlit) | 3 sticks + 3 logs + 3 sticks (3×3) | Place + fuel + ignite to cook |

### 3.12 Campfire Extensions (Wave 28 — Spec 18)

Three independent additions to the campfire:

**Smoke signal pillar.** Burning leaves (any species) grants 60 machine steps (12 s) of smoke per leaf added. While the campfire is lit AND smoke_ticks > 0, a 6-block-tall pillar of `CAMPFIRE_SMOKE` (id 45) is rendered above the campfire — a non-solid, transparent, grey block visible from a long way off. Use case: a "I'm here!" signal for friends. The pillar is managed entirely by the campfire tick; on `campfire::cleanup_campfire` (called when the campfire block is broken or destroyed), the pillar is cleared.

**Berry bushes (0.11.0).** Sow one Berries item on the top face of tilled soil. Planting takes precedence over eating even when hungry. The normal crop clock advances three stages. A ripe harvest gives two or three berries and leaves stage two to regrow. Breaking an immature bush clears the stem. Pick Block selects berries at every stage. Harvesting retains the rooted bush’s ownership. Only bushes on tilled soil enter the hoe reading and blight calculations. The ten existing Places census entries remain unchanged.

**Corn — new crop.** One rooted cell. Ripe corn reaches 1.8 blocks when there is clear air above. Aiming at the upper leaves targets the same plant. 4 growth stages (`CORN_STAGE_0..3` = ids 46..=49). Planted from `CornSeeds` on tilled soil; mature drops 2–3 `Corn` + 1-3 `CornSeeds` (wheat-style separate-seed pattern so the player can sustain a plot without grinding for seeds). Corn uses the same per-plant clock as the other Tier 1 crops (§3.9).

**Bakeable vegetables at the campfire.** `Potato → BakedPotato`, `Carrot → BakedCarrot`, `Corn → BakedCorn` (display "Corn on the Cob"). Each slot needs the same 200 machine steps as meat (§3.10). Food values: Raw Corn 2.0, Baked Potato 5.0, Baked Carrot 4.0, Baked Corn 5.0. Closes the loop between Wave 26 farming (raw harvests) and Wave 27 cooking (campfire as the workstation).

**Mob behaviour — heat-aware beacon (Spec 18).** Replaces the lazy "fire deters mobs" Minecraft trope. Mobs see smoke + glow from a lit campfire and walk toward it from up to 12 blocks away. At the heat boundary (radius scaled by fuel: 2 blocks at 200 fuel → 6 blocks at 4800 fuel, log2 curve clamped) they hold position for ~10 s, then lose interest. Hostile-mob priority: a player closer than the campfire while a hostile mob is investigating switches the mob to Chase. The fire is a beacon — it tells the world where you are, but heat holds them at a distance.

**Items added (Wave 28):**

| Item | Source | Use |
|---|---|---|
| **Corn Seeds** (material) | Drops from mature corn (1-3 per harvest) | Plant on tilled soil → corn |
| **Corn** (material) | Drops from mature corn (2–3 per harvest) | Eat (2.0 HP) or bake at campfire |
| **Baked Potato** (material) | Potato in campfire cook slot | Eat (5.0 HP) |
| **Baked Carrot** (material) | Carrot in campfire cook slot | Eat (4.0 HP) |
| **Corn on the Cob** (BakedCorn material) | Corn in campfire cook slot | Eat (5.0 HP) |

---

## 4. Crafting System

### 3.13 Villages & Villagers (Spec 19)

Procedurally placed villages dot Plains and Forest biomes — roughly one
per `VILLAGE_GRID = 32`-chunk cell, biome-gated, deterministic on
`hash(world_seed, grid_x, grid_z)`. Each village has 3–6 cobblestone
houses (planks roof + bed + ceiling torch + inward-facing door), a
cobblestone well around a 1×1 water source, and a Spec 17 lit campfire
on a 5-block cross-shaped cobblestone hearth.

**Villager mob** (`MobType::Villager`): passive, 1.85 m bipedal, 20 HP,
brown-robe humanoid texture set. **Drops nothing on death** — Spec 19
anti-farming decision; reputation is the only currency for "is the
village happy with me." Right-clicking within 4 blocks opens the
dialogue overlay (Spec 19 phase 5).

**Anti-grief swing-gate**: the first swing on a villager within any
rolling 30-second window deals no damage and toasts "Careful — that's a
villager. Hit again to attack." Subsequent swings within the window
damage normally. Per-player (`PlayerSlot.last_villager_warn_tick`); the
kill-rep penalty (next section) has its own separate 30 s cooldown.

**Profession** (`villager::Profession`): one of `None`, `Farmer`, `Cook`,
`Carpenter`, `Blacksmith`, `Librarian`. Villagers spawn `None` and bind
to the first unclaimed workstation block within 3 blocks of where they
stand. Workstation table: `TilledSoil → Farmer`, `Campfire → Cook`,
`CraftingTable → Carpenter`. Blacksmith + Librarian register their
workstation hooks but wait on Furnace + Bookshelf blocks shipping.
Claim is sticky until the block is destroyed (`release_orphan_claims`).

**Quests** (`quest::Quest`) — three flavours: `Fetch { item, count }`,
`Make { item, count }`, `Kill { mob, count }`. Each profession has a
hand-tuned pool (4 entries for Farmer, 3 each for Cook + Carpenter,
2 each for Blacksmith + Librarian) with reward sats + reputation. The
dialogue offer is deterministic per `(tick, villager_id)` seed.

Dialogue modes (Spec 19 phase 7):
- `Offer` — Accept / Decline / Close.
- `InProgress` — Close only, with `(have/need)` progress on the offer.
- `ReadyToTurnIn` — Turn-in button consumes Fetch/Make resources,
  awards items + reputation + (sandbox-mocked) sats.

Decline = 5-minute per-villager cooldown so the kid can't spam-reject.

**Knight** (`MobType::Knight`, Spec 19 phase 8): sole village
defender (replaced the Iron Golem in HP-4/HP-6). Auto-spawns when a
village has ≥3 claimed villagers and ≥5 houses;
cap = `max(1, claimed_villagers / 10)`. AI state
`Guard { home_x, home_z }` patrols within 14 blocks of the anchor;
the guard-combat tick runs every tick, finds nearest hostile mob within
20 blocks, deals 7 damage per swing (20-tick cooldown) when within 1.8
blocks. Drops on death motivate raids on enemy villages (Tier 3 PvP)
without enabling grief-grinding (long respawn gates that).

**Reputation** (`reputation::Reputation`, Spec 19 phase 9): per-
player-per-village `i16` ledger clamped to `[-100, +100]`. Tiers:
Hostile ≤ -50, Wary [-50, -10], Neutral [-10, 10], Friendly [10, 50],
Beloved > 50. Quest completion adds the reward's `reputation` (5–20
typically); killing a villager subtracts 25 once per 30 s per player
(rage-loops cost rep once, not per kill). Natural decay drifts every
entry one point toward zero per in-game day. The tier's
`reward_multiplier` (Hostile 0× → Beloved 1.25×) is wired in but the
dialogue path doesn't apply it yet — future polish.

**Village Bell** (`block::VILLAGE_BELL`, id 50, Spec 19 phase 10):
craftable marker. Recipe is a 3-tall, 1-wide column: IronIngot top,
Stick middle, OakPlanks bottom → 1 Village Bell. Placing one registers
it in `World.village_bells`.

**Wandering Villager** (`MobType::WanderingVillager`): rare-spawn
drifter. `tick_wanderer_migration` spawns one near each unclaimed bell
every 30 s, steers nearby wanderers toward the closest bell, and on
arrival (< 2.5 blocks) despawns the wanderer and spawns a regular
Villager + registers the bell as a village anchor. Player-founded
villages enter the same code paths as procgen ones from there.

**Save format**: village state lives in `WorldSave` as
`village_anchors: Vec<SavedVillageAnchor>`,
`populated_villages: Vec<(i32, i32)>`, and `village_bells: Vec<[i32;3]>`.
Quest state + per-villager profession + reputation are intentionally
transient on alpha — workstation claims rebuild from world state on
load; the kid loses any in-flight quest on save/quit, which is fine for
playtest while we figure out whether persistence here adds value or
just complicates the kid's mental model.

**Villagers across a reload (the `populated_villages` rule).** Ordinary
villagers are never saved (only an engaged quest giver is, by
`quest_npcs`), but the `populated_villages` mark that stops
`spawn_initial_villagers` giving a village a second cohort is. Before the fix a
visited village therefore stood empty for good after its first reload (no
claimed workstations, no Knights, nobody to raid). The rule now: on every
world load, after `quest_npcs::restore`, `village_gen::forget_unattended_villages`
keeps a village's mark only if a living restored quest giver stands within 64
blocks of its anchor, and drops every other mark. The once-a-second sweep then
gives each dropped village a fresh cohort the first time its anchor chunk is
loaded (once per session: the sweep marks the cell again), and a village
whose quest giver came back keeps its mark so that giver gets no second cohort
beside it. The call sits at all three load paths: `chunk_stream::begin_load`
(solo and hosted-by-this-client), `GameServer::initial_load` (dedicated and
lent-world servers) and the PWA resume in `game_loop`. No save-format change.

### 3.14 Farming — Tier 1.5 (Processed Economy)

> **Status (2026-05-21):** Tier 1.5 DELIVERED on main, foundation
> `docs/foundations/2026-05-14-farming-tier-1.5-processed-economy.md`.
> Workstation framework + Furnace + Mill + Oven + Aging Rack ship as
> block-entities; all sourcing crops (sugarcane, sugar beet, beetroot,
> pumpkin, berries) + animal products (eggs, milk via Bucket) ship as
> `MaterialId` variants. Recipe ladder consumes `complexity_tier` +
> `food_value` + `trade_value` on `Item`. Phase 13 (playtest)
> is the remaining gate.

Tier 1.5 turns the Tier-1 till→plant→harvest loop into an **economy**:
more sourcing inputs, processing workstations, multi-step recipe
chains, and a value ladder tagged with `complexity_tier`. Every food
item carries:

- `food_value(&self) -> Option<f32>` — HP per bite (None = not edible).
- `complexity_tier(&self) -> u8` — number of processing steps from raw
  inputs (0 = raw drop, 1 = single workstation, 2 = two-step recipe,
  etc.). Drives `trade_value` defaults.
- `trade_value(&self) -> Option<u64>` — internal sats equivalent.
  Default scales from `complexity_tier` (T0 = 1, T1 = 3, T2 = 8 …);
  recipes that should diverge from the default are hand-tuned in
  `item.rs::trade_value`. Server-operator overridable per Spec 6 §13.

**New sourcing crops** (Tier 0–1 raw drops):

| Crop | Stages | Source | Yields |
|---|---|---|---|
| Sugarcane | 4 | water-adjacent (Tier-1 papyrus-style placement) | 1–2 cane on mining mature; replants stage-0 |
| Sugar Beet | 4 | tilled-soil plant from `SugarBeetSeeds` | 1–2 sugar beet + 1–2 seeds |
| Beetroot | 4 | tilled-soil plant from `BeetrootSeeds` | 1–2 beetroot + 1–2 seeds (UK English: distinct cultivar from Sugar Beet) |
| Pumpkin | 4 | tilled-soil plant, vine-grows adjacent block | 1 pumpkin (block) on stem maturity |
| Berries | bush | shrub variant, hand-harvest | 2–3 berries at maturity, then regrowth |

**Animal products**:

- `Bucket` (item) — crafted 3 iron in V-shape. Right-click on cow → `MilkBucket`. A refused milk or shear (the cow isn't ready, the wool is growing back) does not eat the click: it shows its toast and falls through to the next right-click interaction as if the mob were not there, with no cooldown, so a bucket aimed at water beside a cow just milked still fills (`local_mob_click::MobClick::eats_click`, FU2 2026-10-07; the arm order and the refusal rule are the pure `local_mob_click::plan_right_click`, FU4b — Lead attach, feed, milk / shear, where a refused milk or shear is `MobArm::Refused` and fires no mob arm, so a tethered cow just milked is not untied; the later arms (tame, pack, mount, detach, villager / pet) are still decided in `game_loop`; a joined client's refusal already took a 16-tick cooldown on the server's `NotYet`, unchanged).
  Milking, shearing and offering a companion its taming food act **only on a
  right-click** (the place gesture pressed, the cursor captured, off the
  8-tick place cooldown — `local_mob_click::right_click_ready`, the gate every
  other right-click branch has). Bug fixed 2026-10-07 (review D2b B1): those
  three ran in the per-frame player loop with no gate, so a bucket or shears
  held with a ready cow or sheep in the crosshair milked / sheared it with no
  click, companion food rolled a tame — and was eaten — every frame (~3 rolls
  a tick) until one landed, and a not-ready cow or shorn sheep in the cone
  swallowed every later right-click (a bucket couldn't fill at water there).
- `Egg` — chicken passive lay (timed drop near the chicken).
- `MilkBucket` — drink restores 4 hunger + clears negative status (matches Minecraft baseline).
- `WaterBucket` / `LavaBucket` (Buckets MC-parity, 2026-06-22) — an empty
  `Bucket` right-clicked on a liquid **source** block fills it (flowing liquid
  can't be bottled, matching Minecraft); right-clicking a filled bucket empties
  it into the AIR cell against the clicked face, registering a new liquid source
  there and returning the empty `Bucket`. Water emptied beside lava freezes to
  obsidian via the lava sim. The fill/empty *rules* live as pure, unit-tested
  functions in `bucket::{fill_result, empty_result}` (mirroring the
  `papyrus`/`rubber` interaction pattern); the world/inventory orchestration is
  in the block-interaction handler. A Mirror joiner's bucket fill goes through
  the server's use checks. Survival mining cannot clear either liquid, even
  when the aim ray stops on lava or an empty bucket highlights a source.
  Creative retains its instant break where the ray hits a liquid.
  **The empty bucket aims with its own ray (FU4b, 2026-10-07; FU3 verify M3).**
  The ordinary aim ray (`raycast::cast_ray`: mining, placing, combat) passes
  through water, so before this fix a bucket could never target the pond it
  was meant to fill — only lava — and The Plumber Trial could not be finished.
  An empty bucket now casts `raycast::cast_ray_fluid`: the first WATER or LAVA
  **source** cell within reach (a flowing cell is passed through, as water is
  for every other item; a wall, plant or gate still stops the ray, so it can't
  fill through one) and `GameState::try_bucket_fill` fills from it, on every
  path (single-player, a host's seats, a joiner, whose fill is the same block
  edit as ever). It runs after every mob arm, so a ready cow still milks.
  Every other item keeps `cast_ray`; a FULL bucket's pour still targets the
  solid block behind the water. `target_block` (highlight, mining) is
  unchanged.

**Processing workstations** (block-entities on the shared workstation
framework introduced in Spec 19 §"Furnace" cross-reference):

| Workstation | Block ID | Recipes |
|---|---:|---|
| Furnace | 59 (unlit), 60 (lit) | **Ore-only** post-Spec-29 (2026-05-21). Smelts RawIron → IronIngot, Copper → CopperIngot, Tin → TinIngot. Iron ore smelting was a BRIDGE in `crafting.rs` — removed when Furnace landed. Fuel ladder mirrors the Campfire. **Food cooking lives at the Campfire** (Spec 17) — raw meats no longer smelt in the furnace following the tester's playtest call to align with Minecraft's workstation roster. |
| Mill | 108 | Wheat → Flour. Sugar Beet → Sugar. Sugarcane → Sugar. |
| Oven | 109 | Flour + Egg + Milk → Dough → Cake. Pumpkin + Sugar → Pumpkin Pie. Berries + Dough → Berry Pie. Bread baking lifts here from the crafting table when the player has an Oven (still craftable at the table for kitchenless play). |
| Aging Rack | 110 | Time-based: Milk → Cream → Butter → Cheese. Real-time recipes — the "set and come back later" depth mechanic; aging tick uses the same block-entity progress model as Campfire fuel-burn. |

**Recipe ladder** (~20 new entries spanning intermediate → finished
food). Selected examples — full table in `crafting.rs::ALL_RECIPES`:

| Recipe | Inputs | Workstation | Tier | Food | Trade |
|---|---|---|---:|---:|---:|
| Flour | 1 Wheat | Mill | 1 | — | 3 |
| Sugar | 1 Sugar Beet OR 1 Sugarcane | Mill | 1 | — | 3 |
| Dough | 1 Flour + 1 Egg + 1 MilkBucket | Crafting table | 2 | — | 8 |
| Cake | 1 Dough + 1 Sugar + 1 Butter | Oven | 4 | 12 HP | 60 |
| Pumpkin Pie | 1 Dough + 1 Pumpkin + 1 Sugar | Oven | 3 | 8 HP | 30 |
| Beetroot Soup | 6 Beetroot + 1 Bowl | Crafting table | 2 | 6 HP | 12 |
| Butter | 1 Cream (3 in Aging Rack) | Aging Rack | 3 | 1 HP | 18 |
| Cheese | 1 Butter (4 in Aging Rack) | Aging Rack | 4 | 3 HP | 40 |

The value ladder rewards multi-step crafting: a Cake's 60 sats vs.
3 sats of raw Wheat is the **20× crafting premium** that sustains the
hunter → cook → vendor commerce loop documented in §6.2.1.

**`Bowl` material**: 3 OakPlanks U-shape → 4 Bowls. Required for soup-
type recipes (Stew, Beetroot Soup); reusable across cooking tiers.

**No Bitcoin economy hook in Tier 1.5 itself.** Trade values are the
spec-default ladder; whether a server pays sats per trade-value unit
is the server operator's call under Spec 6 §13 (`sats_per_unit`).

**Save format**: workstation block-entities serialise via the
`BlockEntityData` tagged enum (Spec 02 §"Block Entity Data") — Furnace,
Vendor, Mill, Oven, Aging Rack all carry their progress state in
`World.block_entities` and survive save/load.

### 4.1 Recipe Types

**Shaped recipes**: The arrangement of items in the crafting grid matters. A pickaxe requires three materials across the top row and two sticks down the middle.

```
Grid pattern (pickaxe):
[stone] [stone] [stone]
[     ] [stick] [     ]
[     ] [stick] [     ]
```

Shaped recipes can be mirrored horizontally by default (unless flagged as non-mirrorable). Position within the grid is relative — a 2x2 recipe works anywhere in a 3x3 grid.

**Shapeless recipes**: Only the ingredients matter, not the arrangement. Example: combining a mushroom, a bowl, and a flower in any arrangement produces mushroom stew.

### 4.2 Recipe Data Model

```rust
enum Recipe {
    Shaped {
        pattern: Vec<Vec<Option<Ingredient>>>,  // 2D grid, row-major
        result: ItemStack,
        mirrorable: bool,                        // Default: true
    },
    Shapeless {
        ingredients: Vec<Ingredient>,
        result: ItemStack,
    },
    Smelting {
        input: Ingredient,
        result: ItemStack,
        smelt_time: f32,      // Seconds. Default: 10.0
        experience: f32,      // XP granted on extraction.
    },
}

enum Ingredient {
    Item(ItemId),
    Tag(TagId),   // e.g., "genesis:planks" matches any wood plank type
}
```

**Tags** (item groups) allow recipes to accept any item in a category. "Any planks" for crafting sticks, "any wool" for beds. Tags are defined in the item registry and are plugin-extensible.

### 4.3 Crafting Grid Sizes

| Context | Grid Size | Available |
|---|---|---|
| Player inventory | 2x2 | Always, via inventory screen. |
| Crafting table | 3x3 | When interacting with a placed crafting table block. |

**Crafting flow**:

1. Player places items in the crafting grid.
2. The crafting system scans the recipe registry for a match.
3. If a match is found, the result appears in the output slot (ghosted until taken).
4. Taking the output item consumes one of each input ingredient. If ingredients remain, the output repopulates for continuous crafting.
5. Closing the crafting interface returns all input items to the player's inventory (or drops them if inventory is full).

### 4.4 Recipe Registry

The recipe registry is a global, indexed data structure optimised for fast lookup:

- **Primary index**: By result item (for recipe book lookups: "how do I craft X?").
- **Secondary index**: By ingredient set (for grid matching: "what can I craft with these items in this pattern?").

Plugins register recipes during world initialisation. Recipes can be added, removed, or overridden by plugins. Recipe IDs are namespaced (`genesis:wooden_pickaxe`, `myplugin:custom_sword`).

### 4.5 Furnace / Smelting

The furnace is a block entity with three slots: input, fuel, and output. **Spec 29 (2026-05-21)** narrowed its role to **ore smelting only** following the tester's playtest: the campfire (Spec 17) is the canonical cooking station, and the furnace + campfire have no overlap.

**Smelting process**:
1. Right-click the furnace block to open its UI.
2. The screen shows the player's **whole inventory** (bag and hotbar) under the furnace's three slots, the way the chest screen does. Click an item to send it where it belongs: a smeltable (raw iron / copper / tin) goes to **Input**, fuel (coal / planks / logs / sticks / leaves) to **Fuel**. A click moves 1; shift-click moves the whole stack, and a "Move whole stacks" switch on the screen does the same where there is no Shift (touch, controller). Click **Input**, **Fuel** or **Output** to take its contents out into the inventory (Output is take-only). **The screen draws as the inventory does (pt1124):** every slot, the three furnace slots and all 36 inventory slots, is the shared slot (`craft_ui::draw_item_slot`: the item's icon, its count and durability bar, its name on hover), not a text label; a stack the furnace would take has a blue (smelt) or orange (fuel) edge, which is `route_stack`'s answer. All four inventory rows are always on the screen: the panel is as tall as the window (a scroll area that does not shrink to an earlier measurement, so the hotbar row is never clipped) and scrolls when the window is shorter than it. Click behaviour is unchanged.
3. The furnace burns fuel and smelts the input item over the defined `smelt_time`.
4. Default smelt time: **10 seconds** (200 ticks at 20 TPS).
5. The output item appears in the output slot. If the output slot is full or contains a different item, smelting pauses.
6. Use **Close**, the inventory binding or **Esc**. On a short screen scroll to
   the bottom row of the bag. The Close control stays above the scrolling body.
   **What the screen says and does (2026-11-25, `furnace_ui`, `furnace`).** The slots name the item as the inventory does ("Raw Iron", "Oak Planks"), never a Rust debug name or a registry id. **The whole inventory is the source** (pt1124; the old screen loaded only the item selected on the hotbar, said nothing when it refused, and a tester gave up the fuel test): a click on an inventory stack goes through `furnace::route_stack`, the one routing rule: only smeltable goes to Input, only fuel to Fuel, an item that is both goes to Input unless Input cannot take it (holds another material, or is full), then Fuel; an item that is neither is refused ("That can't be smelted or burned"). Smeltable stacks are tinted blue and fuel stacks orange. A click on Input or Fuel takes the contents back (`furnace::TAKE_BACK`); Output takes. The old "load from the selected hotbar item" path is gone, so there is one way. A click that moves nothing says why for three seconds and sends nothing: "That can't be smelted" (Input, not an ore), "That won't burn" (Fuel, not a fuel), "That slot is empty", "The Input/Fuel slot holds something else: take it out first", "The Input/Fuel slot is full", "There is nothing there to take", "Your inventory is full" (a take from Output, Input or Fuel when not even one unit fits: no free slot and no stack of it with room). `click_refusal` is pure and a test pins that it names a reason exactly when `apply_slot_click` returns `NoOp`. Taking from Output fires the Trials `SmeltItem` event only after the take really moved something (local and joined alike), so a full bag earns no smelting credit. Known gap (review 3 item 9, not fixed): a joined take is credited on its prediction, so when two joiners click Output for the last ingot before either sees the other's take, both are credited and the server's correction takes back the loser's ingot but not its credit (the fix: credit a joined take on the confirmed transfer, or reconcile the event when the prediction is reversed). The fuel bar reads "burning: N s left" (20 ticks a second). The panel is as tall as the window and scrolls on a short window (0.2.42 fix: an egui Area gives its content last frame's size, and 400 points on its first frame, so a scroll area that only filled the room it was given stayed 400 tall and cut the hotbar row off at y 420 of a 720 window; the panel now claims the window's height, and the layout test counts only slot rows painted whole inside their clip). No packet shape or save change: the click is still `ContainerClick::Furnace { kind, mode, from }`, whose last field was the held hotbar slot (0..9) and is now any inventory slot (0..36) or `TAKE_BACK` (255). The two builds would predict different moves from the same click, so the meaning change is protocol 102 and a 0.2.41 peer is refused at join (Spec 04 v102).
7. **Mining the furnace spills its contents.** Breaking a furnace block spawns every
   item in its input, fuel, and output slots as item-drop entities and removes the
   block-entity outright — the cell is genuinely empty afterward. (Fixed 2026-07-07:
   the cleanup path existed but had no caller, so mining silently destroyed the
   contents *and* left the block-entity orphaned in the world map; placing a fresh
   furnace at the same cell then resurrected the old contents — the "ghost iron"
   class of bug. Mirrors the chest break-cleanup path exactly.)

**Fuel values** (burn time per item):

| Fuel | Burn Time | Items Smelted |
|---|---:|---:|
| Wooden plank | 15s | 1.5 |
| Stick | 5s | 0.5 |
| Coal | 80s | 8 |
| Block of coal | 800s | 80 |
| Lava bucket | 1000s | 100 |
| Blaze rod equivalent | 120s | 12 |

**Furnace variants**: Blast furnace (2x speed for ores, half fuel efficiency), smoker (2x speed for food). Both are defined as separate block types with modified `smelt_time` multipliers.

### 4.6 Recipe Discovery and Display

**Recipe book**: A UI panel accessible from the inventory screen showing all recipes the player has "unlocked."

- Recipes unlock when the player picks up any ingredient for that recipe (matching Minecraft's advancement triggers).
- Unlocked recipes can be clicked to auto-fill the crafting grid (if the player has the ingredients).
- Explore and the Recipe Book match names by case-insensitive substring. A search for the whole word `wood` used to miss Oak Log and Oak Planks. It now also matches all species’ logs, planks, fence posts and wooden building variants, Oak Sign and the three log materials. Recipe search uses the output and keeps the existing catalogue order. It spans tabs and narrows any active “show uses” list. Explore keeps its category filter and remains read-only in Survival.
- A green recipe now also says **Ingredients in bag**. The label checks the ingredients for that output. For example, a birch log supplies Birch Planks and does not light up Oak Planks. Choosing the row opens the guide. Grid size and room for the result are separate checks.
- Server authoritative: the unlock state is stored per-player in the server's player data.

**Divergence from Minecraft**: Axe'n'Stax shows **all recipes** by default (togglable). New players should not feel lost. The "unlocked" state controls a "new!" indicator, not visibility. This is a deliberate accessibility improvement — Genesis (the 12-year-old) already knows most recipes from Minecraft, but new players should not need a wiki open in another tab.

### 4.7 The Hand Lantern and Carried Light (off-hand plan slice 4, 2026-11-13)

**The block.** `LANTERN` (block id 380, `lantern.rs`) is one id that is held, placed and hung: an `Item::Block`, so it
sits in either hand, a chest or the creative inventory like any block, and drops itself. Placed, it gives **light 15**
(`BlockRegistry::light_emission`; the torch stays 14 and the paper lanterns 12), so a lantern lights one block further
than a torch. It is non-solid and transparent, like a torch (you walk through it), and it is broken in about a third of a
second by hand.

- **Stand or hang.** Placing it on the top of a block (or a side face) stands it on the floor of its cell; clicking the
  **underside** of a block hangs it from the ceiling of its cell on a short chain. The difference is one state bit
  (`meta::state` bit 0) that `placement_meta::placement_meta` stamps, a joiner's placement carries in its `BlockChange.meta`,
  and the mesher reads to pick the standing or the hanging shell (`lantern::model_key`).
- **Support (pt1124).** A standing lantern needs the block below it and a hanging one the block (or lantern) above
  it; a torch needs the block it was placed against (a torch placed before review 11, or against a block that holds
  nothing, needs any solid neighbour). When that goes, by any cause (a break by any seat, a blast, a piston, a fall,
  fire), the block drops as its item within a fifth of a second, and a chain of hanging lanterns follows one link at a
  time. One rule for all of them: Spec 02 §1.3 "Support". A lantern clicked onto a block's side is stamped standing,
  so with nothing under it it drops at once.
- **Recipe (workbench).** An iron ingot over a torch over an iron ingot, a vertical column, makes **1 lantern**. A
  three-tall column does not fit the 2x2 player grid, so it is workbench-only; the recipe book card says so
  (`crafting_catalogue`, usage line: hold it for light, put it down, or click the underside of a block to hang it).
- **Look (Spec 03 §5.10).** A small sub-voxel model (a dark iron frame, a grey cap, a warm yellow core between four
  corner posts, and a bail), painted from existing texture layers only: the web build's array is exactly full at 512
  layers. In a hand and on the ground it is drawn as that small model, not as a flat sprite or a cube; a slot shows a drawn
  lantern icon, and a framed one is the small cube. Carried, it hangs by its handle from a slightly raised hand
  (Spec 03, `hold_pose`).

**Carried light (presentation only).** A light held in either hand lights the world round its holder, for every player
who can see it.

- **Sources.** A block by its `light_emission` (torch 14, lantern 15, a paper lantern 12, a lit lamp, lava, fire and
  every other emitter, with no list to keep), and the two handheld materials: **Sparkler 12** and **Flare 15** (the Flare
  keeps its existing use). The local player's two hands, and every other visible player's main hand and off-hand from the
  avatar wire (`PlayerState.held_*` and `off_*`), so nothing new is sent.
- **Rule.** The surface's block light is the **max of the voxel block light and the carried light**, and the existing
  light rule runs on that: a carried light lights a dark cave, never dims a lit place, and does not add up with another
  light (the brightest wins). It falls off **one level per block** of distance, like voxel light. It lights terrain,
  mobs, other players' avatars, dropped items, and your own first-person hand and held item.
- **Limits.** At most **8** lights per camera, the nearest to the camera first (a hand that holds a light is one light,
  at that hand: 0.4 block out to its own side and 0.8 up from the holder's feet, turned with the holder). There is no mob-spawn, crop-growth
  or any other simulation effect (those read the voxel arrays, which are untouched) and no remesh. A carried light is
  not blocked by walls, so it can glow faintly through a thin wall: accepted.

---

## 5. Tool System

### 5.1 Tool Tiers

| Tier | Material | Durability | Mining Speed Multiplier | Mining Level |
|---|---|---:|---:|---:|
| Wood | Planks | 59 | 2.0 | 0 (stone-tier blocks) |
| Stone | Cobblestone | 131 | 4.0 | 1 (iron ore) |
| Iron | Iron Ingots | 250 | 6.0 | 2 (diamond ore, redstone) |
| Diamond | Diamonds | 1561 | 8.0 | 3 (obsidian) |
| Satori | Satori (rare, deep) | 2031 | 9.0 | 4 (top tier) |

**Mining level** determines which blocks can be harvested (drop items). A block with mining level 2 (e.g., diamond ore) requires at least an iron pickaxe. Lower-tier tools still break the block (at hand speed) but drop nothing.

Satori is the **top tier** — it sits above diamond in both gameplay progression (tool durability + mining speed + level) and rarity (the game's Bitcoin-themed gem, with no sats value — see §3.8 and `docs/spec/06-bitcoin-integration.md §2.2c` for vein generation). Acquiring Satori-tier gear is a real commitment: Satori only drops from pure-deepslate at depth, in deterministic veins, with exposure decay on exterior surfaces.

### 5.2 Tool Types and Effectiveness

| Tool Type | Effective Against | Special Action |
|---|---|---|
| Pickaxe | Stone, ores, metal blocks, brick, concrete | None (core mining tool). |
| Axe | Wood (logs, planks), pumpkins, melons | Strip logs (right-click on log). |
| Shovel | Dirt, sand, gravel, clay, snow | Create path blocks (right-click on grass). |
| Hoe | N/A (not a mining tool) | Till dirt/grass into farmland (right-click). |
| Sword | Not a mining tool (1.0x speed on all) | Melee combat (see section 6). |
| Shears | Leaves, wool, cobwebs, vines | Harvest blocks that normally drop nothing or different items. |

Using the wrong tool type on a block uses hand speed (1.0x). The tool still takes durability damage (1 point per block broken with wrong tool, same as correct tool). **Divergence from Minecraft**: In Minecraft, swords take 2 durability on block break. Axe'n'Stax unifies this to 1 for simplicity.

### 5.3 Tool Durability

- Each block broken with the correct tool type costs **1 durability**.
- Each block broken with the wrong tool type costs **1 durability** (discourages using swords to mine).
- Each melee attack with a tool costs **1 durability** (swords cost 1, other tools cost 2 on attack).
- When durability reaches 0, the tool breaks and is removed from inventory (with a breaking sound + particle effect).
- Durability is displayed as a colour bar on the item icon (green -> yellow -> red -> breaks).

### 5.4 Enchantment / Upgrade Hooks (Future-Proofing)

The tool system is designed with upgrade extensibility in mind, even though enchantments are not in the initial alpha:

```rust
struct ToolData {
    tier: ToolTier,
    tool_type: ToolType,
    durability_current: u16,
    durability_max: u16,
    upgrades: Vec<ToolUpgrade>,  // Empty in alpha. Future: Efficiency, Unbreaking, etc.
}

struct ToolUpgrade {
    upgrade_id: UpgradeId,   // "genesis:efficiency"
    level: u8,               // 1-5
}
```

The mining speed formula will incorporate upgrades:

```
effective_speed = base_speed * tool_tier_multiplier * (1.0 + efficiency_level * 0.3)
```

The durability damage formula will incorporate durability upgrades:

```
// Unbreaking: each durability event has a chance to not consume durability
if random() > (1.0 / (unbreaking_level + 1)) {
    // No durability consumed this hit
}
```

These hooks exist in the data model from day one so that plugins can add enchantment-like systems immediately.

### 5.5 Tool-Specific Actions

Right-click (use) actions for tools:

| Tool | Target Block | Action | Result |
|---|---|---|---|
| Hoe | Grass / dirt (top face) | Till | Converts to tilled soil. -1 hoe durability. |
| Shovel | Grass | Path | Converts to path block (0.9375 blocks tall). |
| Axe | Log | Strip | Converts to stripped log variant. |
| Stick | Unlit fueled campfire | Friction-ignite | Hold right-click 5s — 70% chance to light the campfire; stick consumed either way (Wave 27, Spec 17). |
| Flint and Steel | Unlit campfire | Instant ignite | Lights instantly if fueled; -1 durability per strike (65 uses); refuses with toast on unfueled (Wave 27, Spec 17). |
| Shears | Sheep (entity) | Shear | Drops wool, sheep becomes "sheared" variant. |

These actions are defined in the tool's registered `UseHandler` and are plugin-extensible. New tools with custom right-click behaviours can be registered by plugins.

---

## 6. Health and Combat

### 6.1 Health Points

| Parameter | Value | Notes |
|---|---:|---|
| Max HP | 20 | Displayed as 10 hearts (2 HP per heart). **T7 planned**: dynamic 4-12 capacity — see §6.2 callout. |
| Natural regeneration rate | 1 HP / 4 seconds | Only when hunger is >= 18 (9 full shanks). |
| Rapid regeneration | 1 HP / 0.5 seconds | When hunger is exactly 20 (full). |
| Starvation damage | 1 HP / 4 seconds | When hunger reaches 0. Floor per difficulty (§8.5 table, W2): Easy 10 HP, Normal 1 HP, Hard kills, Peaceful half a heart. |
| Respawn HP | 20 | Full health on respawn. |

### 6.2 Hunger / Stamina

| Parameter | Value |
|---|---:|
| Max hunger | 20 (displayed as 10 shanks) |
| Max saturation | Equal to current hunger level |
| Sprint threshold | Hunger > 6 (can only sprint if hunger > 6) |
| Regeneration threshold | Hunger >= 18 |

**Hunger depletion**: Actions cost hunger points (technically, saturation drains first):

| Action | Exhaustion Cost |
|---|---:|
| Sprinting (per metre) | 0.1 |
| Jumping | 0.05 |
| Sprint-jumping | 0.2 |
| Breaking a block | 0.005 |
| Taking damage | 0.1 per HP lost |
| Swimming (per metre) | 0.01 |

When exhaustion accumulates to 4.0, one saturation point is consumed (or one hunger point if saturation is 0). Exhaustion then resets.

**Food items** restore hunger, saturation, and HP. The full table + the
raw-meat poison risk model + the cooked-meat saturation differentiation
live in **§6.2.1 Food Values and Cooking Risk** below.

> **T7 changes — dynamic health + hunger capacity** (planned, not yet
> implemented). The fixed Max HP = 20 and Max hunger = 20 values above
> are replaced at T7 by a **dynamic capacity system**: both bars start at
> a smaller slot count (8/8 in the design proposal), with a range of 4
> (min) to 12 (max), drifting up or down based on diet (`diet_score` on
> consumed foods, with superfoods scoring high) and movement
> (`activity_score` from sprint / mining / combat). Display ratios will
> rescale accordingly. Until T7 ships, the fixed model in this section
> remains authoritative — no behaviour change for T1-T6.
>
> Full design: `docs/vision/farming-economy-long-run.md` §8.4. The
> `superfood: bool` and `diet_score: i8` per-item data fields are laid
> down from T1.5 (data-only); the runtime that consumes them ships
> alongside the status-effect runtime at T7.

> **Act-one trade tool.** Trade values are notional and not convertible (Spec 06, "Atoms and bits").

### 6.2.1 Food Values and Cooking Risk

> **Status (2026-05-18).** This subsection supersedes the small "example
> values" table previously in §6.2. The values + risk model are a
> deliberate redesign over the original Minecraft-clone numbers to:
> (a) align with real-world food safety (raw chicken is dangerous; raw
> beef is borderline-fine), (b) make cooking effort *meaningfully*
> better than raw (not just +66%), and (c) open commerce niches so
> beef-ranchers, chicken-farmers, and cooks each have distinct economic
> roles. Code currently ships the pre-redesign numbers from earlier
> waves; a foundation spec lands the implementation in a separate
> cycle. **The values in this section are the canonical target.**

#### Design principles

1. **Raw meat is edible but risky, varied by meat type.** Real-world
   parasite + bacterial risk maps onto a per-meat poison chance.
   Eating raw chicken is a coin-flip; raw beef is nearly always fine.
2. **Cooking is meaningfully better.** Eliminates poison risk; +50% HP
   over raw; substantially higher saturation. A cooked meal sustains a
   long mining session in a way raw meat cannot.
3. **Variety creates commerce.** Different cooked meats sit at
   different trade-value tiers so each producer + cook combination has
   a distinct economic niche. Cooking premium is **5–6× the raw
   value**, sustaining a hunter → cook → vendor commerce loop.

#### Raw meats — edible-but-risky safety net

Eating raw meat heals partial HP and rolls a poison chance. On a
poison roll, the player receives a 60-tick (3 s) poison effect via the
shared poison machinery (`PlayerCombat::apply_poison`). The
HP is still gained — the player absorbed the calories before the
bacteria took hold — but the toast `"Food poisoning!"` teaches the
lesson.

| Raw meat | HP | Saturation | Poison chance | Real-world rationale |
|---|---:|---:|---:|---|
| **Raw Beef** | 3.0 | 1.8 | 5% | Safest raw (steak tartare; farmed cattle have low parasite load) |
| **Raw Mutton** | 2.0 | 1.2 | 15% | Toxoplasmosis + cysticerci risk |
| **Raw Porkchop** | 2.0 | 1.2 | 30% | Trichinosis — historically *the* meat-cooking warning |
| **Raw Chicken** | 1.0 | 0.6 | 50% | Salmonella + campylobacter — coin-flip food poisoning |

**Rotten Flesh removed (2026-05-24).** A `RottenFlesh` desperation-food
row used to sit at the bottom of this table (1.5 HP / 40% poison, below
all four proper raw meats). The item was removed entirely in the
Fantasy-Roster Excision along with the Skeleton/Zombie roster that
sourced it (`docs/foundations/2026-05-24-fantasy-roster-excision.md`).

#### Cooked meats — the reward + saturation differentiation

Cooking eliminates poison risk and boosts both HP and saturation
(saturation = exhaustion budget; higher saturation means hunger ticks
down later). Saturation differentiation is where the *real* commerce
ladder lives — cooked beef sustains a long expedition; cooked chicken
is a quick refill.

| Cooked meat | HP | Saturation | Commerce niche |
|---|---:|---:|---|
| **Cooked Beef (steak)** | 6.0 | 12.0 | **Premium** — highest single-bite value, highest saturation. The export crop. |
| **Cooked Porkchop** | 5.5 | 10.0 | High value. Pigs grow fastest of the big meats — volume + quality combo. |
| **Cooked Mutton** | 5.0 | 8.0 | Specialty — sheep are slow-growing, but the wool side-product subsidises. Cheese-and-roast economy. |
| **Cooked Chicken** | 4.5 | 6.0 | Commodity — cheap, fast, lowest cooked value. The wheat of meat. |

**Cooking premium = 1.5–2× raw HP, but 5–10× raw saturation.** Saturation
is the load-bearing differentiator — players who only eat raw refill
their hunger constantly; players with cooked food set off on long
expeditions without snacking. Cooking's value compounds at scale.

#### Crop foods (Tier 1 + Tier 1.5 farming)

For completeness — Tier 1 ships as of Wave 26
(`2026-05-14-farming-system.md`); Tier 1.5 ships as of Wave 30
(`2026-05-14-farming-tier-1.5-processed-economy.md`).

The `complexity_tier` column counts processing steps from raw inputs
(0 = raw drop, 1 = one workstation step, 2 = two-step recipe, etc.) and
drives the `trade_value` default ladder. See §3.14 + foundation §6.

| Food | HP | Saturation | Complexity | Notes |
|---|---:|---:|---:|---|
| **Bread** | 5.0 | 6.0 | 1 | Crafted from 3 wheat. Staple food, kid-friendly survival arc. |
| **Carrot** | 3.0 | 3.6 | 0 | Edible raw; doubles as a seed when planted on tilled soil. |
| **Potato — raw** | 1.0 | 0.6 | 0 | Edible raw but low value; Baked Potato cooks at the Campfire (post-Spec-29 — see Spec 17). |
| **Baked Potato** | 5.0 | 6.0 | 1 | Campfire, 40 s. |
| **Baked Carrot** | 4.0 | 4.8 | 1 | Campfire, 40 s. |
| **Wheat** | — (inedible — bake it) | — | 0 | Not a food per Minecraft convention. Mill into Flour or craft to Bread. |
| **Wheat Seeds** | — | — | 0 | Not a food. Plant on tilled soil. |
| **Beetroot** | 1.0 | 1.2 | 0 | T1.5 raw root; primary input to Beetroot Soup. |
| **Beetroot Soup** | 6.0 | 7.2 | 2 | T1.5: 6 Beetroot + 1 Bowl. Not stackable while in bowl. |
| **PumpkinFood (raw)** | 1.0 | 0.6 | 0 | Eaten raw; primary input to Pumpkin Pie. |
| **Pumpkin Pie** | 8.0 | 9.6 | 3 | T1.5 Oven: Dough + Pumpkin + Sugar. |
| **Berries** | 2.0 | 1.4 | 0 | Hand-harvested from bush. |
| **Berry Pie** | 8.0 | 9.6 | 3 | T1.5 Oven: Dough + Berries + Sugar. |
| **Cake** | 12.0 (split across slices) | 14.4 | 4 | T1.5 Oven peak food: Dough + Sugar + Butter. |
| **Cookie** | 2.0 | 0.4 | 2 | T1.5 Oven: Flour + Cocoa or similar. |
| **Cheese** | 3.0 | 4.0 | 4 | T1.5 Aging Rack — real-time recipe (Cream → Butter → Cheese). |
| **MilkBucket** | 4.0 | 2.4 | 1 | T1.5 — clears negative status (Minecraft baseline). Empties bucket. |
| **Egg** | — | — | 0 | Not a food directly; input to Dough / Cake / Cookie / Pancakes. |

Crop foods carry **no poison risk** — agriculture is a controlled-
hygiene activity in a way mob meat isn't.

#### Other foods (existing)

| Food | HP | Saturation | Notes |
|---|---:|---:|---|
| **Golden apple** | 4.0 | 9.6 | Rare loot — see future progression spec |

#### Commerce ladder (trade-value tags — Tier 1.5 economy hook)

`trade_value` is the cross-economy lingua franca shipped in farming
Tier 1.5 (foundation
`2026-05-14-farming-tier-1.5-processed-economy.md` §6). The per-item
default ladder is computed from `complexity_tier`; specific recipes
hand-tune their value via `Item::trade_value`. Server operators can
override per item via `ServerEconomyConfig` (Spec 6 §13). For meats,
the target values are:

| Item | Raw trade-value | Cooked trade-value | Cooking premium |
|---|---:|---:|---:|
| **Beef** | 5 sats | **30 sats** | **6×** |
| **Pork** | 3 sats | 18 sats | 6× |
| **Mutton** | 2 sats | 12 sats | 6× |
| **Chicken** | 1 sat | 5 sats | 5× |
| **Bread** | 4 sats | n/a | — |

The 5–6× cooking premium is the commerce engine. A typical loop:

- **Hunter** kills cows, sells raw beef at 5 sats each.
- **Cook** buys cheap raw + fuels the furnace + sells cooked beef at 30 sats.
- **Market-stall vendor** rents space; takes a 2–5% slice on commerce.

Three actors trading from the same source meat, none of them
dominating. Add fence-protected chicken farms + brewery beer +
restaurant menus and you have a real medieval-village economic
ecosystem on top of the same Tier 1.5 workstation framework.

#### Effort gradient — pointing to future tiers

The Tier 1 numbers set up clean ladders for later content:

| Tier | What it adds | Net effect on the food economy |
|---|---|---|
| **T1 (current)** | Raw + cooked split | Risk gradient + cooking-pays-off + per-meat niche |
| **T1.5 (Furnace, spec'd)** | Furnace as proper workstation (vs. crafting-table-with-coal) | Cooking scales; trade-value tags activate |
| **T4 (Preservation, vision-doc'd)** | Bacon, ham, jerky, salami, cured meats | No spoilage, higher trade value, longer saturation. Smoked beef = premium luxury. |
| **T7 (Mastery, vision-doc'd)** | Aged steak, dry-cured prosciutto, quality grades | Buff effects + restaurant economy unlocks |

Each future tier layers value on the same source meat. The kid who
farms cows in T1 can become a cook in T1.5, a butcher in T4, a master
chef in T7 — without re-learning farming.

#### Implementation gap (code lags spec)

As of 2026-05-18 the code at `game/engine/src/item.rs` ships the
pre-redesign Wave-2/Wave-6 numbers (raw meats 2–3 HP, cooked 4–5 HP,
no poison on any raw meat; the old `RottenFlesh` item — 4.0 HP, no
penalty — was removed entirely on 2026-05-24 in the Fantasy-Roster
Excision). The
values in this section are the **canonical target**; a separate
foundation spec lands the implementation:

- Add `food_poison_chance(&self) -> u8` (0–100) to `Item`.
- Add `saturation_value(&self) -> f32` (separate from `food_value`).
- Extend `combat::feed` to track saturation as a real ladder against
  exhaustion (currently feed is HP-equivalent).
- Eat path rolls poison + toasts `"Food poisoning!"` on hit.
- Update raw + cooked numbers per the tables above.

Estimated scope: ~200 lines code + tests + spec edits, single
foundation spec.

### 6.3 Damage Types

Each damage type is a tagged enum, allowing armour and enchantments to selectively reduce specific types:

| Damage Type | Source | Armour Reduces? |
|---|---|---|
| `Fall` | Falling > 3 blocks | No |
| `Melee` | Entity attack | Yes |
| `Projectile` | Arrow, thrown item | Yes |
| `Fire` | Standing in fire / lava surface | Yes |
| `FireTick` | Being on fire (DoT) | Yes |
| `Lava` | Submerged in lava | Yes |
| `Drowning` | Underwater with no air | No |
| `Suffocation` | Head inside solid block | No |
| `Explosion` | Blasting Keg (Spec 49) | Yes — distance falloff + line-of-sight reduction. **Implemented Spec 49** (`explosion::blast_damage` / `line_of_sight_factor`). **Player hits route through equipped armour** (Spec 28e) via `explosion::apply_player_blast_damage`, and a landed hit dismounts perched parrots like any other damage — fixed 2026-07-11; before that, blast damage hit `combat.take_damage` raw, bypassing armour. A **joiner's** body is hit on the server (`explosion::apply_joiner_blast_damage`, soaked by its reported armour points) and its own client lands no blast on itself (MP-D2a, Spec 04 §5.3.2). |
| `Void` | Falling below Y = -64 | No (instant kill) |
| `Starvation` | Hunger at 0 | No |
| `Magic` | Potions, status effects | No (bypasses armour) |

### 6.4 Melee Combat

**Divergence note**: Minecraft's combat system has been contentious (1.8 spam-click vs 1.9+ cooldown). Axe'n'Stax uses a **hybrid approach** designed to feel good for both camps, configurable per server.

**Default combat model** (Axe'n'Stax standard):

| Parameter | Value |
|---|---:|
| Attack reach | 3.0 blocks |
| Attack cooldown | 0.5 seconds (10 ticks) |
| Cooldown penalty | Attacks before cooldown deal proportionally less damage (0% at 0 ticks, 100% at 10 ticks). |
| Sweep attack | Enabled: full-cooldown sword attacks hit nearby entities within 1 block of the target for 1 HP each. |
| Knockback (base) | 0.4 blocks horizontal impulse away from attacker. |
| Knockback (sprinting) | Additional 0.4 blocks (total 0.8). |
| Critical hit | Triggered when falling (not on ground, vertical velocity < 0). Deals 150% damage. |

**Weapon damage values**:

| Weapon | Base Damage | Attack Speed | DPS |
|---|---:|---:|---:|
| Hand (fist) | 1 | 4.0/s (no cooldown) | 4.0 |
| Wooden sword | 4 | 1.6/s | 6.4 |
| Stone sword | 5 | 1.6/s | 8.0 |
| Iron sword | 6 | 1.6/s | 9.6 |
| Diamond sword | 7 | 1.6/s | 11.2 |
| Satori sword | 8 | 1.6/s | 12.8 |
| Wooden axe | 7 | 0.8/s | 5.6 |
| Diamond axe | 9 | 1.0/s | 9.0 |
| Satori axe | 10 | 1.0/s | 10.0 |

**Damage values are code-confirmed** (`game/engine/src/crafting.rs::Tool::attack_damage`); Stone-axe and Iron-axe rows are intentionally omitted because their speed pacing depends on the per-tier-attack-speed system this table assumes — that system **does not exist in code yet**. Today the engine uses a uniform `ATTACK_COOLDOWN = 10` ticks for every tool (= 0.5s = 2.0/s, see `game/engine/src/combat.rs:13`). The per-tool attack-speed column in this table is the design target; treat the Wood/Stone/Iron/Diamond/Satori speeds as aspirational until the per-tier cooldown system lands. DPS column reflects the design target speeds, not the current 2.0/s reality.

**Server authority**: Hit detection is server-authoritative. The client sends an `Attack` packet with the target entity ID. The server validates:
- Is the target within reach (3.0 blocks)?
- Is the attack cooldown satisfied?
- Are both entities loaded and alive?
- Line-of-sight check (no attacking through walls).

**Configurable combat modes** (per-server):
- `Classic`: No cooldown, spam-click. Faster, more accessible (Minecraft 1.8 style).
- `Standard`: Cooldown-based (default, described above). More strategic.
- `Custom`: Server/plugin defines custom timing via configuration.

### 6.4.1 Combat for joiners (as built, MP-D2a v68 + MP-D2b v70)

A player who has joined someone else's world (LAN / online host or dedicated
server) fights the **server's** mobs — there is no private mob world on a
joiner any more (Spec 04 §4.2c).

- **Mobs hurt joiners server-side.** `GameServer::tick_player_hazards` runs the
  same hostile-melee rule the client runs for its local players
  (`combat::hostile_melee_tick`: every `Hostile` mob within 1.5 blocks
  horizontally, overlapping the 1.8-block body, hits for 3 HP × the difficulty
  scale, knockback 0.4 away + 0.3 up; Peaceful: no attacks) and the same
  lava / fire contact rule (`survival::contact_hazard`: 2 HP lava / 1 HP fire
  every 10 ticks at the feet or head) on every present, living, non-flying
  joiner's body. Both are reduced by the armour points the joiner's input
  reports (`InputPacket.armour_points`, client-asserted). The joiner's own
  client no longer runs either for its body.
- **Keg blasts hurt joiners server-side too** (`explosion::apply_joiner_blast_damage`,
  the same falloff and line-of-sight rule, wherever the keg goes off), and a
  blast that lands wears the joiner's armour, as it wears a local player's
  (review D2b LOW-4); a joined client lands no blast on itself.
- **The joiner's health is the server's.** It shows the server's value plus
  any loss its own client made that the server has not applied yet, reported
  per input as `InputPacket.health_delta` — since C2a a loss only: the server
  counts a reported heal as nothing (Spec 04 §5.3.2, which tables every
  source). A lethal server-side hit — or a reported loss that finishes off a
  body the server holds lower than the client knew — reaches the death screen
  through `PlayerEvent::DiedOf` (v70; `Died` before), which names the cause
  for the death screen ("Killed by a Brigand", "You tried to swim in lava");
  if the client's own sum reaches zero first, zero is dead and it enters the
  death screen itself, and the server's `DiedOf` arriving a moment later still
  names the cause on it (review D2b LOW-7; a `Died` arriving after it has
  pressed Respawn is dropped as stale — Spec 04 §5.3.2).
- **A joiner's hunger is the server's (C2a, v73).** The server runs the
  joiner's metabolism — the same `PlayerCombat::tick_metabolism` (drain every
  600 ticks, +1 HP every 80 ticks at hunger ≥ 18 costing a point, starvation
  every 80 ticks at 0 down to the difficulty's floor) — and sends the joiner
  its hunger each update (`own_hunger`); the joined client runs none of its
  own. Starvation on Hard kills the joiner on the server ("You starved",
  `DiedOf`). A creative joiner's body is kept whole, the client's own creative
  rule. A host's own players are unchanged: their client runs their hunger.
- **A joiner eats by asking (C2a).** Right-clicking food (hungry or hurt, as
  in single-player) sends an `ItemAction::Eat`; the server feeds and heals the
  body by the food value and takes the food from its copy of the joiner's
  inventory, and the client takes the food only when the server says yes. A
  refusal says why ("You're not hungry."; an eat refused only for coming too
  soon is silent). **Eating is paced in fixed ticks everywhere (C2a-fix):**
  one bite per 16 ticks (0.8 s) at any frame rate, and a joiner has one
  request in flight at a time. The server accepts an eat once its cooldown is
  within 4 ticks of spent, to forgive arrival skew. This is a feel change for
  single-player and a host's own players: the cooldown used to count frames
  (one bite per 16 frames, 0.27 s at 60 fps; faster the higher the frame
  rate), so a held right-click now eats at 0.8 s intervals regardless of fps
  (owner's test sheet).
  **A held click stays a meal (C2b-fix):** the block on placing after a bite
  is counted in the same fixed ticks (0.8 s, true below 20 fps too). Only the
  generic block place and the planting arms (seeds, papyrus reed) wait on it
  (`PlayerSlot::biting`, C3a-fix-2 D-L1); a door, chest, crafting table, bed or
  mob (feed, tame, shear, milk) answers right after a bite when food is not
  in hand (as in Minecraft), because the bite no longer lifts the shared `place_cooldown`. A
  right-click with food in hand while the body wants to eat but no bite is due
  (the cooldown, or a joiner's request in flight) is swallowed. It never falls
  through to planting a carrot, opening a chest or crafting table, or going
  to bed between bites. With a full stomach food is not a meal, and the click
  goes on as before. Feast Tables and Markers keep their clicks. Cookable
  inputs aimed at a campfire also bypass the bite gate (§3.10).
- **A joiner sleeps by asking (C2a).** Right-clicking a bed sends an
  `ItemAction::Sleep`. The server checks the bed is real and in reach, that it
  is night by its clock (the rule the single-player bed uses) and that the
  joiner has not slept this night (once a night per player); then it sets the
  joiner's spawn point to the bed — a later respawn lands there — and heals
  the body to full, leaving hunger alone ("You feel rested. Spawn point
  set."). Refusals: "You can only sleep at night.", "You've already slept
  tonight.", "That bed is too far away.". **A joiner's sleep does not skip the
  night**: the clock is the host's (until D4); the host's own sleep still
  skips it for everyone. The bed spawn, health, hunger and the
  slept-tonight mark persist per verified npub on that operator's machine (Sidecar, v87; Spec 04 §4.2i). The mark survives a reconnect and a restart: the night count is saved with the world's clock (Spec 02 §8.4). So does where the joiner left, when a body can stand there. The whole inventory window also returns in the same slots on that world; a returning empty bag receives no second starting kit. Guests remain ephemeral. A returning joiner appears where it left when a body can stand there, else at its saved spawn point; a dead saved player explicitly respawns as usual. Dedicated worlds opened solo start a fresh local player. Plan bodies stay in each client's own local store; another machine may see only a marker stub.
  `/kill` and `/heal` are op-only, never available to a joiner (were one run,
  `/heal` would heal only its own view: the server ignores reported heals).
- **A joiner's crafting and Q-drops reach the server (C2b, v74, Spec 04
  §4.2f).** A joiner crafts exactly as in single-player (2×2 grid or a
  crafting table's 3×3, one craft per click on the result); after each craft
  its client tells the server the grid it crafted from, and the server repeats
  the craft on its copy of the joiner's inventory (inputs out, output in) — a
  recipe bigger than 2×2 only at a real crafting table within reach. Nothing
  is undone on the client. A joiner's Q-drop becomes a real item in the
  server's world, thrown from the joiner's body, which everyone sees and can
  pick up (the dropper waits the usual 1.5 s); its client spawns nothing
  itself. A joiner can Q-drop at most once every 4 ticks (single-player is
  unchanged: one drop per press). A Plan still drops only in the joiner's own
  view (no wire form). Neither a drop nor a craft may spend an item a request
  still waiting on the server needs (milking with the only bucket, feeding
  the only wheat): the key or click then does nothing. An item the server
  gives a joiner whose inventory (as the server holds it) is full lands at
  the joiner's feet as a real item, as single-player's full-inventory spill.
- **A joiner fights and handles the server's mobs (MP-D2b, Spec 04 §4.2d).**
  Its swing at the mob under the crosshair (in front of the first block, not
  the swing's wide cone) goes to the server as `EntityAttack`; the server
  checks the mob is alive, within reach of the body IT holds (3 + 1.5
  blocks) and ahead of it (never a parrot perched on a shoulder), holds the
  joiner to the client's swing rate on average (a swing may come up to 3
  ticks early, but each moves the server's schedule a full 10-tick cooldown
  on — review D2b LOW-2), and lands the hit with `combat::strike` —
  single-player's melee rule: damage from the held item, ×1.5 if the server's
  body is airborne, knockback, the sweep, the prey bolt, a provoked Bear or
  Hyena, and `LastAttacker` naming the joiner; then `combat::after_swing`
  (its wolves rally, a Nostrich kicks back). The weapon wears only when the
  server confirms the swing. Between swings a held break goes on, so a chicken
  at your feet doesn't stop you digging. The single-player villager warning
  ("Careful — that's a villager.") runs on the joiner's client first.
- **One-shot interactions** — breeding feed, taming, shearing, milking, a
  Lead on and off, a Lead moved onto a fence post (review D2b B3), a pet's
  sit / follow (own pets only) — go to the server as `EntityInteract` and run
  through `mob_interact`, the same functions single-player's right-click
  calls; the joiner gives up the food, bucket or Lead only when the server
  accepts — from wherever the item has moved meanwhile, and never the same
  item for two requests in flight (review D2b LOW-1) — and products (milk,
  the Lead back, wool and loot picked up) arrive as `InventoryGrant`s. A pet
  tamed by a joiner is owned by its verified npub; a guest can't tame ("Sign
  in to tame animals in someone else's world."). Riding (and a steed's pack)
  and villager trading are not yet available to a joiner (D2c): "Riding and
  trading aren't available in someone else's world yet."
- **Where the server doesn't simulate it, it's refused** (review D2b
  MEDIUM-2). Breeding, Leads and pets following run only in a host's own sim,
  so only a lending LAN / online host takes a joiner's breeding feed, tame,
  Lead (on a mob or a post) or pet command. A dedicated or `--no-lend` server
  answers "This server doesn't support that yet." and nothing is used (it
  used to take the wheat or the Lead and nothing ever came of it). Shearing,
  milking and taking a Lead off work everywhere.
- **A breed credits whoever fed the parents** (review D2b B2): a fed animal
  remembers its feeder, and a baby born of a joiner's feed completes that
  joiner's "breed animals" step (`PlayerEvent::Bred`), not the host's; the
  host's `BreedAnimals` fires only when one of its own players fed a parent.
- **Kills credit the joiner who made them** (`combat::attribute_kill`, the one
  rule): the server tells it with a `KillEvent`, and its client runs the same
  attribution single-player's death sweep runs (kill counter for bounties,
  the KillMob challenge, the Nostrich's Vow, the villager-kill reputation
  penalty). A host's own player is never credited with a joiner's kill. A
  death no player's hit caused (lava, a fall, another mob, a pet wolf) goes to
  the nearest living player, a joiner included (review D2b LOW-5) — the
  single-player rule. A joiner who leaves takes its credit with it: a mob it
  hit that dies later credits nobody — not the next joiner given its slot,
  not the host — and a Bear, Hyena or bee it provoked calms down (review D2b
  MEDIUM-1).
- **Server-landed hits wear the joiner's armour** (v70, `ArmourWorn`): one
  durability per worn piece per landed hit (keg blasts included), the
  single-player rule. On every server
  (a lending host and, since D4 slice 3, a dedicated one), species-AI attacks
  (bee sting, goat charge, shark bite) reach joiners as well as the host's
  players, a Bear or Hyena a joiner provoked charges it, and a joiner's pet
  follows it.
- **One mob simulation, one order (D4 slice 3).** Every world runs the same
  mob tick, in this order: the animals' products (Nostrich eggs and feathers,
  chicken eggs) → a village's population (once a second) → the brigand
  overrides → the village defenders → the generic AI (chase the nearest
  living player) → breeding → tamed wolves follow → every species' own AI →
  Leads → each rider steers its mount → entity physics → Satoshi's walk. A
  later step wins over an earlier one's velocity (a Lead over a species' wander,
  a rider over everything). Single-player runs it in its own tick; a host or a
  `--solo-hosted` game runs it once in its server; a dedicated server in its
  own tick, without a village's population. A player who just joined is not
  chased by hostile mobs and not hurt by their melee or by a blast for 15
  seconds (spawn protection), on every server. This includes the shark, hyena and
  bear species overrides; pets and Leads still see their owners' real
  positions. Local mounted melee uses the moved seat's position and lands
  after seat follow, preserving the hit's knockback and one armour wear.
- **Not yet on a joiner:** mob push-out and knockback are not predicted (each
  shows as a position correction). (A joiner's bow and slingshot shots are
  the server's since C3c-2: they reach the server's mobs.)

### 6.4.2 Eating you can see (as built, pt1124; presentation only)

The rules of eating are unchanged (§4 food, `health_sync::eat_click`, `item_actions::EAT_COOLDOWN_TICKS` = 16
ticks): a right-click with food eats one item at once, and holding the button eats one more per 0.8 s. What is new is
what the player sees for each bite (`eating.rs`, `eating_play.rs`; no wire, save or timing change).

- **State.** A per-local-player snapshot (`GameState.eating`): the food as it was when the bite was taken (the slot may
  already be empty or hold the next item), the hand, the hotbar slot it came from, and its age. Started by every
  bite: standalone, a host's own seats and a joiner (on the request, so it feels immediate; the food still goes only
  on the server's answer). It runs 0.8 s of real time (the eat cooldown), advanced each frame, and ends early when
  the main hand's hotbar slot changes, the player dies, or a screen opens (a modal panel, chat, the map).
- **The bite.** Three bites land at 26%, 50% and 74% of the 0.8 s. The hand has come up to the mouth by 20% and
  goes down again from 86%; after the last bite the next item of the stack, if any, shows full size.
- **First person.** The arm and the food rise and come in toward the middle of the view (the fist from NDC (0.57,
  -0.63) to about (0.17, -0.25)) with a small chew wobble and a kick at each bite. The food drawn is the snapshot,
  not the slot. Each bite takes a bite-shaped notch out of the food's icon (Spec 03 §5.10 "Eating"); three bites
  leave about a fifth of it. A food that is not drawn from an icon (a food block) shrinks by 22% of its size per
  bite instead.
- **Crumbs and sound.** Each bite throws 7 crumbs (`ParticleSystem::burst_crumbs`) from the mouth, each in the colour
  of one of the texels that bite took off, falling under gravity, and plays one soft procedural munch
  (`Sound::Munch`, no asset). Both follow the graphics particle setting and the master volume.
- **When the picture ends or does not start (pt1124 fixes).** A joiner's bite is shown only for a request that was
  queued (`send_eat_request` returns the request's sequence number, `None` when the last food is already claimed by a
  request in flight), carries that number (`Eating::request`), and ends the moment the server refuses it (a
  not-hungry or out-of-order answer: `eating::cancel_refused`). A successful hand swap (F) ends the swapping seat's eat
  (the selected slot number does not change, so the slot test cannot see it). Pausing ends every eat (nothing ages
  behind the menu, and the step after Resume is measured from the Resume), and the eats are keyed to their seats, so
  a seat leaving shifts them with the seats (`eating::reindex_after_seat_left`) instead of handing one seat's bite to
  whoever slides into its index. The per-seat modal check includes the open steed pack (`PlayerSlot::own_panel_open`),
  so a second seat's eat ends behind the pack screen as the first's does. An eat ages by the real time since the last
  frame (`eating::frame_steps`), not the particle step clamped to 0.1 s, so a slow frame no longer stretches the 0.8 s.
- **Third person (F5).** The player's own avatar raises the eating arm (about 1.6 rad) and swings it in across the
  body about the vertical axis through its shoulder (`eating::AVATAR_ARM_YAW`, 0.55 rad at full lift; `PartPose::arm_yaw`,
  followed by the food in the fist and the armour on the arm) so the food stands in front of the face on the
  centreline, in the hand that is raised (the other arm hangs). The crumbs start at the same point the food is held
  (`eating::AVATAR_BITE_HEIGHT` 1.55 above the feet, `AVATAR_BITE_FORWARD` 0.55 in front), holding the same bitten food. Stew, soup and other bowl foods are materials with no bowl left over by the rules
  (no bowl is returned on eating), so they are bitten like any food.
- **Known gap (BRIDGE).** Other players do not see it: `PlayerState` carries no eating flag, and adding one is a wire
  change (protocol bump). Their avatars keep showing the slot's current item. Trigger: the next owner-approved
  protocol bump (an eating bit in the avatar flags).

### 6.5 Ranged Combat

**Bow**:
- Draw time: 0-1.0 seconds (hold right-click to charge).
- At full draw (1.0s), arrows deal **6 damage** with maximum velocity.
- Partial draw scales linearly: 0.5s draw = 3 damage.
- Arrow trajectory is affected by gravity (0.05 b/tick downward acceleration).
- Maximum arrow range at full draw, 45-degree angle: ~64 blocks.
- Arrows are entities. They stick into blocks and can be picked up (unless fired by a mob or a player in Creative mode).
- Critical: Full-draw arrows have a 20% chance to deal +1 bonus damage (particles show on crit).

**Crossbow equivalent** (future): Higher damage, longer reload, can be pre-loaded.

### 6.6 Armour

**Armour points and damage reduction**:

| Armour Piece | Material | Armour Points | Toughness |
|---|---|---:|---:|
| Leather helmet | Leather | 1 | 0 |
| Iron chestplate | Iron | 6 | 0 |
| Diamond leggings | Diamond | 6 | 2 |
| Diamond full set | Diamond | 20 total | 8 total |
| Satori full set | Satori | 20 total | 12 total |

**Damage reduction formula**:

```
damage_after_armour = damage * (1 - min(20, max(armour_points / 5, armour_points - (4 * damage / (toughness + 8)))) / 25)
```

This matches Minecraft's formula and provides diminishing returns at high armour values while toughness helps against heavy hits.

**Rubber Boots — sprint multiplier (wired 2026-07-07).** Equipping Rubber boots
multiplies grounded sprint speed (§1.1) by `armour::sprint_multiplier` = **1.4×**,
recomputed every tick from the equipped boots material (`PlayerSlot::refresh_sprint_boots_mult`)
— not sticky, drops back to 1.0× the instant the boots are unequipped. Capped at 1.4
(not the originally-advertised 2.0×) to stay comfortably under the server's
anti-cheat horizontal-speed gate; grounded only — Creative/Spectator flying speed is
untouched. Remote (hosted-session) players don't yet get the bonus — armour isn't
tracked server-side for remote players today (same BRIDGE as reach, above).

**What armour looks like (2026-11-25).** A worn piece is drawn on your own body in third person (F5) and on every
local split-screen body, each plate riding its limb; a piece in the hand is a small model of that piece in first
person and on the third-person hand (yours and a peer's); a dropped piece is the same small model on the ground.
Rubber exists only as boots (the other slots have no Rubber recipe). Other players' worn armour is not drawn yet (it is not on
the avatar wire). Spec 03 §7.5a "Armour"; Spec 04 §4.2a.

### 6.7 Death and Respawn

On death (Survival):
1. **Graves (#47, implemented 2026-06-16)** — an ordinary Survival death usually creates a grave. The 36 slots and the off-hand item (a 37th grave slot, 2026-11-15; armour stays on the body) are snapshotted into a recoverable `GRAVE` block placed at a safe cell at the death spot (`grave::find_safe_grave_pos` searches the death cell, then upward, then outward — never the void, never a hazard, never destroying a build; on the rare no-safe-cell it falls back to the legacy scatter so nothing is lost). The grave's `GraveData.slots` is **index-aligned** to the inventory, so recovery returns each stack to its **original slot** (Corpse-mod parity). Right-click the grave to reclaim (best-effort into free slots if the original is taken); it's removed when emptied. Breaking the grave spills its contents. Persisted in `WorldSave.graves` (append-only, serde-default). The death position is also toasted so the player can walk back. **The grave is drawn at once (2026-11-25).** `World::set_block` meshes nothing, so the client's death handler remeshes the grave's chunk right after placing it (`rebuild_chunk_at`), and so does the reclaim that empties it; before, a single-player or hosting client's own death left a grave that existed, collided and was outlined but was never drawn until some other edit remeshed the chunk. A joiner's grave arrives as a server block change and is remeshed by the block-change apply; a lent host's through the lent-change remesh; a loaded chunk meshes whole. Test: `game_harness_grave_a_death_grave_is_in_the_chunk_mesh` (GPU harness).
2. **Keep-inventory** — `WorldMeta.keep_inventory` (runtime-mirrored on `World`, default `false`; **`true` for blank-canvas/parkour worlds**). When on, death leaves the inventory intact and creates no grave. Toggle live with `/keepinventory [on|off]` (`/ki`). Tier 3 S4 independently keeps the bag and off-hand and skips the grave for a death in a lively Hamlet or above. Its joiner replacement carries current correction debt. See §16.13.
3. **No penalty** — death is sats/score/proof-of-play **penalty-free** (it only ever MOVES items; verified — the death path touches no `economy`/`proof_of_play`). XP retention is moot (no XP system).
4. The death screen shows "You Died!", **a cause line** from the last damage that landed (`PlayerCombat.last_damage`, a `survival::DamageCause`, wording in `survival::death_message`): "You fell from a high place", "You drowned", "Killed by a <mob display name>", "You starved", "You tried to swim in lava", "You burned to death", "You were blown up", fallback "You died" — plus **"You kept everything you carried."** for a death in a lively Hamlet or above or **"Your items are in a grave at x, y, z"** when this death placed a grave (`PlayerSlot.last_grave`), then Respawn. (W2, 2026-10-05. The cause is computed by whichever sim owns that player's body — a joined client's own sim for its own death — so it needs no wire field.) **No auto-respawn** (owner decision 2026-10-06, Minecraft-style — the old 2 s timer left no time to read these lines): the death screen stays up until the player chooses Respawn. Per-seat inputs: the **Respawn button** (mouse click, or a tap on touch — egui receives touch as pointer events); **Enter** for the keyboard seat (P1 only, ignored while chat is open, so one key press can't respawn every split-screen seat); **A on the seat's own controller** (`local_join::ui_pad_index`; pads can't reach egui buttons in-game, so this is their path). A hint line under the button names the seat's input. The press sets `PlayerCombat.respawn_requested` (`request_respawn`, a no-op while alive); the client death loop respawns on `should_respawn()` and `respawn()` clears it. P1's pointer is released on death (web included) and a stray click while dead does not re-lock it. **A joiner's death is server-held (MP-A3, protocol v67).** The server marks a joined (server-simulated) player dead when its copy of them dies (a fall or drowning in `GameServer::tick_player_survival`) or when their input reports zero health (a death their own client caused — since MP-D2a only the sources it still owns, such as starvation on Hard, or the client's own sum of the server's value and its unapplied losses reaching zero; mobs, lava/fire and blasts hit the server's copy, §6.4.1 — believed only downward). Since MP-D2a a reported `health_delta` loss that takes the server's copy to zero also kills it, and is announced with `Died` like any server-side death (the client didn't compute it). While dead the body runs no physics, picks nothing up (its death drops stay on the ground for others), is no mob's target, presses no pressure plate, and its moves, edits and device interactions are ignored (each edit is sent back so the ghost block un-places). Nothing revives it on a timer — the old 40-tick `respawn_timer` restore is gone. When its own sim kills the body the server tells every client `PlayerEventType::Died`, so a joiner whose server copy died unseen still reaches its death screen (a reported death is not echoed back — the reporting client already knows); the Respawn button sends `PacketType::Respawn`, and only then does the server respawn the body (`GameServer::respawn_player`: full health, hunger and breath, trying the chosen Hearth when a Hamlet death recorded one, then the authority's ordinary spawn rule) and answer `PlayerEventType::Respawned { x, y, z }`, which the joiner snaps to. A Respawn from a living player is ignored (no free teleport). A player who disconnects while dead is dropped as usual and never revived. A subtle red screen-edge vignette (alpha ≤ 0.35, fading over 0.4 s — `combat::PLAYER_HURT_FLASH_TICKS`, `hud_ui::draw_hurt_vignette`) marks every hit that lands; never a full-screen flash.
5. Respawn location: Tier 3 S4 first tries the remembered Place's Hearth when one was recorded. The search is bounded and checks dry standing and physical clearance. An unavailable Hearth or a return within the anti-loop window uses the ordinary spawn rule. That rule uses the player's bed (if set and unobstructed) or the world spawn point through **one function** (`spawn_safety::safe_respawn_point`), the same function for the single-player respawn (`GameState`: the columns it reads are restored or generated and lit, not meshed, `load_column_unmeshed`; their meshes then go through the streaming path, a bounded few sections at once and the rest in the dirty-mesh queue, so a respawn never meshes a dozen columns in one frame) and for a joiner's (`GameServer::respawn_player(idx, may_load)`: `HostedServer` passes whether the server owns its world, never the per-window `lent` flag, because a lent server's own world between windows is an empty placeholder; a lent world's columns are the host's to stream, and a joined client generates nothing: the server places it). The body is stood on the spawn point's own ground (down from the spawn's height, or up out of a buried spawn, so a bed under a roof stays under it); if that cell is not clear (a bed in a room two cells high has the ceiling where the head goes) it stands on a cell BESIDE it, as a bed respawn does in Minecraft (`spawn_safety::beside_spawn`: ring 1 then ring 2, in a fixed order, at the spawn's level less one and at its level, so Satoshi's hut puts the body on its floor beside the bed, not on the roof); else the nearest clear column within 6 blocks (`spawn_safety::fix_up`); if that is not dry ground (the column is sea or lava, or has no ground: `is_dry_standing`) it stands on the world spawn instead, the dry land a new world starts the player on (`chunk_stream::world_spawn_point`, its columns made to exist first); and if the world spawn is not dry either (a v2 world's origin spiral or a v3 seed with nothing dry within the search's 64 chunks, both falling back to a sea origin), on the nearest dry standing spot within 32 blocks of it over the columns that are LOADED (`spawn_safety::dry_land_near`; it loads nothing more). **That is the floor of the guarantee:** a world with no dry land loaded within 32 blocks of its spawn still respawns above water, as the old code did. On a lending host the fallback reads only what the host's streamer holds, so the streamer anchors the world spawn's column (the 3x3 ring) whenever a joiner is dead, besides that joiner's spawn column (`chunk_stream::respawn_anchor_columns`); a respawn asked before that ring has streamed in leaves the body where the spawn's own ground put it. The saved spawn point itself is never rewritten by a respawn, so a bed under a low ceiling does not move onto the roof for good. Nothing records that a spawn came from a bed, so a bed that has gone is a spawn with no ground under it: the body stands on whatever is now below, and on the world spawn if that is not dry. **A new world's spawn point is its start** (`PlayerSlot::start_at`, from `begin_load`'s fresh branch, and set again to the final start after a spawn preference ("Near village", a biome) has moved the player, for a fresh local world only; loads and joins keep their saved or host-given spawn; it used to stay at the fresh slot's default (0.5, 80, 0.5), which on a v3 world with a sea origin was the sky over the sea: a death with no bed dropped the player into it). **A saved spawn point that is exactly (0.5, 80, 0.5) is the legacy default and is read as unset** (`spawn_safety::restored_spawn`, applied by `begin_load` for every local slot and not a joined client): it becomes the world spawn and the next save writes that. The exact value is the marker because it is what every world saved until this rule unless its player slept in a bed or typed `/spawnpoint`, and a spawn a player set is any other float; the one bed that could make it (a bed at (0, 79, 0)) is left alone, and `/spawnpoint 0.5 80 0.5` typed or taken at that exact float is repaired to the world spawn, which is harmless. The field is the same `Option<[f32; 3]>`: no save-format change.
6. On respawn: **full health, full hunger and full air**. Respawning hungry adds frustration without depth.
7. **Creative never cancels a death that has happened** (2026-11-14). A death waits for Respawn whatever the mode: `/gamemode` is refused while a player here is dead ("Press Respawn first.", the mode unchanged, nothing on the ledger), the pause menu hides "Switch to Creative" (`world_exit::creative_switch_locked`), and `PlayerCombat::keep_creative_whole` keeps only a LIVING Creative body whole: it turns on the creative exemption (`PlayerCombat.in_creative`: `take_damage_from` and a reported loss land nothing, so no hit kills a Creative body; `leave_creative` turns it off, and a mode switch sets it at once) and refills the health, and never clears a recorded death. The client's death loop sends a dead body on to its death screen and Respawn in any mode, and a host's switch to Creative (`align_local_rules`, `GameServer::set_play_mode`) leaves a dead joiner dead until its Respawn. (Before: dead, then `/gm c`, stood the body up where it fell, with no respawn and its items left in the grave.)

*(Superseded:* the original spec dropped all items as scattered entities + XP orbs; graves replace the scatter, XP never existed.*)*

**Satoshi's house (placement and drawing).** `satoshi::tick_spawn`, run once a second from `sim_mobs::population` (the client's tick standalone, the server's tick on a lent world), builds the 5 x 5 wooden hut the first time it finds ground, then keeps it where `SatoshiState.home` says (`[x, floor y, z]`; an old save's `[4, y, 3]` keeps working, and the stand spot, the summon walk-home and the reload respawn all read `home`). Where: the first try is the world spawn column plus (4, 3) (`chunk_stream::world_spawn_xz`, the spawn search's column; the origin on a v2 world, so v2 worlds place it as before), then square rings outward up to 24 blocks, in a fixed order, on the first pass for ground whose 25 footprint columns are within 1 block of each other in height and on a second pass within 3. A column is ground when its top is solid and not water or lava, and (on those two passes) not leaves or a log (a tree is no site); a third pass, with the relaxed step, looks through trees to the ground under them, never through water or lava, so a forest does not leave Satoshi without a house (the stamp clears the footprint's volume of trunks and leaves); the floor sits one above the highest of them and every column below it is filled up with cobblestone, so every floor cell has solid dry ground under it. The footprint plus its one-block halo never covers the spawn column, the cell the player really starts on (`world_spawn_point`, which can be a few blocks off the spawn column when a trunk or a pond is in the way) or any live player's cell (`sim_mobs::population` passes them). **A house never goes over a player's work.** A site is rejected if any cell of the footprint and its halo, from each column's ground up to the top of the house, holds a block a player placed (`World::is_placed`), a block entity, or lies in a section edited since generation (`World::section_edited`: the chunk's persist mark that saves use, or the evicted store); natural terrain and trees pass. If no acceptable site is in reach there is no house, and Satoshi stays unplaced, as he does today while the origin is unvisited (on a world with someone's base at its spawn that is the intended outcome). **The search does not depend on what has streamed in:** before searching, every chunk column it can read (the first try plus or minus the reach, a footprint and the halo, about 5 x 5 columns) must hold blocks, or the pass returns nothing and tries again next second; it generates nothing, so the same seed and the same edits give the same house. A search that found nothing is noted on `SatoshiState.no_site` (session only, `serde(skip)`, so the save layout is unchanged) and is repeated only after 600 ticks or when the number of sections held by those columns changes. **It shows up at once:** `build_house` returns every cell it changed (`lighting::CellChange`: position, block before, block after), `sim_mobs::population` relights them in one pass (`lighting::relight_stamped`: old emitters out, every touched column's sky light cleared then reseeded, new torches spread) and returns them as `BlockChange`s. A standalone client remeshes the sections the cells are in at once and queues their neighbours (`GameState::remesh_runtime_edits`, `block_interact::runtime_edit_remesh`, the dirty-mesh queue a player's edit feeds); a lent world's server puts them in `pending_block_changes`, which reaches the joiners and, through `take_lent_changes`, the host's remesh (the way a mob's `SimEvent::CellChanged` does), and the lent host also queues the sections round the stamp for the budgeted remesh (`GameServer::lent_stamp_cells`, `HostedServer::take_lent_stamp_cells`, `GameState::queue_runtime_edit_neighbours`) as the standalone path does, so the light the house adds does not leave stale meshes round it. A `--no-lend` host's server holds its own copy of the world, in which the client's pass never builds the house (the server runs no population there), so its joiners meet no house, as before; that goes with the flag. Before this the writes were raw `World::set_block`: the blocks collided and were outlined but belonged to no mesh until a later edit nearby, and on a sea origin the hut floated on the water. Other runtime stamps still written with raw `set_block` (and so still unmeshed until something nearby is edited) are not covered by this rule; a general "every runtime write marks its section dirty" guard is not built.

---

## 7. World Interaction Systems

### 7.1 Signal System (Redstone Equivalent)

Axe'n'Stax uses a **signal propagation system** inspired by Minecraft redstone but with cleaner semantics. Internally referred to as the "circuit system."

> **Implemented as Spec 48 (Electricity) — Phase 1 delivered 2026-06-17.** The circuit system
> shipped as the **Electricity tier** (insulated **Cable**, not bare "signal wire"). Phase 1
> diverges from the 0–15 model the table below sketches, in two ways that table predates:
> (1) **Phase 1 is binary** (on / off) — the per-terminal `energised: u8` is *reserved* for the
> Phase-3 analog economy (dimmer lamp, motor speed). (2) **Phase 1 cables have NO distance
> decay** — a circuit lights at any length; the "signal loses 1 per block / 15-block limit"
> below is the original Minecraft-parity plan and is now an **open design question for the tester**
> (no-limit, the differentiator, vs a repeater-gated limit). Shipped: Lever / Button / Pressure
> Plate / Hand Crank / Steam Generator / Battery / **Water Wheel** → Cable → Electric Lamp / Powered Rail, plus a
> **Logic Gate (AND/OR/NOT/XOR)** in place of repeater + comparator. **Phase 2 (also delivered
> 2026-06-17)** adds light-beam triplines: a **Beam Sensor** emits an IR beam that arms via a
> second sensor (through-beam) or a **Mirror** (retroreflect 180° / turn 90°); crossing the
> armed beam triggers it. A **Motion Sensor** is a beamless proximity trigger. **Pistons shipped
> 2026-06-21** (plain piston — see Piston mechanics below). Full design:
> `docs/foundations/2026-06-17-electricity-power-logic.md`.

**Core concepts**:

| Concept | Minecraft Equivalent | Description |
|---|---|---|
| Signal wire | Redstone dust | Carries signal along surfaces. Signal strength 0-15. |
| Signal source | Redstone torch, lever, button | Emits a signal of strength 15 (or variable for some sources). |
| Signal repeater | Redstone repeater | Extends signal, adds configurable delay (1-4 ticks). |
| Signal comparator | Redstone comparator | Compares or subtracts signal strengths. Reads container fill levels. |
| Signal consumer | Lamp, piston, door, dispenser | Activates when receiving signal strength > 0. |

**Signal strength**: Signals propagate at strength 15 from the source and lose 1 strength per wire block. This limits unboosted wire range to 15 blocks, matching Minecraft.

**Tick model**: The signal system evaluates during a dedicated phase of the game tick, after entity updates but before block updates. Signal updates are **deterministic** — given the same inputs, the same outputs occur every time. Minecraft's redstone has known ordering bugs (quasi-connectivity, update order dependencies). Axe'n'Stax does **not** replicate these bugs.

**Divergence from Minecraft**: Quasi-connectivity (where pistons and dispensers can be activated by signals meant for the block above them) is **not implemented**. This is Minecraft's most confusing and inconsistent redstone behavior. Axe'n'Stax trades "quirky parity" for "learnable consistency." Servers that want quasi-connectivity can enable it via a config flag for players who rely on it.

**Piston mechanics** (plain piston SHIPPED 2026-06-21, `game/engine/src/piston.rs`):
- On rising power the piston extends a **`PISTON_HEAD`** block one cell ahead and shoves the
  contiguous column of pushable blocks forward by one into empty space; on falling power it
  retracts (the head is removed). The head block *is* the extended state, so pistons need **no
  new save format** — they round-trip through the existing block + meta store.
- Pushes up to **12** blocks (`piston::MAX_PUSH`). If the column has nowhere to go (blocked by a
  non-pushable block or the world edge), the piston stays retracted.
- **Pushable = a strict allow-list** of plain solid full-cube building/terrain blocks (stone,
  dirt, planks, logs, leaves, glass, metal/gem blocks, …). **Immovable:** bedrock, Satori,
  fluids, pistons/heads, and **anything with a block entity** (chests, furnaces, hoppers,
  vendors, signs, …) — so a push can never move or orphan block-entity data.
- **Facing** is stored in the shared `meta::Facing` field (low 3 bits), stamped from the
  placer's look direction at place time (pitch included → up/down pistons work).
- Powered by any Electricity consumer signal (energised cable / adjacent source). Runs on the
  4-tick block-sim cadence reading the previous tick's energised map — a ~0.2 s activation
  delay that reads as natural redstone-style timing.
- Mining the extended arm (`PISTON_HEAD`) yields the piston body back.
- **v2 (not yet built):** sticky pistons (pull 1 block back on retract), a smooth multi-step
  push animation, and a dedicated directional arm-shape mesh (v1 reuses iron/planks textures).

#### Dispensers + Droppers — SHIPPED 2026-07-04 (gap-fill wave)

`DISPENSER` (305) / `DROPPER` (306), implemented in `dispenser.rs`. A 9-slot container
block that, on a **power rising edge**, ejects its first occupied slot's item out of its
meta-facing side. Dispenser + Arrow → a real arrow projectile (`spawn_arrow`, owner-less);
everything else — and every Dropper eject — tosses an item entity (`spawn_thrown_item`,
0.25 b/t + lift). New dispense behaviours are new arms in `dispenser::eject_decision`.
On a **dedicated server** (MP-A3, 2026-10-06) the arrow is as real as in single-player:
`GameServer::tick` runs the same `entity::tick_projectiles` the client runs (only where
its explicit `SimSystem::Projectiles` owner runs; D4 slice5), so it flies, hits the first mob in its path through
`combat::Health` (mobs only, on both sides — a projectile never damages a player), and
reaches joiners as an `EntityKind::Projectile` (Spec 04, "Server projectiles").

**Use-arms (2026-07-05, deferred-lists wave):** the Dispenser *uses* what it can —
- **Filled bucket** → pours the liquid source into the facing AIR cell (registered with
  the water/lava sim exactly like the right-click empty path); the **empty Bucket stays
  in the dispenser**. Facing cell blocked → the bucket is returned unused.
- **Bonemeal** → `growth::bonemeal_advance` on the facing block, same +1–2 stage rule and
  seed idiom as hand use (with a murmur-avalanched seed — the 4-tick cadence keeps raw
  tick parity constant). Mature / not a crop → returned, no waste.
- **Flint & steel / Magnesium Firestarter** → ignites the facing cell through the same
  `FireSystem::ignite` seam as hand use; flint & steel pays durability and breaks at 0,
  the firestarter is reusable. The igniter stays in the dispenser.
- Failed/returned items go back via `dispenser::return_stack` (hopper `dest_slot`
  merge-or-first-empty); if the inventory is full they are tossed, never destroyed.
- Droppers still always toss.

- **State**: `BlockEntityData::Dispenser(DispenserData)` — an embedded 9-slot `ChestData`
  (so all chest-UI helpers + hopper transfers work unchanged) + the `on` rising-edge latch
  (keg idiom; NEVER in `PowerDeviceData`, whose bincode layout is frozen). Created
  **eagerly at place time** (the latch must exist from tick one) with piston-style facing
  stamp (pitch-aware, up/down work).
- **Tick**: `tick_dispensers` on the 4-tick block-sim cadence beside pistons; a held wire
  fires once (latch), a pulse per edge.
- **UI**: right-click opens a 9-slot dialog — `chest_ui::show_container_dialog`, the chest
  dialog engine extracted with a caller-supplied title (rows derive from slot count).
- **Hopper interop**: `hopper::container_at{,_mut}` resolves chest OR dispenser/dropper on
  either end of a hopper — hoppers auto-feed dispensers (the MC auto-farm idiom).
- **Persistence**: `WorldSave.dispensers: Vec<SavedDispenser>` — the NEWEST appended field
  (after `satoshi`); contents + latch round-trip; old saves default empty.
- **Recipes**: cobble ring + Cable at bottom-centre (piston convention); centre **Arrow**
  = Dispenser, centre empty = Dropper (tools can't be ingredients, so the MC bow is
  replaced by the arrow — reads as "the block that shoots"). Catalogue cards added.
- Break spills the 9 slots (`cleanup_dispenser`, chest idiom).

### 7.2 Fluid Simulation

Fluids (water, lava) use a **cellular automaton** flow model, simulated server-side.

**Water**:
- Source blocks are persistent (placed by player or generated).
- Flowing water spreads up to **7 blocks** horizontally from a source on flat ground.
- Water flows downward instantly (one block per tick).
- Water searches for the shortest path to a downward drop (within 4 blocks) and preferentially flows toward it.
- Two flowing water blocks meeting at the same position create a new source block (infinite water source mechanic).
- Water pushes entities in the flow direction at 1.39 b/s.
- Water breaks non-solid blocks it flows into (torches, flowers, redstone wire).

**Lava**:
- Same spreading model as water but **slower**: spreads 1 block every 30 ticks (1.5 seconds) in the overworld. A faster spread rate (e.g., every 10 ticks) is reserved for any future AxeNStax-native fire-rich dimension; the dimension itself is TBD and not part of alpha scope.
- Lava flows **3 blocks** horizontally (vs water's 7).
- Lava does not create source blocks when two flows meet.
- Lava ignites flammable blocks within 1 block.
- Contact with water: lava source + water = obsidian. Flowing lava + water = cobblestone. Water flowing onto lava source from above = obsidian.

**Performance**: Fluid updates are batched and processed with a limited budget per tick. If more than **1024 fluid updates** are pending in a single chunk, excess updates are deferred to the next tick. This prevents cascading fluid events from stalling the server.

#### Water Flow (Step 6 — Simple Spread; depth/flow/push delivered 2026-07-04)

Water source blocks spread to adjacent air blocks (4 cardinal directions + downward).
Horizontal spread limited to 7 blocks from nearest source. Water always tries to
flow down first.

- Spread rate: 5 Hz (every 4 game ticks)
- Budget: 64 blocks per tick to prevent frame spikes
- Since 0.11.0, removing a source queues checks of that cell, its four
  horizontal neighbours and the cell below. The former search stopped after
  seven steps including vertical drops, leaving water at the foot of a fall.
  Each change now queues the same checks downstream, up to 64 neighbourhoods
  and 64 changed cells per fluid tick. Water above feeds a fall. On the flat,
  a flow takes the level one beyond its best remaining feed. A later pour
  can strengthen an existing flow. Past level seven it drains and clears its meta. A pool
  below cannot feed a waterfall upwards. Sources stay put, and unsupported
  spread entries woken by bucket collection do not immediately refill the
  hole. Collecting between two sources wakes the remaining sources on
  both local and hosted worlds. See `water::retraction_tests` and `test_integration::use_edits`.
- World-gen water (oceans, caves) registered as sources on chunk load; a load
  registers only cells whose meta reads as a source, never a flow (below, and
  Spec 02 §7.5 "What is a source", 2026-11-09)
- Sand/gravel falling into water displaces it

**Falling blocks (`falling_blocks.rs`).** Every 4 ticks, each sand or gravel block
within 16 blocks of a player (a square, the full height) that has air or water
under it moves down one cell. The order is by player, then x, z and y upwards,
and each block moves once a pass. From 0.11.0 the renderer interpolates a
moving block from the vacated source to its actual destination over these four
ticks. Only the moving cube is rendered until the destination mesh is
restored, while collision, interactions, water and persistence follow the
existing authoritative cell updates. A joiner animates an adjacent matching
source/destination pair when both arrive consecutively and match its prior
cells. A coalesced, interrupted or unrecognisable update shows the new terrain
immediately. Reduce motion and large falls beyond the bounded moving-cube
budget use immediate terrain updates.

- **Cost (fixed 2026-12-13).** The pass used to read every cell of the 33 x 33
  square, from the bottom to the top of the column, again for each player. Ten
  players on a server with nothing falling spent most of the 50 ms budget on it five
  times a second. Now each chunk counts the blocks it holds that fall
  (`Chunk::has_falling`, over `block::falls`; runtime only, never saved), and
  the pass reads only those chunks, once each however many players stand near.
  The same blocks fall in the same order. Two tests hold this: one compares the
  result with a full scan, one counts the chunks read for a crowd of ten.
- A new falling block goes in both the registry's `gravity` flag and
  `block::falls`; a test compares them.

**Depth levels (2026-07-04).** Every flow cell carries a depth level 0–7 in the
**meta AUX field** (bits 5–7, `meta.rs`): 0 = source or full falling water, 1–7 fades
with horizontal distance. Worldgen ocean cells carry no meta entry (⇒ level 0) so the
greedy top-face merge is preserved (level is part of the merge key, `mesh.rs
greedy_water_face`). Renders at `water_surface_height(level) = (8−level)/9` (source
≈ 0.889 like MC); a cell with water above it renders full-height (`FULL_COLUMN` key).
Levels persist via `WorldSave.block_meta` and reach remote clients in
`BlockChange.meta` (the client apply path now applies meta —
`World::apply_remote_block_change`). **No protocol bump, no chunk-format change.**

**Source or flow, across a load (2026-11-09).** Falling water is level 0 too, so
it carries a mark in the meta STATE field (1, `fluids::falling_meta`); lava flows
carry a level the same way (AUX 1–3 sideways, the falling mark down,
`lava::place_flow`). A WATER or LAVA cell is a source when its byte has neither
(`fluids::is_source_meta`): a placed source's byte is 0, worldgen fluid has none.
`register_column_sources` registers (and, for lava, wakes) only sources, so after
a reload or walk-away a poured sheet still drains when its source goes and a lava
rim does not creep. Before, every fluid cell came back from a load as a source.

**Infinite pool (MC parity, 2026-07-04).** A flow cell with ≥ 2 horizontal source
neighbours is promoted to a source (the classic 2×2 infinite pool),
`water.rs::horizontal_source_neighbours`.

**Flow vector + current push (2026-07-04).** `water::flow_vector(world, x, y, z)
-> Option<[f32;3]>` — pure, unit-length; derived from the depth-level gradient,
pulled toward edge-drops, downward while falling; `None` for still water. Flowing
water pushes entities (`entity::tick_entities`) and swimming players
(`physics.rs` swim branch) by `FLOW_PUSH = 0.02` blocks/tick² horizontally — items
ride streams; you can always swim against the current. **This fn is the designated
query API for the Electricity Phase 4 **Water Wheel** (its first consumer, shipped
2026-09-06 — `power::has_current_neighbour` calls it on the wheel's four horizontal
neighbours and the cell below), boats, and item streams — build against it, do not
re-derive flow.**

**Step-side strips — SHIPPED 2026-07-06 (pets-debt-water wave, water seam
fix).** The v1 seam is closed: side faces previously only emitted against AIR,
so where two flow cells of different level touched, the taller cell's exposed
vertical strip between the two surfaces was never meshed (a see-through gap).
`greedy_water_face` (`mesh.rs`) now runs a second emission pass per horizontal
face — when the neighbour is WATER and this cell's surface is higher than the
neighbour's, it emits a strip spanning `[neighbour_surface, this_surface]`
(a `FULL_COLUMN` neighbour reads full height, so the already-correct submerged
case is untouched). Step strips are per-cell-pair (heights vary) so they don't
greedy-merge — cost stays shoreline-local. No shader/vertex-format/renderer
change (`fs_water` untouched), no save surface.

Not yet implemented: shortest-path-to-drop flow preference, water breaking
non-solid blocks it flows into, waterlogged blocks.

### 7.3 Fire Spread — SHIPPED 2026-07-04 (gap-fill wave)

Implemented in `fire.rs` (`FireSystem`, scheduled-event queue — the leaf-decay
idiom), driven from BOTH `GameState::tick` and `GameServer::tick` on the 5 Hz
fluid cadence. `FIRE` block id 304: non-solid, light 15, no drop, procedural
flame texture (`TEX_FIRE` 449).

- **Ignition**: flint & steel / Magnesium Firestarter right-click on a flammable
  block sets the struck block alight (a keg's fuse likewise), from the selected hand,
  as the one `Action::Use`; flint and steel wears only when the strike took, and a
  door, trapdoor or fence gate keeps its own Use. (Revised by Tier 3 S2, 2026-11-17:
  it lit the clicked-face cell, and the keg and flame arms never ran. Inside a place,
  in Survival, only a person of the place may strike a player-built block, and a
  guest's strike on one is refused with nothing worn: `places::protect::spares`,
  Tier 3 §7.5. A Mirror joiner's strike is a request, `HostedServer::serve_strike`,
  answered `NotHere` when refused; a Strict seat sends none.)
  Lava ignites adjacent exposed flammables (deterministic one-in-12 roll per
  settled lava cell, `ignite_from_lava`).
- **Flammability**: `block::flammable(id)` — derived match over the wood
  families (logs | leaves | planks), the `light_emission` idiom. Extend there,
  never inside FireSystem (mod-API friendly).
- **Spread = consumption**: every ~30 ticks (+ position jitter) a burning cell
  converts one hash-picked adjacent flammable into more fire. Gated by
  **`WorldMeta.fire_spread_enabled`** (default true, `explosives_enabled`
  pattern end-to-end; off = MC `doFireTick` off — ignite/burnout still work).
- **Burnout**: no adjacent fuel → out after ~1 event; absolute age cap 12
  events; **active-cell cap 256** (`MAX_ACTIVE_FIRE`) — a forest fire
  self-limits, no runaway world-burn.
- **Rain douses** (40%/event roll), gated on the server's OWN authoritative
  weather window (`GameServer.weather`, see "Weather sync (P9)" below) — a
  hosted/dedicated world's fire-dousing rain now agrees with the rain every
  client is shown, instead of each side rolling a private (and different)
  window.
- **Keg interop**: fire adjacent to a Blasting Keg lights its fuse
  (`charge = KEG_FUSE_TICKS`); `detonation_permitted` still gates the blast.
- **Contact damage**: standing in fire = 1 HP per 0.5 s (half lava's 2 HP),
  armour-reduced. No lingering "on fire" status yet.
- Persistence: FIRE cells survive as blocks; `register_column_fires` re-adopts
  them on load/stream (lava idiom).

Deferred: burn-time/flammability tiers per block family, lingering after-burn
status, fire-charge/dispenser ignition, animated flame texture (disk-pack
strip), fire spreading diagonally/upward MC-style.

#### Thunderstorms + lightning — SHIPPED 2026-07-05

~1 rain in 7 upgrades to a thunderstorm for the same window (`h % 10 == 0`
among the rain rolls; it was 1 in 3 until v0.2.32, and the deterministic
timeline then made a new world's first three rains, at 2, 5 and 8 minutes,
all storms: the playtest's "lightning happens too often"). The roll hashed the
tick alone, so every world had the same timeline and the storms came bunched
(three in the first 32 minutes of every new world). Since the v0.2.32 review it
is a splitmix64 finaliser of the tick and the world seed (`weather::roll_hash`),
so each world has its own weather at the same rates, and the server, a lending
host, a standalone client and a joiner's presentation-only bolts (it has the
seed from `JoinAccept`) all roll the same. (`weather_storm_until`,
transient like the rain timer — nothing saved). While storming, a strike rolls
every 8 s (55%, deterministic tick hash, `weather::STRIKE_EVERY_TICKS`), so a
storm's bolts come bunched and then the sky clears, within ±24 blocks of player
0: a white **sky flash** (decaying boost layered onto the sky brightness, +0.35
and a 0.25 white wash since v0.2.32, which the playtest found "too intense" at
+0.8 and 0.7 — the P1 light split means terrain relights for the blink), a
spark-column **bolt**, a **thunder** rumble (`audio::play_thunder`; softened
2026-11-12, see "Thunder sound" below), and
the strike **starts a real fire** at the surface through `FireSystem::ignite`
— so the fire toggle, burnout, rain-douse and cap rules all apply (a storm
usually douses its own fires: rain is falling). The strike roll + presentation
(flash/bolt/thunder/ignite) stay client-side, driven from whichever window the
client currently has (self-rolled in single-player, synced on a joined
client — see below) — this is the known **dual-sim** debt (CLAUDE.md "Single-
player bypasses GameServer"): a remote client's own lightning bolt is not
server-broadcast to other players, and its ignite-through-`FireSystem` call
races the server's own fire sim rather than being routed through it. Left as
is; fixing it is the general dual-sim unification, not a weather-specific fix.

**Thunder sound (softened 2026-11-12).** The first playtest of 0.2.35 called thunder "basically a jump scare": the old recipe was a 52 Hz tone plus *white* noise, both at full amplitude at t = 0 (peak about 0.70, against 0.3 for a block break), played in the same tick as the flash at the same loudness wherever the bolt landed, so on laptop speakers (which cannot play 52 Hz) it was a sudden hiss. The rules now:
- **Envelope.** A rumble that swells and rolls off: both layers start at exactly zero, rise on a smoothstep to a peak 0.30 to 0.35 s in (50% of peak at about 0.18 s, never before 150 ms), then roll off to nothing at 2.0 s.
- **Recipe** (`audio::THUNDER_LAYERS`): a 100 Hz tone (volume 0.09) under noise low-passed at 400 Hz by two one-pole filters (volume 0.15, scaled back to white noise's RMS so the volume is comparable). Peak absolute sample at most 0.35, about half the old one. Mid-band (150 Hz to 1 kHz) energy is higher than before, high-frequency (above 2 kHz) energy far lower.
- **Distance.** Gain falls with the distance `d` from the player's eye to the bolt's ground point: `1 / (1 + (d - 3) / 18)` for `d` over 3 blocks, so `gain(3) = 1`, `gain(30) = 0.4`, `gain(34) = 0.37` (`thunder::gain`). A far bolt is not made duller (no extra filter; the quieter level carries the distance).
- **Flash first, then the rumble.** The rumble starts `0.25 s + 0.02 s per block` after the flash (`thunder::delay_secs`; about 0.3 s close, 0.93 s at 34 blocks), held in whole 20 TPS ticks by a countdown queue on the client (`thunder::ThunderQueue`, stepped once per logic tick, cleared on a world change). **This delay is deliberately not physical**: real thunder would arrive within a hundredth of a second at these distances. It exists so that the flash warns the player before the sound does. Every presented strike goes through `GameState::present_strike`, so standalone, a lending host's server strikes and a joiner's presentation-only bolts all get the distance and the delay.
- **Thunder slider.** Settings, Sound, "Thunder", 0 to 100% (`GraphicsSettings::thunder_volume`, default 100% of the new sound; a settings file without the field loads at 100%). It is squared like the master slider (`audio::effective_gain`) and multiplies with the master volume, Mute and the distance gain; it is read when each rumble plays.
- **Both backends** play the same synthesised samples. Native renders the recipe at the product of the master gain and the per-strike gain. Web renders it once at unit gain into the cached `AudioBuffer` and plays it through a throwaway `GainNode` (per-strike gain) into the master node; the delay is the client's tick countdown on both.
- **Tests** (`audio.rs`, `thunder.rs`, `graphics_settings.rs`): attack, peak, high-frequency ratio against the retired recipe (kept in the test module, so the checks fail on it), a mid-band floor at 30 blocks so "quieter" cannot pass by being silent, the gain, the delay and the queue, and the slider's default and old-file load.

#### `/weather` — the sky on command — 2026-11-13

`/weather <clear|rain|storm|thunder> [seconds]` (a cheat, like `/time set`; `thunder` means `storm`). With no number, `clear` lasts 20 minutes (24,000 ticks) and `rain` and `storm` 5 minutes (6,000 ticks); a number is 1 to 3600 seconds, more is capped ("capped from N seconds"), and 0, a negative number or a non-number is an error with the usage line. After it the natural cycle resumes. Tab completes the four words; `/help` lists it.

- **Clear means clear.** `weather::advance` rolls new rain whenever `tick >= rain_until`, once a minute, so ending the rain alone left the sky clear for at most a minute. `Weather` therefore has a third field, `clear_until`: `advance` rolls no rain while `tick < clear_until`. `clear` sets `rain_until = storm_until = 0` and `clear_until = tick + duration`; `rain` sets `rain_until = tick + duration`, `storm_until = 0` (so `/weather rain` during a storm ends the thunder, and the invariant that the storm window is a subset of the rain window holds) and `clear_until = 0`; `storm` sets `rain_until = storm_until = tick + duration` and `clear_until = 0` (`weather::command_window`).
- **The authority writes it.** On a world lent to its server the server's `sim_clock` phase owns the window and would overwrite a client-side write on the next tick, so `GameState::write_weather` writes the server's (`GameServer::write_weather`) and this client's copy, as `write_clock` does for the time; the phase steps from it, and `ClockReadback.weather` reads the whole window, hold included, back. A `--no-lend` host's server copy is refreshed from the client's each tick (the hold is translated into the server's tick frame with it). Standalone has only the client's. A joiner gets what it gets for `/time set` today: `permission denied: /weather` (a joiner runs commands at `OpLevel::None`), nothing changes, and there is no multiplayer command sync. No protocol change: the wire carries rain and storm as ticks left (`Weather::ticks_left`), which is all a joiner needs; the hold is the authority's, and a joiner's own copy (`Weather::from_ticks_left`) never has one because a joiner rolls no weather.
- **Saved.** `clear_until` is saved with the clock as `WorldSave.weather_clear_until` (field 62, format 70; Spec 02 §8.4), not inside `SavedClock`, whose positional encoding sits mid-stream. An older save loads with no hold. A trial's weather lock pinning `clear` or releasing drops the hold with the rest of the window (the trial wins), and entering a world resets it with the rest of the clock.
- **Refusals.** In the Workshop ("The Workshop has no weather") and while a trial's `weather_lock` pins the sky ("This trial sets the weather"): the lock is re-pinned every tick, so a command would be undone at once. Nothing changes and the World Integrity Ledger is not marked.

#### Weather sync (P9) — SHIPPED 2026-09-03

**Bug:** the dedicated/hosted server rolled its OWN weather via
`weather::server_raining` — `(tick / 1200)` hashed, a formula that differed
from the client's `weather::advance` (which hashes the tick directly) — so a
hosted world's fire-dousing rain never matched the rain any player actually
saw, and nothing about weather crossed the wire at all: every remote client
rolled its own private window, independently, and so did the server for fire.

**Fix — the server is now the single source of truth:**

- `GameServer` owns a `weather: Weather` field (`server.rs`), advanced every
  tick with the SAME `weather::advance` formula the client uses — `raining_now`
  (the fire-douse gate) is simply `tick_counter < weather.rain_until`.
  `weather::server_raining` is deleted; the old client/server formula
  divergence no longer exists.
- **Wire**: `StateUpdatePacket` (protocol v59) gains
  `rain_ticks_left: u32` + `storm_ticks_left: u32` — from
  `Weather::ticks_left(tick)`, a *duration* (ticks remaining), not the
  server's absolute `rain_until`/`storm_until`. This matters: the sync stays
  correct even when the server's and a client's `tick_counter`s have drifted
  apart (different join times, wrap, etc). `hosted_server.rs`'s
  `broadcast_state` fills both fields on every broadcast.
- **Client apply**: a joined client (`remote_client.is_some()`) does NOT roll
  its own window in `GameState::tick` any more — `network_receive` reads
  `rain_ticks_left`/`storm_ticks_left` off the latest `StateUpdatePacket` and
  reconstructs the absolute window relative to the CLIENT's own tick counter
  via `Weather::from_ticks_left(tick_counter, rain, storm)`, mirroring how
  `reserve_richness`/`reserve_target_sats`/`reserve_current_sats` are applied
  from the same packet. `GameState::tick`'s weather block then just reads that
  synced window back (rather than calling `advance`) before rolling the
  (still client-side/presentation) lightning strike from it.
- **Hosting**: when a player hosts (`HostedServer` driving a `GameServer` from
  the host's own main loop), the HOST's `GameState` stays the sim owner for
  its own local player's weather (unchanged — it still calls `advance` every
  tick, since `remote_client` is `None` for the host). Before each
  `HostedServer::tick()`, `game_loop.rs` pushes the host's current
  `weather_rain_until`/`weather_storm_until` into `hs.server.weather`, so
  remote players receive exactly what the host sees and the server's own
  fire-dousing agrees with the host's rain, not a separately-rolled window.
  The dedicated `--server` path (no host `GameState`) has no one to push from,
  so it just rolls itself via `GameServer.weather`'s own per-tick `advance`.
- **Version compat**: a pre-v59 (v58) server sends no `rain_ticks_left`/
  `storm_ticks_left` at all; the fields are `#[serde(default)]` so those slots
  read as `0`, and a v59 client reads that as permanently clear — an
  acceptable degrade. In practice this is moot: `hosted_server.rs` rejects a
  `protocol_version` mismatch at JOIN, before a `StateUpdatePacket` is ever
  exchanged, so a v58-shaped packet never actually reaches a v59 decoder.
  (bincode's positional decode is, in fact, NOT graceful about a genuinely
  shorter byte stream — `#[serde(default)]` only helps a self-describing
  format like JSON; see `game/engine/src/protocol.rs`'s
  `state_update_from_a_shorter_older_peer_is_rejected_not_defaulted` test and
  `save.rs`'s `read_tail` for the documented gotcha and its real fix pattern,
  not applied here since the version gate already makes it unreachable.)

#### The Workshop has no weather — FIXED 2026-07-31

**Bug (the tester, 2026-07-31):** it rained, and lightning struck, inside the
Workshop. The Workshop is an indoor authoring space on a void platform, so
weather over it is nonsense on its face — but a strike is worse than cosmetic:
the bolt ignites through `FireSystem` like any other fire, so a storm could set
light to the parked, half-finished projects the player deliberately left
standing there.

**Correct approach:** both rolls are gated on `world_has_weather(is_workshop)`
— the same hard `is_workshop` guard the mob spawner (`entity.rs`) and Satoshi
(`satoshi.rs`) already use, keyed off the **runtime** `World` flag rather than a
saved meta field so existing Workshop saves are fixed without a migration.

The rolls moved out of the middle of the client tick into `weather.rs` as pure
functions (`advance`, `strike_roll`), which is what makes the exclusion
testable. Guarding at the **source** is what makes it complete: every
downstream consumer — 3D rain particles, the 2D rain overlay, the hoe’s watering indicator,
fire dousing, the sky flash — reads `weather_rain_until` / `weather_storm_until`
/ `lightning_flash`, so zeroing those three covers all of them with no
consumer-side special cases. `advance` returns `CLEAR` rather than merely
skipping the roll, which also **cancels a window carried in from the world you
just left**: walking out of a downpour into the Workshop stops the rain at the
door instead of waiting it out. `lightning_flash` is zeroed on the same branch
so entering mid-storm doesn't strobe the sky on the way in.

The dedicated-server leg (`GameServer.weather`, gated the same way via
`world_has_weather(is_workshop)` in `server.rs::tick`) is gated too, or a fire
in a hosted Workshop would be put out by rain that isn't falling. **The
client/server formula divergence this originally documented (`tick / 1200`
hashed vs. hashing the tick directly) was resolved by the "Weather sync (P9)"
work below** — the server now runs the exact same `advance` the client does,
so `server_raining` (and the divergence) no longer exist.


**The Workshop is always day (2026-11-12).** `World::effective_world_time` returns solar noon whenever `is_workshop` is set, whatever the `time_lock` says, because the one light rule (Spec 03 §4.7) leaves a Workshop's working copies nearly black at midnight and a Workshop is an authoring room, not a place to wait out the night; `WorldMeta::mark_workshop` also writes `time_lock = "day"` into new Workshop metas, and the runtime flag covers saved Workshops (still `"cycle"` on disk) without a migration.

#### Wind — SHIPPED 2026-09-07 (Wind, Copper & Electricity wave)

> **Name (2026-12).** The block is the **Wind Turbine** to the player: it makes electricity, so it is not a mill. It was called the Windmill before 2026-12. The code keeps the old identifiers (`WINDMILL` 318, `WINDMILL_TURNING` 319, `PowerDeviceKind::Windmill`, `TurningSource::Windmill`, texture keys `blocks/windmill*`), so saves and the wire are unchanged, and `/give`, kits and arenas accept `windmill` alongside `wind_turbine`.

`wind.rs` is a **pure, deterministic** derived signal — never saved, never
synced, no protocol change — so a hosted world's Wind Turbines behave identically
on the server and on every client. `wind::sample(tick, weather, seed, y)` is a
function of state every side of the wire already agrees on: the tick counter,
the synced weather window (`GameServer.weather`, "Weather sync (P9)" above)
and the world seed, plus the querying position's height.

**Formula:**

- **Base breeze** — two octaves of smooth value noise over `tick` (periods
  ≈2400 and ≈9000 ticks, so a gust builds and dies over 2–7 real minutes, not
  frame to frame), mapped to `0.10..=0.60`.
- **Weather** — `+0.25` while it rains, `+0.50` in a thunderstorm. A storm is
  a subset of the rain window, so these do **not** stack — the storm figure is
  the total.
- **Altitude** — `+0.010` per block above `SEA_LEVEL`, capped at `+0.30`. The
  cap lands **30 blocks up** — inside the alpha world (ceiling `SEA_LEVEL +
  33`), so "build it high" is a real, reachable lever. (The first tuning used
  `+0.004`/block, needing +75 blocks for the cap — outside any legal build, so
  altitude wasn't really a lever at all; retuned before ship.)
- Speed is clamped to `0.0..=1.0`. Direction is slow seeded noise (~5-minute
  period) quantised to the eight compass points; the Wind Turbine itself is
  omnidirectional this wave — direction currently only drives the F3
  read-out and hover label.
- One sea-level sample is taken per tick and lifted per-turbine via
  `wind::with_altitude` (cheaper than re-running the noise per turbine; exactly
  equal to sampling at that height directly, since `altitude_bonus(SEA_LEVEL)`
  is zero).

**Player-facing words** (`wind::word`, hover text + F3 overlay): **calm**
`< 0.20`, **light** `< 0.35`, **fresh** `< 0.60`, **strong** `< 0.85`,
**gale** `≥ 0.85`.

**The Wind Turbine turn rule** (`power::windmill_turns` / `windmill_is_exposed`):

- **Exposed** — clear sky for `WINDMILL_SKY_SCAN` (8) cells directly above the
  turbine, **and** at least two of its four horizontal neighbours clear. An
  enclosed turbine never turns, however hard it blows.
- **"Clear" is SOLIDITY OR FLUID, not "not AIR."** `blocks_wind` reads the
  block registry's `solid` flag plus `block::is_fluid` (water/lava collide
  like solids but were never `solid`) — so glass, leaves, water, lava and snow
  layers all block the wind, while a Cable, torch or sapling standing on the
  turbine's own output face does **not** (found as a real bug: without this, a
  turbine could not be wired up through the one face that makes sense).
- **Hysteresis** — `WINDMILL_START = 0.35` to start turning from still,
  `WINDMILL_STOP = 0.30` to stop once turning; the gap stops a lull flickering
  the turbine on and off. Sea-level duty cycle on a clear day sits ~0.38–0.51
  across seeds (by design — intermittent); at +30 it is ~1.00 (a hilltop turbine
  effectively never stops on a clear day — noted as a tester feel
  question: if a hilltop turbine should still stutter occasionally, the lever is
  `ALTITUDE_CAP`, not `ALTITUDE_PER_BLOCK`).
- A transition (still → turning or turning → still) swaps the block to/from
  the `WINDMILL_TURNING` twin exactly once, pushes a `BlockChange`, marks
  dirty and notifies neighbours — the Water Wheel's shape exactly.

**`weather_lock` is a LOCAL-tick pin, not a world rule.** A Trial can pin the
sky (`ScenarioDef.weather_lock` — `"clear"` / `"rain"` / `"storm"`), which is
how a wind turbine trial guarantees a breeze. It is applied in exactly one place:
the single-player / local client tick, after `weather::advance` and before the
power step samples the wind. `GameServer::tick` knows nothing about it, so on a
**joined** client the v59 weather sync would overwrite the pinned window with the
host's own the next time a `StateUpdatePacket` landed. Trials are therefore run
in a fresh local world (the Trials arena, or `/scenario <token>` in your own),
which is where they are launched from anyway. The pin is re-stamped every tick so
it cannot elapse mid-run, and `weather::apply_lock` drops the residue the moment
the lock is released or changes value — otherwise the last stamp, a full in-game
minute ahead, would have left the player standing in the trial's storm for up to
60 s after it ended. The Workshop still wins over any lock: an indoor room never
has weather, so a trial run in one cannot conjure a storm indoors.

Two block ids (`WINDMILL` 318 / `WINDMILL_TURNING` 319, the Steam-Generator
idle/active twin pattern), `PowerDeviceKind::Windmill` appended last
(bincode-positional). No light emission, no meta byte, no protocol bump for
the block itself. Full design + implementation notes:
`docs/foundations/2026-06-17-electricity-power-logic.md` §5 Phase 4,
`docs/superpowers/specs/2026-09-07-wind-copper-electricity-wave-design.md`.

### 7.4 Crop Growth and Farming

> **Superseded.** See §3.9 for the four-stage growth model, per-plant timing, light gate, watering indicator and harvest behaviour. The crossed-out draft below is historical.

~~**Farmland**: Created by using a hoe on dirt or grass. Farmland is a block with a moisture level (0-7). Farmland within **4 blocks** (horizontally, including diagonals) of a water source block has maximum moisture (7). Dry farmland (moisture 0) reverts to dirt after a random interval.~~

~~**Crop growth**:~~
- ~~Crops are planted on farmland and progress through growth stages (typically 8 stages, 0-7).~~
- ~~Each random tick, a crop has a chance to advance one growth stage. The chance depends on:~~
  - ~~Light level (minimum 9 for growth).~~
  - ~~Hydrated farmland (2x growth rate vs dry).~~
  - ~~Surrounding crops (monoculture penalty: same crop adjacent slows growth. Alternating rows is optimal).~~
- ~~Average growth time (wheat, hydrated, optimal layout): ~24 minutes (real time).~~
- ~~Bone meal equivalent forces 1-3 growth stages immediately (with particle effect).~~

~~**Growth is driven by random ticks**: Each game tick, the server selects `randomTickSpeed` (default: 3) random block positions per chunk section (16x16x16) and applies random tick behaviour. This is the same model Minecraft uses. Crop growth, leaf decay, grass spread, and other gradual processes all use this system.~~

#### Leaf Decay (Step 6)

When a log block is broken, leaves within 5 blocks are queued for support checks.
A leaf is supported if BFS through adjacent leaves reaches a log within 4 steps.
Unsupported leaves decay with random 5.4-21.6s delay for natural appearance.

- Check rate: 5 Hz, budget 16 leaves per tick
- Decay rate: 8 leaves per tick
- **Sapling drops SHIPPED 2026-07-04**: ~1 in 20 decayed leaves drops its species'
  sapling (deterministic position+tick hash; `LeafDecaySystem::take_sapling_drops`
  drained by the game loop, which spawns the item entity). Sticks/apples still future.

#### Saplings — plant + grow, SHIPPED 2026-07-04 (gap-fill wave)

The renewable-tree loop, previously data-only. One planted-sapling block per
species (`SAPLING_OAK`..`SAPLING_RUBBER`, ids 307–313, non-solid, shared
`TEX_SAPLING` sprout tinted by block colour):

- **Plant**: sapling materials map via `material_as_placeable_block`; the place
  path gates on the existing `sapling::can_plant_sapling_at` (target AIR + grass/
  dirt below; tilled soil reserved for crops) with a toast on refusal.
- **Grow**: `growth::advance_saplings` on the crop cadence — each sapling rolls a
  deterministic 1-in-30 per scan (~5 min average), light ≥ 9 gate (crops parity);
  a hit consumes the sapling and stamps `tree_shapes::place_tree` (the REAL
  worldgen shapes) writing only into AIR, so builds beside a sapling are safe.
- **Obtain**: leaf-decay drops (above) + breaking a planted sapling returns it.
- Client-loop only today, like crops — moves server-side when crops do.

#### Bee-honey loop — LIVE 2026-07-04 (gap-fill wave)

The fully-tested-but-never-called Spec 28d hive machinery is wired:

- **Wild hives**: ~1 tree in 12 carries a `BEE_HIVE` on its trunk side at gen
  time (deterministic per (x,z,seed)), starting part-stocked (2 honey, 1 bee) —
  THE honey source; no crafting recipe (`bee_hive` block-entity inserted at gen).
  The hive data is inserted only when none is there yet: block entities outlive
  a pristine column that streams out, so a re-entry regenerates the block but
  never refills a hive the player has emptied.
- **Accumulate**: every 1200 ticks a hive with a Bee entity within 8 blocks
  gains 1 honey (`bee_hive::bee_within` + `deposit_honey`, cap 5). The full
  enter/leave-hive bee-AI wiring can replace this sweep without touching the
  harvest side. The sweep walks hive STATES, so every hive needs one: a
  placed hive (a broken one placed again) gets an empty state the moment its
  block is written (`World::set_block`, C3b-fix-e, 2026-10-08; every seat's
  placement passes there, and since C3c-2-fix (L6) a hive set or pasted by
  `/we` too: `worldedit::write_cell` drops the old block's state BEFORE the
  write, where it used to remove the new hive's straight after). Before that fix a re-placed hive had none — a break
  drops the state and, since C3b-2-fix, a refused click creates none — and
  never filled. Known limit: a stateless hive already in a save from before
  the fix gets no state on load; breaking and placing it again fixes it.
- **Harvest** (right-click, `resolve_right_click`): Bucket → 1 Honey Jar
  (bucket consumed, milking idiom); Shears → 3 Honeycomb (durability); empty
  hive/hand → guidance toast.
- **Quest closure**: HoneyBottle restored to the Brewer pool (removed 2026-06-22
  as an un-completable dead-end); the obtainability guard test updated.

#### Snow layers — SHIPPED 2026-07-04 (gap-fill wave)

`SNOW_LAYER` (314), `BlockShape::SnowLayer`: a thin bottom slice `(AUX+1)/8`
blocks tall (collision = render). The tundra/mountain snowfall painter now
ACCUMULATES: AIR → 1 layer, existing layer +1, the 8th converts to the full
`SNOW` block. Hand-placed layers start at 1. Still biome-gated + deterministic
(no weather-snow state exists yet).

#### Schematic-UX hints (TB-10 "i dont get it") — SHIPPED 2026-07-04

Two persistent HUD hints replace one 4-second toast: (a) while a **Plan is the
held item** — bottom-centre guidance that switches on aim ("right-click the
GROUND to build" vs a warning that a WALL click hangs it as a picture and
consumes it — the overload that confused the playtest); (b) while the **ghost
placer is active** — controls stay on screen ("Left-click build · Q/E rotate ·
Right-click cancel"). `hud_ui::{plan_hint_text (pure, tested), draw_plan_hint,
draw_ghost_controls}`.

#### Steed persistence — SHIPPED 2026-07-04 (gap-fill wave)

First local ride marks a Horse/Donkey/Mule as **kept** by its genuine local
seat. D2c-2 keeping (2026-10-13): a signed joiner's accepted first mount keeps
a wild steed by its verified npub; guest riding creates no durable keeper.
Later riders do not replace a keeper, and legacy local keeping is never
automatically transferred to an npub or a reused connection slot. Kept steeds
persist through appended `SavedTamedPetData::Steed3` (frozen HorseData gameplay
fields, explicit Npub/LegacyLocal keeper and marker-safe cargo); old `Steed`
and `Steed2` remain readable. Native, WASM resume and dedicated startup share
the same saved-pet restoration helper. A kept authored steed is captured once,
without a second wild Authored row. Wild steeds still re-scatter; first keeping
removes `Scattered`, so ordinary column unload cannot discard kept cargo.

### 7.5 Day/Night Cycle

| Parameter | Value |
|---|---:|
| Full day/night cycle | 20 minutes (real time) |
| Daytime duration | 10 minutes |
| Nighttime duration | 7 minutes |
| Sunrise/sunset transition | 1.5 minutes each |
| Time at dawn | 0 ticks |
| Time at noon | 6000 ticks |
| Time at sunset | 12000 ticks |
| Time at midnight | 18000 ticks |
| Ticks per cycle | 24000 |

**Light level**: The sky light level varies with time of day. At noon, sky light = 15. At midnight, sky light = 4. This affects:

- **Mob spawning**: Hostile mobs spawn in light level <= 0 (block light + sky light adjusted for time). During the day, surface light is too high. At night, unlit surfaces become spawn-eligible.
- **Crop growth**: Requires light level >= 9.
- **Player visibility**: Affects render brightness (gamma). The client renders the day/night transition smoothly.

**The bed is two blocks (playtest 2026-12-01, P3, owner "Two-block bed").** Before this the bed was one full cube whose
pillow always lay on the cell's north edge (nothing ever stamped a facing for it). As built now:

- **Placing.** The clicked cell becomes the FOOT and the HEAD goes one cell further the way the player looks
  (`block_shape::facing_from_forward`), so the pillow points away from the player. The foot's meta is stamped by
  `placement_meta` (`bed::foot_meta`); the head's is `bed::head_meta` (Spec 02 §1.3, two-cell blocks). The bed is
  refused before it is taken ("No room for the bed: it needs two free blocks side by side on solid ground.") unless
  the head cell is AIR, both cells stand on a solid block (`bed::placement_refusal`) and, outside Creative, the head
  is not in another player's plot (`GameState::bed_placement_refusal`). A local seat (single player, a host) writes
  the foot by the generic placement (paid once, the Place free decision once) and the head right after with the
  foot's author, placed and free bits, as a door's top half; a host broadcasts both cells.
- **A joiner (Mirror and Strict, hosted and dedicated).** The client predicts both halves but sends only the foot
  (Mirror: the plain placement; Strict: its typed `Edit`). The server derives the head: `validate_block_edit_as`
  refuses the foot (`EditRefusal::NoRoom`; Strict counts it stale-world) unless the head cell is AIR, both cells are
  supported and the head passes `cell_permitted` (loaded, in the world, plot, Commons, guest rule, economy block);
  a refusal sends BOTH cells back, so the predicted head is undone. Accepted, `apply_edit_world` writes the head
  (`HostedServer::derived_bed_head`) with the foot's author, placed bit, free bit and deed, and finishes and broadcasts
  it at once (`finish_edit_world`). The server's copy of the inventory pays one bed (the foot is the plain placement; the head takes
  nothing). A Strict bed placement takes two edit credits, as a door's does. No wire or save change.
  **S11b G3a (2026-12-03, independent re-check):** the server refuses (`NoRoom`, `HostedServer::judge_bed_edit`) any bed
  edit over a bed half (a second player's bed onto a cell a bed already holds, or any change of a bed cell's meta):
  before, a stale Mirror placement re-faced one half, leaving two lone halves that each broke for a bed (one paid bed,
  two items). A bed HEAD sent on its own is refused too (a head is only ever derived from its foot). On any refusal
  the edit's own predicted head and the standing bed's other half are sent back. A Mirror client's paid bed
  placement refused for its room (`NoRoom`: no room for the head, or a bed already there) gets its bed back: the
  server's copy is charged as the placement would have been and the bed handed back by an `InventoryGrant`
  (`refund_refused_bed`; nothing back when the copy does not hold it). Strict undoes its reservation from the refusal.
- **Breaking.** Breaking either half removes both and yields ONE bed (the broken half's own `break_yield`; the
  other half is cleared with its meta and placed bit and drops nothing), in Survival and Creative, as a door. A
  joined client sends only the half it broke; the server derives the other (`clear_pair`), asks every permission of
  its cell before either goes (`cell_permitted`: the plot, the economy block, Commons and the guest rule, in Mirror
  and Strict alike; before S11b G3a Mirror skipped the plot, so a bed with its foot in another player's Plot and its
  head outside could be cleared from the head), and a Strict break takes two credits.
- **A `--no-lend` host (BRIDGE).** Its client writes both halves in its own copy and sends both cells to its owning
  server; since S11b G3a the server treats the bed as ONE edit there too: the foot derives the head (judged with it,
  so a head the server would refuse, e.g. in a column it has not loaded, refuses the whole bed), the host's own head
  edit that follows is the same cell and passes as no change, a head sent alone is refused, and a break of either
  half clears the pair (`finish_edit_world`), so the server never keeps one collectible half. Known gap: the server
  copy's bed, like every edit a `--no-lend` host makes there, has no placed bit and no author (CLAUDE.md `--no-lend`
  entry). A lone half (a blast took the
  other: explosions drop nothing) is a whole bed on its own: it sleeps and drops one bed.
- **Sleeping, spawn, the night skip** read `block == BED`, so either half works, unchanged.
- **Looks.** A half is a 9/16-tall mattress (`BlockShape::Bed`, the same box for collision). The bed top tile
  spans the whole bed: the head shows its upper half (the pillow), the foot its lower half (the quilt and the foot
  board), each turned by the facing (`mesh`'s top-face quarter turn); the sides show the whole side tile, squashed.
  No texture layer was added (the atlas is at the 512 floor). The item looks as before.
- **Old beds** (meta 0, every bed placed before this) and every bed written without meta (worldedit, Plans, village
  houses, structures) are **single** beds: one full-cube cell with the old look, which sleeps and drops one bed.
  Nothing is migrated. A Plan carries no meta (as for a door's facing), so a captured bed is rebuilt as two single
  beds, one bed item per cell (no dupe: the build took two).
- **Mixed builds.** No protocol bump: an older server running beside this client keeps a joiner's bed as one cell
  (its predicted head is corrected by the next resend of that column), and an older client draws this server's
  halves as two cubes.
- **Known gaps (accepted, not fixed; S11b G3 re-check, 2026-12-03).** (1) **Downgrade:** a world saved with a
  two-cell bed and opened in an older build (same save format) reads each half as a whole single bed, so mining both
  there yields two beds. (2) **Single-bed writers:** Plans, the Drafting Stamp, `/we` and village houses still write
  meta-0 single beds (above). (3) **The bed item's icon** is still the old cube.

**Sleeping**: If all players in a world (or a configurable percentage, e.g., 50%) sleep in beds, the night is skipped and time advances to dawn. Beds also set the player's spawn point. *(As built: a single player's night-time bed click skips to morning, sets their spawn and heals them to full. A joiner in someone else's world asks the server (C2a, Spec 04 §4.2f): at night, once a night, a bed in reach sets its server spawn point and heals it to full, but never skips the night — the clock is the host's until D4.)* Sleeping in a dimension without a day/night cycle (any future AxeNStax-native dimension where day/night is suspended) causes the bed to explode — a classic loot-pinata gag carried forward for the amusement of veteran block-game players.

### 7.6 Rail & Carts (Phase 1 — delivered 2026-06-10)

> Full spec and confirmed wire values: `docs/foundations/2026-06-09-rail-freight-logistics.md`.

Rail is the grounded replacement for "waystones" — timed, physical transport over real
in-world ticks. The same system serves freight haulage and player fast-travel.

**`genesis:track` block (id 260)** — flat, non-solid, transparent rail. Renders as a thin
ground slab. No rotation or facing field; carts auto-navigate by pathing to the single
onward track neighbour. `TEX_TRACK = 373`.

**Cart entity** — engine's first vehicle. ECS: `(Position, CartEntity, CartData)`. Omits
`OnGround`, so `tick_entities` gravity/collision skips it; driven by `tick_carts` (called
after `tick_entities` each tick). `CART_SPEED = 0.08` cells/tick (≈ 1.6 blocks/s).

**Pathing** — pure `next_track_step(at, came_from, is_track)`: finds the single onward
track neighbour. Returns `None` at a **terminus** (dead-end) or a **junction** (> 1
onward neighbour) — carts park at junctions in Phase 1 (no switching).

**Depot** — no dedicated block; a depot is **a chest placed adjacent to a track terminus**.
- *Load on dispatch:* parked cart at a depot chest pulls cargo aboard and departs.
- *Unload on arrival:* cart parking at a terminus with an adjacent chest dumps cargo into
  it. Overflow stays on the cart — freight is never silently lost.

The **Rail Rider** touch tip asks for an empty slot after placing the first cart. The spare cart in the kit would otherwise dispatch the parked cart without boarding it. A fresh Jump gets a seated rider off. See `rail_rider_switches_to_an_empty_slot_before_boarding`.

**Shared riding ticks (D2c-1, 2026-10-09).** Horses, donkeys, mules, Nostriches and carts share tick-based steering and seat follow across single-player, local host seats and joiners. Joiners mount by server request; the server moves and pins their bodies, ends rides on death or respawn, and broadcasts occupied seats (Spec 04 §4.2h). Horse-family steering is 0.3 blocks per tick along camera axes, with ground-only jumps and sneak dismount. Nostrich acceleration and turning run once per 20 TPS tick, using the existing constants: base-to-maximum acceleration now takes 2 seconds rather than approximately three times faster at 60 FPS. This intentional feel correction is not retuned. Nostrich sneak below the dismount speed and insufficient speed over water end the ride. Cart jump or arrival ends it. All seats release on a missing/dead mount or dead rider; dismount settles the body without accumulated fall damage. Joiner steed packs and villager quests remain unavailable.

**Mount hints on touch.** Both a local mount and a joined mount confirmed
by its host use `riding::mount_toast` with the rider's input layout. The
stick steers. On a horse, donkey or mule, Jump leaps and holding Sneak
dismounts. On a Nostrich, Sneak drifts at speed and dismounts below the
dismount speed. On a blimp, Jump rises when there is enough gas and Sneak
descends, then dismounts on the ground. Carts retain their separate Jump
gesture. See `touch_mount_hints_use_the_riders_controls_and_the_right_way_off`.

**Ride-along** — right-click a parked cart with an empty hand to mount. Camera follows
the cart for the real transit duration. Rider cannot act at distance while in transit.
Dismount on arrival or jump. `PlayerSlot.riding` is transient (not persisted).
Rail polish (2026-12-11): the aim ray meets only a track cell's thin floor slab, so Use with an
empty hand also takes a parked cart whose cell the body overlaps while looking down (about 30
degrees or more), or whose cell box the look meets within reach before the targeted block
(`cart::cart_to_use`); the same ride as the track-cell click. Two ECS-only marks (never saved or
sent) serve the Gate's arrival cart (Spec B §5.4): `cart::StopAt`, a one-shot brake that parks a
moving cart on one cell, and `cart::HoldsRider`, under which the cart's park does not end the ride
(the rider leaves with Jump; `riding::unmount` clears it). A cart's hop-off takes a Jump pressed
after sitting down (`RideState.jump_up`): a Jump still held from the last ride (the wire carries
held Jump) no longer ends the next ride on its first tick.

**Persistence** — `CartData` (cell / came\_from / progress / speed / facing / cargo)
survives save/load via `WorldSave.carts: Vec<SavedCart>` (trailing `#[serde(default)]`
field; old saves load with `carts == []`). Track blocks persist via normal chunk data.

**Multiplayer broadcast** — carts emit as `EntityKind::Cart` (= 26) via the entity diff
(`entity_broadcast` since v68: spawn when a joiner's interest takes it in, then changed-only updates). `PROTOCOL_VERSION` bumped to **45** for this addition.
Two-client visual rendering from the receive path = playtest boundary (same systemic
deferred gap as mob remote rendering).

**Transit robbery + hostile-act ledger (Phase 3, 2026-06-19)** — breaching a cart **in
transit** (`CartData.speed > 0`) is a robbery: the cart breaks open + spills its cargo
(the shipping breach mechanic) AND the act is recorded to the new **`World.hostile_acts`**
ledger (`hostile_acts::HostileActLedger`, `HostileActKind::CartRobbery`), persisted append-only
as `WorldSave.hostile_acts`. Breaking a **parked** cart at a depot stays the owner reclaiming
it — no record. The reputation hit + bounty fire + per-victim/perpetrator identity need the
multiplayer-identity work (Spec 1 Phase 4); the ledger is the audit substrate they'll read.

**Commercial freight — Bulk Vendor depot sale (Phase 2, 2026-06-19)** — a **Bulk** vendor sources
its wholesale stock from an adjacent **freight depot chest** (the cart's unload destination): on
open, `vendor::restock_bulk_from_depot` moves matching freight into the vendor's `stock`, then lots
sell through the existing `try_buy` → `escrow_sats` path — completing load→haul→unload→**pay**.
Single-item `Sell` vendors stay pocket-fed. Takings accrue to the vendor's in-world escrow score; real
cross-boundary Lightning settlement stays owner economics (untouched). **Still gated:** Phase 4
Aether security (info/flagging only) — gated on the Aether tier.

**Vendor stock accounting (2026-09-27 audit fix).** `stock` means different things per mode, so
it never crosses a mode boundary raw. **Bulk:** `slot` is a *template* the sale never consumes and
`stock` is the real unit count (deposits + depot freight); the template clears only when the last
unit sells (`vendor::apply_sale`), so freight stays sellable after the first lot. **Sell / Barter:**
`stock` equals `slot.count`. **Plan modes:** `stock` is a licence counter (or the `UNLIMITED_STOCK`
sentinel), never an item count. `vendor::change_mode` reconciles `stock` with the real slot items on
every mode switch (so the Unlimited sentinel can't leak into Sell, and Bulk freight carries into the
new slot; a switch is refused if the stock won't fit one slot). Breaking or withdrawing spills
`vendor::stocked_items` — the real stored count, never the sentinel — and whatever doesn't fit the
owner's inventory drops as item entities at the vendor. Nothing is deleted. A vendor saved in Bulk by
pre-fix code with a Plan template has its leftover licence count clamped to the Plan held on load
(`vendor::repair_legacy_bulk`). A **chance drop** (Satori, or any item crafted from it through the
recipe graph) can't be listed in any sats mode or bid on for sats — Barter only (Spec 06 §2.2c.1).

**Craftable carts + hull armour (2026-06-10)** — delivered as a same-day follow-up.
Carts are now craftable in three hull tiers and placed from an item: right-click a track
cell with a Cart item (`can_edit_world`, no cart present) to spawn a parked cart of that
tier. Hull tiers: **Wood Cart** (5 planks) → **Iron Cart** (8 iron + 1 Wood Cart) →
**Diamond Cart** (8 diamond + 1 Iron Cart). Track now has a survival recipe: 6 Iron Ingot
+ 1 Stick → 16 Track. Breaking a track cell with a cart present **breaches the cart**
instead of the rail — breach time by hull: Wood ≈ 20 ticks / Iron ≈ 60 / Diamond ≈ 120;
on break the cart item and cargo drop, the track stays. This realises the Phase 3 armour
concept early and fills the cart-pickup gap. `PROTOCOL_VERSION` bumped 45 → 46
(`CartData.hull` appended to save; wire unchanged). Full detail and confirmed
`MaterialId`s: `docs/foundations/2026-06-09-rail-freight-logistics.md`.

---

## 8. Game Modes

### 8.0 Implementation status (2026-06-09)

The four modes below are the **target**. What's wired in the engine today:

- **Code type:** `PlayMode` (`game/engine/src/play_mode.rs`) — Survival / Creative / Adventure / Spectator. Named `PlayMode`, **not** `GameMode` (which is the top-level UI state machine: Splash/Menu/Loading/Playing/Paused). `PlayMode` derives the predicates the engine branches on: `is_creative()`, `is_survival()`, `can_edit_world()` (Survival|Creative), `flies()` (Creative|Spectator), `noclip()` (Spectator), plus `as_meta_str()`/`from_meta_str()` for persistence (`WorldMeta.game_mode`, unknown→Survival).
- **Source of truth + cache:** `play_mode` is the single source of truth on `GameState` and `GameServer`. The legacy `is_creative: bool` survives as a **single-writer cached projection** of `play_mode == Creative`, written ONLY via `set_play_mode()` (so the ~130 read sites stay valid and can't drift). The `/gamemode` command and the join-protocol consumer set it through the same choke point.
- **Granularity — world-level (BRIDGE):** today one mode applies to the whole world/session (matching the flag it replaced). §8.4's **per-player** target (`PlayerSlot.play_mode` + `/gamemode <mode> [player]`) is the documented follow-up; trigger: 3-tier Spectator / tournament work, which needs one player spectating while others play.
- **Adventure (shipped, v1 = default-deny):** the world is read-only to the player — `can_edit_world()` gates the break-commit path, the generic place path, AND the item-use placement paths (papyrus reed, crop seeds, cyanotype print). The per-block `CanDestroy`/`CanPlaceOn` **allowlist** in the §8.1 row is the reserved target, **not yet built** (v1 denies all break/place). Other interactions (doors, containers, mobs, trade) remain ungated — Adventure players can still interact, just not edit blocks. **Airtightness follow-up:** block-*modifying* interactions that aren't placements — bonemeal growth, hoe-tilling — and blueprint/Drafting-Stamp paste are not yet mode-gated.
- **Spectator (shipped = local form):** noclip fly (`flies()` + `noclip()` skips collision) and no break/place. The full **3-tier networked spectator** (§8.3: entity-POV view, invisibility-to-others, teleport UI, and the cost-optimised "no simulation" path) is **Spec 04 / deferred** — it needs the per-player model and the networked spectator transport.
- **Switching (shipped):** `/gamemode survival|creative|adventure|spectator` (aliases `s|c|a|sp`, plus `0|1|2|3`). The `[player]` argument in §8.4 is **deferred** (modes are world-level today). Entering Creative trips the ledger (`ever_creative`, breaks `pure_survival`); Adventure and Spectator do **not** trip the ledger.
- **Persistence/protocol:** `WorldMeta.game_mode` is the JSON string (`survival`/`creative`/`adventure`/`spectator`); `JoinAcceptPacket`/`ServerAnnouncePacket` carry `play_mode` (with `is_creative` kept as the derived-on-wire projection). `PROTOCOL_VERSION` bumped on the wire-format change.

### 8.1 Mode Definitions

| Mode | Description | Inventory | Damage | Mob Interaction | Block Access |
|---|---|---|---|---|---|
| **Survival** | The core experience. Gather, craft, build, fight. | Normal (limited, must gather) | Takes and deals damage | Full (mobs hostile/passive) | Mine and place (costs durability, consumes items) |
| **Creative** | Unlimited building. All blocks available. Flight. | Creative inventory (all items, unlimited stacks) | Invulnerable | Can attack mobs, mobs do not target | Instant break, unlimited placement |
| **Spectator** | Observe the world without interacting. | None (no inventory access) | Invulnerable, invisible | Cannot interact, mobs ignore | Cannot break or place |
| **Adventure** | Explore without modifying. For custom maps. | Normal | Takes and deals damage | Full | Cannot break blocks (unless tool has `CanDestroy` tag). Cannot place blocks (unless block has `CanPlaceOn` tag). |

### 8.2 Creative Mode Details

- **Creative inventory**: A searchable panel containing every registered block and item, organised by category tabs (Building, Decoration, Redstone, Combat, Food, Tools, Misc).
- **Instant break**: All blocks break in one tick regardless of tool. No durability cost.
- **Unlimited placement**: Placing a block does not decrement the stack.
- **Flying**: Enabled by default (double-tap jump). See section 1.7.
- **No fall damage, no fire damage, no drowning**: The player takes no environmental damage.
- **Mob AI**: Hostile mobs do not target creative players. The player can still attack mobs.
- **Pick block (middle-click)** *(BUILT, all play modes; `pick_block.rs` + `pick_block_play.rs`)*: puts the targeted block's item in hand. See §8.2.1.
- **Reach**: 5.0 blocks, the same as survival (the code has one `REACH_DISTANCE`).

#### 8.2.1 Pick block (BUILT)

Middle mouse button, native and web; keyboard + mouse only (no gamepad or touch binding, and the binding is not rebindable because the game has no rebinding system; it is listed on the controls card, H help sheet and the player guide's controls page). The press is the edge flag `InputState::pick_block` -> `PlayerIntent::pick_block`, client-local and never on the wire (`from_input_packet` sets it false).

- **Target**: the block `PlayerSlot::target_block` holds, the same ray break and place use (`effective_reach`: `REACH_DISTANCE` 5.0 plus any Reach Claw bonus). Fluids are never a ray target.
- **Gating**: only with the cursor captured, so not while chat, the inventory or crafting screen, the Explorer, a container or any other panel is open (they free the cursor); not when dead; not during a Director shot, the scenario end card, a ghost (plan) preview or a frozen pack window.
- **Item** (`pick_block::pick_item_for(block) -> Option<Item>`): the block's item form, built from the engine's existing mappings and not a parallel table. A crop stage gives the item that sows it (`use_edits::sown_crop` inverted: wheat seeds, carrot, potato, corn/cotton/hemp/flower seeds; papyrus gives the reed); a mature wild flower gives the flower block; a sapling or economy block gives the material that places as it (`item::material_as_placeable_block` inverted); lit and animated variants give the idle block (campfire to unlit campfire, lit furnace/cable/lamp/steam generator, turning wheel/wind turbine, deepslate variants, tapped rubber log), matching the normalisations `BlockRegistry::mine_drop` already makes; ore, log, leaves and stone give the block itself (not the raw drop). Doors, beds and torches are one block id each (half or facing is placement metadata), so the block is the item.
- **Picks nothing** (`pick_block::PICKS_NOTHING`, each with its reason): air, water, lava, fire, campfire smoke, the brigand hideout banner, the transient piston head, latent and cyanotype prints (they place from a per-instance Plan), and the worldgen-only crops that have no planting item (sugar beet, beetroot and pumpkin stems). A table test pins both directions over every registered block.
- **Survival and Adventure**: only if the item is already carried (an item that places as the same block counts, so a legacy green log answers for an oak log; a birch log answers for a birch log). In the hotbar: select that slot (the selected slot first, then the lowest). In the bag: swap it with the selected hotbar slot, the old hotbar item going where the picked one came from. Not carried: nothing happens.
- **Creative**: item already in the hotbar: select it. Otherwise a full stack goes into the selected slot if it is empty; else the selection moves to the first empty hotbar slot and the stack goes there; with a full hotbar the stack replaces the selected slot's item.
- **Spectator**: nothing.
- **Multiplayer**: no protocol change. The survival swap is three left clicks on the inventory window (bag slot, selected hotbar slot, bag slot) through `GameState::apply_window_click`, the entry point the inventory screen's slot clicks use, so in Strict they are three reserved window actions and in Mirror three logged window ops. The creative take is the Inventory Explorer's give: a joiner sends `ItemAction::CreativeGive` (`request_creative_give`) and the server's `InventoryGrant` lands the stack in the lowest empty slot; single-player and a host write the slot directly. Consequence for a joiner in Creative: the selection moves to the lowest empty hotbar slot where the grant will land; with a full hotbar the grant goes to the bag instead of replacing the selected slot (that replace needs a new wire operation), and an item already partly in the bag stacks there.

### 8.3 Spectator Mode Details

- **No-clip movement**: Spectators pass through all blocks. Movement speed matches creative flight.
- **Entity view**: Spectators can left-click an entity to view the world from its perspective.
- **Invisibility**: Spectators are invisible to all non-spectator players and all mobs.
- **No interaction**: Cannot open containers, use items, or trigger pressure plates.
- **Teleportation**: Can teleport to any player via a UI menu.
- **Cost optimisation**: Spectators generate minimal server load (see Platform Overview, section 5.3). They receive chunk data but do not trigger mob spawning, physics updates, or block tick events. This is critical for event scaling — thousands of spectators should not proportionally increase simulation cost.

### 8.4 Mode Switching

- **Permissions**: Mode switching requires the `gamemode` permission (default: operators only).
- **Command**: `/gamemode survival|creative|spectator|adventure [player]`.
- **Per-player**: Each player has an independent game mode. A survival player and a creative player can coexist in the same world.
- **Not while dead** (as built): a mode switch waits for Respawn, by `/gamemode` or the pause menu (§6.7).
- **Switching effects**:
  - Survival -> Creative: Inventory is preserved. Flight is enabled.
  - Creative -> Survival: Inventory is preserved (creative items remain but no longer replenish). Flight is disabled (potential fall damage).
  - Any -> Spectator: Inventory is hidden (not deleted). Player becomes invisible and no-clip.
  - Spectator -> Any: Inventory is restored. Player is placed at current position (or the nearest safe block if inside a wall).

### 8.5 World Integrity Ledger

Every world carries an append-only integrity record in `world_meta.json`. These fields are **one-way doors** — once set, they never revert. The ledger exists to make a world's history transparent without restricting gameplay.

| Field | Type | Default | Behaviour |
|---|---|---|---|
| `pure_survival` | `bool` | `true` | Flips to `false` permanently if creative mode or cheats are ever used |
| `ever_creative` | `bool` | `false` | Flips to `true` permanently if creative mode is ever activated |
| `cheats_used` | `bool` | `false` | Flips to `true` permanently if any command is ever used |
| `difficulty` | `String` | `"normal"` | Current difficulty: `peaceful`, `easy`, `normal`, `hard` |
| `difficulty_history` | `Vec<{level, timestamp}>` | `[]` | Append-only log of every difficulty change |
| `forked_from` | `Option<String>` | `None` | Parent world folder name (set when world is forked) |

**Fork inheritance**: When a world is forked, ALL integrity fields are copied from the parent. The fork's `forked_from` field points to the parent. A fork of a creative-touched world is also creative-touched — there is no clean-slate workaround.

**Difficulty table** (built 2026-10-05, W2) — one data table, `survival::DIFFICULTY_TABLE`; nothing else branches on the difficulty string:

| Difficulty | Hostiles attack? | Mob → player damage `d` (before armour) | Starvation floor |
|---|---|---|---|
| Peaceful | No | ×1 (neutral bites — bee, goat, shark — unchanged) | 0.5 HP (unchanged) |
| Easy | Yes | `min(d / 2 + 1, d)` | 10 HP |
| Normal (default) | Yes | ×1 | 1 HP |
| Hard | Yes | ×1.5 | none — starvation kills |

Applied to hostile melee (`combat::tick_mob_attacks`) and the neutral bee sting / goat charge / shark bite. Not applied to fall damage, drowning, lava, fire or explosions. A joined client adopts the host's difficulty from `JoinAccept.difficulty` (the field was always on the wire — no protocol change). Server-side, `GameServer.difficulty` (from `WorldMeta` on `initial_load`) scales the hostile melee it lands on joiners (§6.4.1) and turns it off on Peaceful. It runs no hunger or starvation for any player's copy since MP-D2a — a joiner's metabolism is its client's, applying the floor from the joined world's difficulty, and arrives as `InputPacket.health_delta`; a host's local slot is health-trusted (its client writes the health) — which retired the old non-lethal starvation-floor BRIDGE.

**Bitcoin integration** (Phase 5, design only): The integrity ledger provides the data layer for any operator policy that depends on how a world was played (for example, a creative world switching the Bitcoin layer off). The engine records facts; the server applies rules. (RETIRED 2026-11-08 (owner): the work-meter is not built and will not be; proof-of-play effort is not turned into sats, so there is no effort-based multiplier to configure.)

### 8.6 Modifiers (orthogonal to mode)

These compose **with** a `PlayMode` rather than being modes themselves. Keeping them as axes (not a combinatorial explosion of modes) is deliberate.

- **Difficulty** (`peaceful`→`hard`) — a `WorldMeta.difficulty` field, independent of mode. See §8.5.
- **Hardcore / permadeath** — a *survival modifier* (a `permadeath` flag), **not** a 5th mode. **Not yet built** — it needs a player death/respawn system to key on. When built, it rides on `PlayMode::Survival`, not a parallel mode.
- **Bitcoin-enabled** — a *server policy*, not a player mode. See §8.5 / Spec 06.
- **Scenario overlay** (e.g. Hash Dash, Satori Rush) — runs **on top of** Adventure or Survival via the Scenario runner; it is not a `PlayMode`. A scenario may pin the mode (e.g. lock to Creative is already gated by `lock_creative`), but the scenario itself is the overlay, the `PlayMode` is the substrate.

---

## 8b. Trials — act one (Trials in Two Acts, Part A; built 2026-11-07)

Trials are bundled `ScenarioDef` challenges run on the Scenario overlay (§8.6).
Design: `docs/vision/trials-two-acts.md` Part A (internal repo). Authoring
recipe and lint: `docs/authoring/trials.md`. Code: `scenario.rs` (defs, events,
tables), `objective_progress.rs` (pure progress rules), `item_kind.rs` (the
craft filter), `trials_unlock.rs` (unlock by doing), `trials.rs` (`TRIAL_ORDER`,
`TrialBests`).

### 8b.0 Seeing and replaying trials (2026-12-18)

- **Show every trial** (`trials_gallery::build_rows_with`): a quiet per-device switch under the
  gallery title, saved in `settings.json` / `axenstax_gfx` as `show_every_trial` (default off; an old
  file loads it off; read anywhere with `graphics_settings::show_every_trial()`). On, every trial in
  `TRIAL_ORDER` has a card and no hint card is frosted. It reads `TrialBests` and writes nothing to it,
  so turning it off gives the child's view back exactly.
- **The J board** is titled "Trials", grouped by shelf with short titles, and lists exactly the
  challenge trials the gallery lists (`challenge_board_ui::board_rows`), the switch included.
  It is a centred panel (at most 520 points wide, the screen less 32 points tall) over a dimmed
  game: each shelf heading carries its emblem in the shelf colour, each 48-point row a 48 x 32
  picture of the card and a green Start of at least 76 x 40 (44 high on touch); the running trial's
  row is Forest green and says "Playing".
- **Shelf emblems** (`trials_gallery_ui/emblem.rs`): six hand-drawn 16 x 16 pixel pictures (a
  copper hammer, two mint leaves in soil, a gold bolt, crossed silver blades, a pink five-petal
  flower, a chequered flag) replace the emoji on the shelf headings, the card and step marks, the
  J board and the home tile. Drawn as untextured squares on the screen's pixel grid: no texture
  layer and no bundle bytes. `TrialType::icon` (the emoji) remains for text-only places.
- **Narrow shelves**: below 420 usable points two whole cards fill a shelf (12-point gap, the
  picture 0.545 of the card's width) and round chevrons (44 points) beside a heading page along a
  shelf that holds more; a page lands on a card's edge and focuses the first card in view.
- **A finished card keeps its cover art**: its newest postcard is a small 54 x 32 inset (in
  proportion on the hero picture) in the picture's bottom-left corner, on a cream paper edge,
  instead of replacing the picture (`trials_gallery_ui::paint_art`). The album shows postcards whole.
- **The home tile** shows all six emblems, the clock's flag included, in equal bands (a phone tile
  is 180 points tall, so its strip is 60); "Play again" is a 44-point row with a replay arrow.
  "Challenge" is not player-facing text there (the key's name in Controls is still "Challenges").
  A trial picked there or with `/scenario` starts in place only when it needs nothing of its own
  (`world_exit::needs_fresh_world`: no `arena`, no kit, no cleared bag); every bundled trial needs
  one, so it leaves (saving) for its fresh arena. In a networked session (hosting for others, or
  joined) such a trial is refused with `ARENA_ONLINE_REFUSAL`, before any hop. **Fix (review
  2026-12-19, #1):** the old rule asked only whether the kit touched the bag, so Saddle Up, Up and
  Away and Craft started in place with no horse, blimp or table, and on a joined client.
- **One press to play.** A second click within 0.6 s of opening a card plays it (hero skipped). The
  device remembers the last trial started (`last_trial` in the same settings; `graphics_settings::last_trial()`),
  and the home Trials tile shows "Play again: <title>" for it. It is written once, when a launched
  trial is installed on its world's first play tick (`GameState::note_trial_started`, token from
  `trials_loop::play_again_token`), so every path counts (gallery, island, J board, Next, Try again,
  Home) and a refused or failed launch writes nothing; an in-place overlay is never remembered.
- **The Grey Quarry** arena has five villagers on the first terrace, so a lone player can hold a
  Feast (`feast::gather` needs five guests to carry the trial by people alone). The end-card flower
  draws only the life and people petals; the shelf keeps the name "Bloom".

### 8b.1 The list

48 challenges (onboarding + 47 `explorer-*.json`), plus the three ghost Races.
`TRIAL_ORDER` is the single order:

1. **Front shelf** — the first `FRONT_SHELF_LEN` (10) entries, visible from the
   start, one per core verb: onboarding (First Light), mine, craft, build,
   smelt, harvest, cook-three, tame-wolf, ride, kill.
2. **Unlocked by doing** (33), grouped Make → Tend → Tech → Brave → Bloom; within a
   shelf a trial comes after the ones that unlock it. Each has an `unlock`:

   | Token | Appears when |
   |---|---|
   | dye | after craft |
   | bucket | on `UseBucket` |
   | obsidian | after bucket |
   | follow-the-plan, bouncer, lava-floor, claim-plot | after build |
   | fresh-coat | after onboarding |
   | fish | on `CatchFish` |
   | farmhand | on `ShearOrMilk` |
   | rancher | on `BreedAnimals { offspring: None }` (any breeding), or after tame-wolf |
   | funny-farm | after rancher |
   | vendor-sale | after claim-plot |
   | power | after smelt |
   | logic-gate, piston, generator | after power |
   | copper-rush | on `BreakBlock` of copper ore |
   | rail-rider | after ride |
   | breach-and-clear | after kill |
   | armour-up | after smelt AND kill |
   | champion | after armour-up |
   | bookbinder | after craft |
   | long-table (Tend shelf) | on `HoldFeast`, or after cook-three |
   | common-ground (Tend shelf) | on `ClaimCommons`, or after claim-plot |
   | grey-quarry (Bloom shelf) | on `PlaceWentGrey`, or after generator |
   | stand-back (Make shelf) | after follow-the-plan |
   | wind-turbine (Tech shelf, after generator) | on `SourceTurned { kind: Windmill }`, or after generator |
   | mill-yard (Tech shelf) | on `WorksOutput { kind: Sawmill }`, or after power |
   | stone-mill (Tech shelf) | on `WorksOutput { kind: StoneMill }`, or after mill-yard |
   | bloomery (Tech shelf) | on `WorksOutput { kind: Bloomery }`, or after stone-mill |
   | hook-and-swing (Brave shelf) | after lava-floor |
   | up-and-away (Brave shelf) | after ride |
3. **Clock corner** — Scavenger (typed Make; the gallery files it with the
   races), sprint, cross-country, marathon. Always visible, never unlocked.

**No total is ever shown** (no "12 of 35", no percentage).

**Merged away (2026-11-07)** — removed from JSON, `EXPLORER_CHALLENGES`,
`TRIAL_ORDER` and every table: eat, fish-feast → Camp Cook; friend-in-need →
Best Friend; roadrunner → Saddle Up; monster-mash → Raiders at the Gate;
splash-zone → The Plumber; mule-maker → Two of Every Kind; mill-race,
catch-the-wind → Power Plant; kaboomtown, booby-trap → Bring the Wall Down.
Completion is stored by display name, so a merged-away trial's tick, and the
tick of a survivor whose premise text changed, is lost by decision (no alias
table).

#### Opening a Trial

Selecting a picture opens its briefing. A separate Play press launches that
card's scenario. The gallery gives Play keyboard focus on opening. Enter
opens a selected card and a second press plays it. Back returns to the
shelves. Frosted hints carry no launch action and rows containing only
hints are skipped by keyboard navigation.

On touch and in short or narrow panels the picture shares the top row with
the title. The premise, steps or alternative routes, race details and
Satoshi's advice scroll above a fixed action row. Wide panels put the first
steps beside the picture. Narrow panels give them the full width below it.
The available area excludes platform insets, the lobby margins and the
header. A larger desktop panel (art pass, 2026-12-19) keeps Play in a fixed
76-point footer: Play (220 x 52) and How it works side by side, the ghost
links after them, with only the reading area above scrolling. Its content
is at most 920 points wide, centred; above 900 points the picture takes a
420-point column and the words (title, shelf, premise, race details,
Satoshi, then the steps or ways) a 420 to 460-point column beside it, so
picture, title, premise and Play show without scrolling at 1280 x 800. A
trial with several ways lists them under "Ways to finish": a small forked
path marks a way not yet done and a green tick one done; nothing there is
a button. The island
doorway reuses the briefing with Play alone and leaves keyboard focus free
for movement (§8b.5).

In the lobby, **How it works** opens the task groups and any recipe hints
in a separate scrolling panel. Cancel and Play remain visible. Escape or a
tap on the backdrop dismisses this panel without activating the card behind
it. Race ghost actions stay with the race details. Headless tests in
`trials_gallery_ui/layout_tests.rs` exercise touch, keyboard, safe areas,
locked hints and the island doorway using disposable progress.

#### Card pictures

Every card's picture is a small scene drawn from the world's own tiles: the
same Cider Hill textures the player sees outside. The scene for each trial
(the 48 challenges and the three races) lives in
`assets/trials/card_scenes.json`, keyed by token: up to eight blocks, each
with an optional facing (`"south"`) and `"open"` state, and up to ten
extras (`trials_diorama::scenes`). An extra is an animal or person drawn
from its own model (`"mob"`, or `"mannequin"` for the painted-skin figure),
an item's inventory picture (`"item"`, turned, mirrored and given a small
shadow as asked) or a drawn mark (`glow`, `sparks`, `line`, `bobber`,
`flag`, `speed`, `motion`, `ripple`, `fall`, `eyes`, `book`, `awning`,
`stripe`). Shaped blocks (fences, doors, slabs, levers, gates) draw their
real boxes, fences join their neighbours and a door stands two high. The
scene names its subject, and tests hold that every subject is drawn and
large enough to read on a 200 x 104 card, that the picture keeps a six-pixel
margin and that every animal or tool trial shows its animal or tool. A
trial with no scene falls back to its scenario's `card_art`; the island's
doorway dioramas still build from `card_art`.

A card never draws grey boxes: until the block pictures are uploaded
`trials_diorama_ui::paint_diorama` draws nothing and returns false.

### 8b.2 Objectives

`Action { event, count }`, `Sequence { steps }` (ordered), `Checklist { items }`
(unordered; an event fills the FIRST unfinished matching item, so list filtered
items before an unfiltered one, as Skybox Studio does: door, window, then 30
blocks), and **`AnyOf { routes: [{ name, objective }] }`**:

- Every route keeps its own progress (counters are flat, one per leaf, routes
  laid end to end) and sees every event; the first route to finish completes
  the trial.
- Top level only. A route is an `Action`, or a `Sequence`/`Checklist` of
  `Action`s (`trials_lint` rejects anything else, including a nested `AnyOf`).
- When one event finishes several routes, all are "done" for the ways memory
  and the first listed is named on the end card — so routes are listed
  most-specific first (Camp Cook: catch-cook-eat, cook-and-eat, roast three;
  Two of Every Kind: mule, any pair; The Plumber: water park, carry the pond).
- Task list: "Pick a way:" then each route by name with its own steps; the HUD
  progress and the current-step arrow follow the leading route (most finished
  leaves, then most counted events, then listed order).
- End card: "You did it by: <route>".

Survivors with routes: Camp Cook, The Plumber, Two of Every Kind, Power Plant,
Bring the Wall Down. Best Friend (wolf/cat/parrot/fox) and Saddle Up
(horse/Nostrich) need no routes: one unfiltered event, and the arena offers
every animal.

**`StandOn { block }` (Trials events wave, 2026-12-19)** — "get to the marked
spot". A local seat is *over* a block when the block is in its feet cell or one
or two cells below; a seated seat is judged at its mount's position, so a rider
on a horse, a blimp resting on a pad and a cart on the rail above the marker all
count. It fires once on arrival (the seat was not over it at the last look),
never every tick while it stays; leaving and coming back is a second arrival. A
leaf that opens while a seat is already over its block counts it as arriving.
It is looked for once a tick (`GameState::observe_stand_on`, after carts move
and before a parked cart lets its rider off) and only while the running trial
has an open `StandOn` leaf (the current `Sequence` step, an unfinished
`Checklist` item, any `AnyOf` route), so normal play never reads the world for
it. A joined client never looks (its body is a prediction of the server's), and
nor does it fire `GrappleHook`, `FoundPlace`, `PlaceCamp` or `SpawnRig` from its
own state (review 2026-12-19, #6). `trials_lint` requires a named block that the arena lays (blocks or fills)
and refuses it as an unlock `on` event. Every bundled marker is amethyst (73),
"the purple block". The Floor Is Lava is `Sequence [PlaceBlock any x10, StandOn
amethyst]` (the amethyst stands on a stone island in a 15 x 13 lava sea); Saddle
Up is `Sequence [RideEntity, StandOn]` to a purple patch by a lantern post 24
blocks out; Rail Rider is `Sequence [PlaceBlock rail x3, RideEntity, StandOn]`
with the marker under the last rail of a cobblestone path.
A leaf may add `"mounted": "Steed" | "Cart" | "Blimp"` (review fix,
2026-12-19): the fired event carries the arriving seat's own mount
(`scenario::Mount::of`, a rideable animal, a cart or a blimp, or none on foot),
and such a leaf counts only a seat that arrives riding that kind. Mounting then
getting off and walking does not finish it, nor does a second split-screen seat
on foot. Saddle Up's leaf is `Steed`, Rail Rider's `Cart`, Up and Away's
`Blimp`; `trials_lint` checks the trial gives that mount (the mob in the arena,
a cart in the kit).

One power batch can turn a turbine and light the lamp it is wired to together.
The batch's trial events go out sources first (`SourceTurned`, then
`PowerDevice`; `scenario::power_challenge_events`), so a `Sequence
[SourceTurned, PowerDevice]` (Catch the Wind, Power Plant's wheel and turbine
ways) never drops its lamp.

`PlanBuilt` and `WorksOutput` are committed outcomes: the machine phase counts
them (`sim_machines::TrialOutcomes`, saturating per kind) apart from its 128
bounded facts, and the local drain fires each count, so a full fact batch never
loses a finished Plan. A batch that does not deliver locally (dedicated, joined)
counts nothing and `places::mill::tick_reporting` collects nothing.

**`GrappleHook`** — a local seat's rope goes from none to some on a fire (a
fire while roped drops the rope and hooks anew, which also counts). A missed
shot leaves no rope and fires nothing. Read at the per-seat physics step
(`scenario::stand_on::hook_took`). A kit's grappling hook is provisioned into
the off-hand when it is free, so G works at once. Hook and Swing is `Sequence
[GrappleHook, StandOn amethyst]`: a stone tower with an amethyst cap under an
oak beam on a log post; hook the beam, reel up, let go over the cap.

**Arena blimps with gas.** An `arena.mobs` row may carry `"gas": "full"`; a
blimp spawned from it starts with `blimp::GAS_FULL` (a new blimp has none and
cannot climb). `trials_lint` allows it only on a blimp and only that value. Up
and Away is `Sequence [RideEntity, StandOn amethyst]`: a full blimp beside the
spawn and a 5 x 5 stone tower 22 blocks out with a 3 x 3 amethyst pad on top
(about 10 seconds of flight at the blimp's 2 b/s, climb 1 b/s).

**`CraftItem { item: Option<ItemKind> }`** — `None` = any craft. The filter is
authored as a `/give` name (`"iron_pickaxe"`, `"orange_dye"`,
`"crafting_table"`) or an armour name (`"iron_helmet"`); it serialises as the
typed `ItemKind`, and a bare `"CraftItem"` (every older def) still parses as
`CraftItem { item: None }`. An unknown name is a parse error, never a silent
"any". The craft fire site passes the crafted item's kind.

**Touch guidance (0.5.5).** The gallery, opening speech and Steps use the
touch introduction and tip from `scenario/touch.rs` for a bundled Trial on
touch. First Light previously repeated desktop shortcuts in Steps. Its touch
tip now describes Break, Inventory, Place and collecting the cooked meal
with an empty hand. Races use the stick and look drag. The objective list,
routes, scoring and desktop lines stay the same.

**Touch editors in Steps.** During a live Bouncer Trial, Steps offers
**Rig Studio**. Fresh Coat offers **Paint** once the existing Workshop
checks allow painting, with the avatar locked and the Bellows put down.
The shortcut stays outside the scrolling instructions. A tap activates it
on release and hides Steps. A drag across it does nothing. Closing the
editor lets the player return to Steps and open it again.

The shortcut requires the matching bundled definition in a fresh local
Trial arena, including a retry there. A matching title alone, an in-world
overlay, a race, an externally hosted or joined session, a paused or
completed run and any open modal do not qualify. The game checks again
before opening the editor. Bouncer uses the ordinary held-block and
**Spawn** actions in Rig Studio (spec 03). The task asks for **Bounce**.
Completion still listens for one successful `SpawnRig` event, with the
same rules for every input method.

**Machine events (Trials audit P1-8, 2026-12-19).** `PlanBuilt` (a Plan's auto-build
finished; a Great Work's stage is not one) and `WorksOutput { kind }` (a Sawmill, Stone Mill or
Bloomery committed a beat's item; `kind` is the required `WorksMachine` filter, and a Gas Works's
charge is not one) are recorded as `MachineFact`s in the shared machine phase (`sim_machines`:
`tick_construction` and `places::mill::tick`, which returns the kinds that committed) and fired by
`GameState::apply_machine_batch`, the drain a standalone game and a lending host both reach. A
dedicated server's batch delivers nothing locally and a joined seat runs no machine phase, so
neither fires anything. The facts are noted only when the batch has room; a full batch (128 facts
in one four-tick phase) drops them and never defers the machine. Trials: **Stand Back**
(`stand-back`, auto-build the hut Plan; Follow the Plan stays the build-along trial), **The Mill
Yard**, **The Stone Mill** and **The Bloomery** (the Sawmill and the Bloomery stand on an arena
hopper over a sunk chest, because a right-click on a chest opens it), and **Catch the Wind**
(`wind-turbine`: a clear day, leaves at feet + 6 and + 7, so no turbine under them
turns; one set on them stands at y 88, 26 above sea level, with 0.26 of height, and always starts from the 0.10 minimum
breeze; out in the open at ground level it turns most of the time but can stop in a lull, which
the help says). An arena lays a power block with its device and a Works block with its record
(`arena_build::put_cell`, as a `/we` write does), so an arena's lamp lights.

Challenge display names resolve by exact match through a shared index. It
caches text and task lists only. Progress still comes from the current run.
Races use their own ids. An unknown scenario keeps its own derived steps
without a bundled tip.

### 8b.3 Unlock by doing

- `ScenarioDef.unlock: Option<TrialUnlock { on, after, hint }>`; `None` =
  always visible. A trial appears when ANY `on` event has happened anywhere
  (own world or any arena, a trial running or not) OR ALL `after` tokens are
  completed. A completed trial is always visible.
- `GameState::fire_challenge` is the one seam every gameplay event goes
  through (the craft, place, break, harvest, cook, claim, trade and
  material sites call it; none calls `ScenarioState::on_event` directly). It
  records the event first: a scan of the few `on` patterns (no allocation when
  nothing listens), an insert into `TrialBests.events_seen`, and a save only
  when the store changed.
- `TrialBests` gained four append-only, `#[serde(default)]` fields, all sets
  that only grow: `unlocked` (tokens), `events_seen` (event JSON keys),
  `ways_done` (display name → route names) and `cards_opened` (tokens whose
  card was opened, which clears the "new" mark). An older `trials.json` /
  localStorage store loads unchanged. `merge` unions them. `load` seeds
  `unlocked` from existing completions, so nobody loses a visible trial.
- **Persistence rule:** `TrialBests::save` merges with the copy on disk before
  writing (sets union, a race keeps the faster best, rival ghosts stay as in
  memory). The game holds a copy loaded at start-up while the lobby gallery and
  a profile import load and save their own; a plain overwrite would drop what
  they wrote.
- Quiet: an unlock shows only as a "new" mark (`trials_unlock::is_new`) until
  the card is opened or the trial done. `next_hints` lists hidden trials worth a
  nudge: one with at least one `after` prerequisite done, or an `on`-only trial
  whose shelf already has a completion.
- `trials_lint`: every `after` token exists, every unlock has a clause and a
  hint, every `on` event is fired in gameplay, and a fixpoint from the front
  shelf reaches every trial (no cycles, no orphans).

### 8b.3a Act two: place trials (living world S4, 2026-11-08)

The act-two rules this trial reads (bloom, the Feast, Commons) are collected in §16.

The first act-two trial is **The Grey Quarry** (`explorer-grey-quarry.json`,
token `grey-quarry`), on a sixth shelf, `TrialType::Bloom` (🌸 U+1F338,
"Bloom", soft pink, last in the gallery's shelf order). Design:
`docs/superpowers/specs/2026-11-08-living-world-tier1.md` §6. Code:
`place_trial.rs` (rules and glue), `place_trial_ui.rs` (the end card's flower),
`arena_build.rs` (the renderer-free arena builder), `objective_progress.rs`
(`Place` as a leaf), `test_integration/grey_quarry.rs` (the scripted
restoration).

- **`Objective::Place { area, measure: "Bloom", at_least, hold_seconds }`**
  (`Objective` is no longer `Eq`: it carries an `f32`). A leaf of `Sequence`,
  `Checklist` or an `AnyOf` route, or the whole objective. The running scenario
  puts a bloom probe over the area at `start_scenario` and removes it when the
  run ends; the leaf completes when the probe reads "Alive". Task lines carry
  the stage words, never a number.
- **`ScenarioTuning.bloom_time_scale`** (default 1.0) reaches the bloom field
  only while the scenario runs in a fresh arena world (`GameState::
  scenario_fresh_arena`, set by the launch, cleared by `start_scenario` and by
  any world change). The `/scenario` overlay never changes the tempo of a
  player's own world.
- **`ArenaSetup.fills`** (box fills) and **`ArenaSetup.drained`** (grey starts,
  fresh-world launch only). One re-mesh per touched chunk, not per cell.
- **`ArenaSetup.touch_focus`** is an optional spawn-relative cell in the
  scenario JSON. At a fresh touch launch, face the centre of this cell once
  after installing the arena. The offset must appear in `blocks`, stay within
  32 blocks of spawn on every axis and give a horizontal direction. Ignore
  other targets. Missing values keep the original camera. First Light aims
  at the grass and Quarry Run at the stone. Natural terrain may still stand
  between the player and the block. No terrain is cleared for the view.
- **Unlock** `{ on: [PlaceWentGrey], after: ["generator"] }`: `on` and `after`
  were already either-or (`trials_unlock::rule_met` is `after || on`), so no
  any-of form was needed. A pin test records it.
- **End card**: a flower of the two working petals (life and people, drawn as notched
  petals on a curved stem with two leaves, each labelled under it; ideas and
  time are not built and not drawn, Trials session decision D3) sized by each
  term's share of the recovery (a Shapley split of the rise in target, so the
  shares add to one), one sentence ("mostly
  through life" / "mostly through people together" / "through life and people
  together" when the two shares are within 25 points), and Satoshi's end line.
  `TrialBests::ways_done` records "life" and/or "people". The gallery card
  lists the ways done after one completion.
- **Satoshi, the gardener** (D17): `satoshi::gardener_line` gives his dialogue
  one ambient line when the player stands in a grey (level under 0.25) or a
  blooming (over 0.8) place.
- Lint: `Place` is an allowed leaf; a bundled `Place` trial needs an arena whose
  `drained` row covers its area below `at_least`; fills and drained rows are
  checked for names, size and range (each with a "bites" test).
- Not built: before/after pictures on the end card (D15: `world_picture.rs`
  cannot render from a fixed camera without a window and a GPU), and a fifth
  Trials-island wedge (a Bloom trial stands in the Tend wedge).

#### 8b.3b The rest of the Bloom shelf (Trials audit P2-3, P2-4; 2026-12-19)

Four more Bloom trials, each built on the Grey Quarry's machinery (arena, grey
start, tempo, the two-petal flower). Every one names `"grey-quarry"` in its
`unlock.after`, so none appears before the Quarry is done unless "Show every
trial" is on. The Quarry is the gate of its shelf: `trials_unlock::next_hints_in`
nudges a locked trial with an `on` clause from the start when every other trial
on its shelf needs it done (`needs`, through `after` chains); it was the "only
trial on its shelf" rule. Scripted plays: `test_integration/place_trials.rs`;
through the real game: `test_game_harness/tests/place_trials.rs`.

- **First Hearth** (`first-hearth`, Tier 3): `Sequence [CraftItem hearth,
  FoundPlace, PlaceCamp]` on a flat Sprint world. `ScenarioTuning.world_pace`
  (`place_trial::turn::TrialPace`) is written into the fresh arena's meta by the
  launch's named path `place_trial::turn::set_trial_world_pace` (listed in
  `pace_lint::ALLOWED`; still no command writes a pace, and a Creative trial
  gets 0). `ScenarioTuning.place_steps` (default 1, at most 20) runs the Places
  step that many times on each Places tick in a fresh arena only
  (`effective_place_steps`; the standalone path's loop in `game_loop.rs`;
  `--solo-hosted`'s lent step does not read it). First Hearth uses 12: three
  kinds of penned animal (+3 Food), a kitchen (+2) and a Feast (+2) make a Camp
  about a minute after they are in place. `ChallengeEvent::FoundPlace` is fired
  by the local placement arm after `places_edit::apply`, only for
  `Placement::Found` that now stands (`place_trial::turn::founded`); a restore,
  a village's hearth and a joiner's Hearth fire nothing. `ChallengeEvent::
  PlaceCamp` is fired once per run (`PlaceTrack::camp_told`) on the first Places
  tick a standing Place here is Camp or above. Copy keeps the hard lines: the
  turn is the place's, no number or rank, never "safe".
- **After the Raid** (`after-the-raid`, after the Quarry and Raiders at the
  Gate): a grey village of trampled earth, ash gravel, broken cobblestone
  houses, a well and five villagers. `Place` over 24 x 24 at 0.55, tempo 12.
  Replanting carries it through life; a Feast with the five villagers carries
  it through people.
- **The Blight** (`the-blight`): a 20 x 20 field of wheat on tilled soil with a
  water row (380 crops, a monoculture in every chunk alignment).
  `ScenarioTuning.blight` lets blight run in this fresh arena only
  (`GameState::trial_lets_blight_run`, read where `machine_client` writes
  `World::trial_running`). `Sequence [Place farm 0.55, HarvestCrop]`. Left
  alone the field blights and never comes alive; mixed rows, hedges and trees
  bring it through.
- **Seed the Island** (`seed-the-island`): a sand island with a soil heart in a
  water moat, a plank bridge to a shore with sheep, chickens and rabbits.
  `Place` over the island at 0.55. Lots of one crop falls short; many kinds
  bring it to life. (The vision's timed `PlaceVariety` score is not built: no
  number on a Bloom card.)
- **Not built**, each needing a system rather than a trial: **The Pond**
  (a pond fish stock that NPC fishers draw down, a `PondStock` measure and
  Site Board rules that change the fishers' take: none of it exists); **The
  Abundance Trap** (villager wants that shift with supply; vendor prices are
  set by their owner). **The Feast** and **Commons Claim** as Place trials are
  skipped: The Long Table and Common Ground already cover the act, the Grey
  Quarry and After the Raid already finish through a Feast, and Commons Claim's
  "more than one builder" needs a second player.

### 8b.4 Arena and label rules learned in the reshape

- A label must describe what the objective checks. Filtered `PlaceBlock`
  steps name the block (furnace, cable, lever, motion sensor, sticky piston,
  rail, door, glass, pressure plate, water wheel, wind turbine, hand crank).
- First Workbench is a Checklist, not a Sequence: an ordered "pickaxe then
  sword" would strand a player who made the sword first (the three arena logs
  give just enough planks for one of each).
- Green Thumb's arena holds no ready wheat: the crops are grown from the kit's
  seeds.
- Power Plant pins `weather_lock: "storm"` and holds all three set-ups (the
  spring pillar, the hilltop platform, the lamp wall). Its third route is the
  hand crank alone: the steam generator needs fuel and is not part of it.
- The Plumber's water park route is "8 glass, then 2 bucket uses"; the kit
  holds only an empty bucket, so it finishes together with (and is named over)
  the carry route when the pool is built first.

### 8b.4a Ground and scenery (Trials P2-1 and P2-6, 2026-12-19)

- **Every arena names its ground** (lint `every_arena_trial_names_its_ground`). Indoor-style
  trials (the lab, power, piston, mill and turbine trials, Creative builds) stay on
  `"world_type": "flat"`. Outdoor trials stand in real scenery: a pinned `arena_seed` on the
  current generator plus an `arena.pad`, with every arena cell on the pad.
- **The pad** (`ArenaSetup::pad`, laid by `arena_build::pad` before fills, blocks and mobs):
  floor at the cell under the spawn's feet; each footprint column gets the floor block, its gap
  below filled down to solid ground (at most 24), and open air above for `clear` cells (and
  higher where the ground stood higher, so nothing hangs over it). A ring `blend` cells wide is
  graded 1:1 to the land round it; a ring column with water on top is left as a shore. Tufts
  and flowers stay where the ground was already level, except where a mob stands or the arena
  rewrote the cell under them with anything but grass (no tuft through a pond, a tilled row or
  a stone floor). Every arena write is relit (`lighting::relight_stamped`), flat or padded, so a
  lantern in a flat night lab glows. Caps: 4,096 columns, clear 2..48, blend 0..12.
- **The start view** (`ArenaSetup::look`): every seat faces that offset on the fresh launch;
  on touch an authored `touch_focus` still wins. A race faces down its course, towards the
  finish. Every bundled arena has a `look` aimed at its first activity, flat trials included
  (art pass M1, 2026-12-19); `every_trial_opens_facing_its_arena` checks that at least half the
  arena's blocks and creatures are in the opening view, that nothing the arena laid stands in
  the player's face along the look, and that a night-locked trial's lanterns are in view.
- **Opening pose.** Each arena creature is turned to face the spawn when it is laid; a
  non-hostile one holds that pose for `arena_build::OPENING_POSE_TICKS` (6 s) before its usual
  idle and wander, a hostile one keeps its usual short idle.
- **A pinned seed is a current-generator seed.** The fresh-launch path no longer stamps the
  legacy generator on a seeded arena (Scavenger, Dig Dash, Satori Rush and the races moved; a
  Satori Rush world saved before keeps its own generator when resumed). Scavenger and Satori
  Rush also carry a 5 x 5 pad and a `look`, so a fresh run starts facing land, not a tree
  trunk or open sea.
- **Races** are laid from the world's spawn column (`trials::course_cells`), each on its own
  seed (`TrialDef::seed`), course `RACE_COURSE` 3. A trials store from an older course drops its
  race bests and rival ghosts on load (`TrialBests::drop_old_courses`, store field
  `race_course`; a store with no field is course 1) and never merges them in; challenge
  progress is kept. A `.axeghost` file below version 3 ran an old course and is refused
  ("This ghost ran the old course, so it can't race the new one.").
- **Only the race's own arena is its course** (review fix, 2026-12-19). A race counts (a best
  kept, the PB and rival ghosts run, the best exportable) only when it is armed in its own arena:
  the running scenario's `trial_race` names it and the world's seed is its `TrialDef::seed`
  (`trials::on_pinned_course`, `ActiveTrial::canonical`). A `/trial <race>` in any other world is
  practice: timed and shown, no ghost, no best, and the end card says "Practice run: only the
  Trials board's course keeps your best." (`trials::PRACTICE_LINE`).
- **Start and finish.** `start_trial` brings the start column back (`load_one_column`) before it
  reads the ground, so a Try Again after a long course does not drop the runner at the empty
  column's sea-level fallback inside a hill. The finish beacon is planted once, at the launch or
  when its column streams in, and its base is kept (`ActiveTrial::beacon_base`): it never re-reads
  the surface, which its own lanterns would raise (until 0.7.2 it grew by three every tick).
- **Start line and finish gate (art review M3).** On the race's own arena only (`canonical`, so a
  player's own ground is never painted), `start_trial` lays a five-wide line four cells ahead,
  across the course (`trials::race_marks`): limestone and coal block painted into the top ground
  block, plants on it cleared, a fence post with a red banner at each end, three cells across. On a
  diagonal course the line is centred where the straight line to the finish crosses its row, so the
  runner's way passes its middle, never a post. The finish gets the same line under a gate: posts at
  three across and a level lintel of seven yellow paper lanterns four above the highest ground under
  it. A finish with no ground in reach, and every practice run, keep the three-lantern beacon. Try
  again and a repeat `/trial` lay the same cells, never a second tier: the marks are never read as
  ground (`race_marks::is_mark`; a paper lantern and a banner are solid cubes) and the finish is
  read down through its own lanterns (`race_marks::finish_ground`), so a practice beacon in a
  player's own world never grows (review 2, N1). Only a run on the race's own arena takes a
  postcard; a practice run takes none (N6). The
  runner opens looking a little down (`race_marks::START_PITCH`). The line sits four cells ahead,
  or on the nearest level row of 3, 5, 6 or 2 (`AHEAD_TRIES`), so it never breaks over a step. The
  marks are dressing and change no course; course 3 moved the Cross Country start to `[3, -8]` and
  the Marathon start to `[0, 19]` from the spawn column, onto level open ground with at least eight
  clear blocks ahead and a walkable first twelve (course 2's starts faced a hillside and a step).
- **Released names and definitions.** 0.7.2's Power Plant title ("... a windmill in the storm
  ...") is in `trials::OLD_TRIAL_NAMES`, and its `Windmill` way is renamed `Wind turbine`
  (`OLD_ROUTE_NAMES`, unioned with any new record), so an upgrade keeps the tick, the ways and
  Catch the Wind's unlock. Archive import and handover keep a world's scenario only as this build
  ships it, or exactly as a release shipped it (`scenario::RELEASED_DEFS`: 0.7.2's Satori Rush,
  `assets/scenarios/released/`).
- **Pad bounds.** A pad's footprint and blend ring must stay within `MAX_PAD_REACH` (48) of the
  spawn on both axes, as well as under `MAX_PAD_COLUMNS` (widened arithmetic,
  `ArenaPad::within_limits`), and every chunk column it would write must already be generated;
  otherwise it is not laid at all. The lint refuses a pad over its reach.
- **Proof:** `test_integration::dressed_arenas` builds every dressed arena on its pinned seed
  with no GPU (pad level and open to the sky, every arena block has a floor or rests on a block
  beside it, as a lintel on its posts, every mob stands in
  air on solid ground, scenery in the start view) and checks the race courses and the seeded
  runs' spawns; `game_harness_trial_start_views` shoots each start view through the real launch
  and checks it built where the proof did. `arena_seed_scan` (ignored) is the seed search.
- **Dig Dash** (internal id and file `hash-dash`, kind `HashDash`): renamed from Hash Dash,
  since nothing in it hashes. It scores `Scoring::BlocksMined`, one per block that comes out
  for the player (a break that carries work: natural, harvestable, not instant), and the end
  card says "You mined N blocks!". `Scoring::Work` remains only for the built-in `test`
  scenario (its lines now read "Score").

### 8b.5 The Trials island (Part C §C.3; built 2026-11-08)

A walkable hub where each unlocked trial is a doorway. Code:
`trials_island_layout.rs` (pure layout, unit-tested), `trials_island_build.rs`
(what the layout is fed, the column write), `trials_island_flow.rs` (visit,
doorways, launch and return), `trials_island_ui.rs` (the card).

- **The world.** `assets/scenarios/trials-island.json`: `FreeRoam`,
  `ArenaMode::Resume` (one persistent world, folder `exp-trials-island`),
  `world_type: "flat"` with `ground: "water"` (a new optional `ScenarioDef`
  field copied to `WorldMeta.ground` on a fresh arena), day-locked, no mobs.
  It is in neither `EXPLORER_CHALLENGES` nor `TRIAL_ORDER`. Entered from the
  gallery header's "Walk the island" (a plain `PlayScenario`). The visit
  starts on the first play tick in a world whose folder is the island's; no
  scenario runs there (the def is only the world's shape).
- **Layout** (square distance `max(|x|, |z|)` from spawn at the origin, floor
  y 79; shape in `trials_island_shape.rs`, ground in `trials_island_ground.rs`):
  plaza 0..=4 (marble, four lanterns, and a flush 5 x 5 compass let into
  it: a marble heart where a visit starts, an arm in each district's colour
  pointing down its avenue, Bloom's pink running on north to the isle, cream
  and copper between, the clock corner's red at its corners), inner lawn 5..=8, running track 9..=11, four district wedges
  (Make north, Tend east, Tech south, Brave west). Each district's avenue
  (5 wide) runs from the plaza through its rows to the beach, with a lamp each
  side at the sand; its signpost stands beside it, 6 out and 3 off its line
  (the Bloom signpost beside the Make avenue just past the track, with a
  poppy; the track's at its inner edge beside the Make avenue), so the first
  view from spawn runs clear down the avenue and over the bridge to the isle's
  tree (`the_landing_looks_clear_down_the_avenue`); plot rows start at 15 and step 8, plots either side of the
  avenue, nearest first (per row 2, 4, 6, then 6 or more). **The island grows
  with the trials** (2026-12-19): every compass district takes as many rows as
  the fullest one needs (never fewer than 3; Make's 14 need 4), so a new trial
  always has a plot and an added row moves no plot (the Bloom isle moves out
  with the shore as a whole). **The coast** (2026-12-19,
  `trials_island_coast.rs`): every plot the island has room for, its walkway,
  the avenues and the track sit in a protected core that is always land
  (square distance up to 2 behind the last row, less its four empty corners).
  Past it the coast is a rectangle 8 further out with its corners rounded over
  18, pushed out into headlands (up to 8) and drawn back into bays (up to 5,
  leaving 3 of lawn) by seeded value noise, the beach 2 to 5 wide with
  shingle stretches, low stone outcrops at the water's edge, low grass knolls
  (1 to 2 high, never in the core or within 2 of the water) on the shore
  lawn, and three rocks out at sea. Across an avenue's end the coast holds the
  value on the avenue's line, so each avenue runs on to a straight beach
  (`Shape::axis_end`); facing the isle the coast stays within 2 behind its
  line and the beach stays 2, and at the bridge it holds its line, so the channel is 5 at the
  bridge and the bridge's length is fixed. The isle's south shore draws back
  in coves away from the bridge. The water is written down to the bottom row (y 77), which
  washes away an older island's earth. `the_coast_never_reaches_a_plot_or_its_walkway`
  and `the_coast_is_shaped_not_square` hold it for 3 to 7 rows. The clock corner holds four doorways, one per side of the track; a
  fifth clock trial fails `every_trial_has_a_doorway_when_all_are_open`. **The Bloom shelf has its own isle** north
  of the Make avenue, over a 5-wide channel: a plank bridge (built, with the
  Bloom signpost, once a Bloom trial shows; stone footings at the water's
  edges, grass, flowers and stones on both banks), a path to a garden at the
  isle's heart (a tree in sight from spawn straight up the avenue, a willow
  over a little pond, drifts of flowers; the nearest plots stand 7 from the
  path to make room for it), and rows of pink plots either side of the path
  (3 a side per row, rows added as the shelf grows). The isle's outline is
  rounded over 12 and lobed out by up to 6 on its east, west and north sides. The land is earth from the sea floor up
  (the island world's sea is 8 deep, `trials_island_layout::SEA_DEPTH`), and a beach
  is sand on sandstone from the sea floor up, so nothing hangs over open water. A district plot is 8 by 6: a flush coloured plinth (the engine
  has no step-up, so a raised one would need a jump), an arch with a 3-wide,
  4-tall opening and a lantern on top, built in its district's own manner
  (`trials_island_arch.rs`): Make oak columns with copper capitals and a cream
  lintel; Tend pale birch with leaves on its corners; Tech deep slate piers
  banded in copper; Brave dark cobble with buttresses, violet banners and a
  studded, crenellated top; Bloom pale pink stone with trailing leaves. The
  card diorama (`card_art` data, or `RACE_ART` for races) is built beside it
  at full scale with its bottom layer set into the floor, turned so its busier
  end (more, and taller, non-ground blocks in its first two cells) faces the
  walkway; then an oak sign with the gallery title and the shelf's banner on a
  post beside it. The four clock-corner doorways straddle the track, one per
  side, under a red and cream chequered beam with a red and a white flag,
  their dioramas on the inner lawn. **Scenery** (`trials_island_scenery.rs`):
  scenes about 7 x 5 on a jittered grid 10 apart over the open lawn, each in
  its district's manner (Make apple trees, log stacks and a timber shelter;
  Tend fenced crop beds, hay and a trough, birches; Tech a stone workshop, a
  copper-lined channel, a little wired machine; Brave broken battlements, a
  training yard, a ruined tower corner; Bloom flower drifts, a willow, a
  pond), and at the track's outer corners a flag, a stone bench and course
  markers. Scenery keeps off every plot the island has room for (open, hinted,
  hidden or unused), its walkway and two round it, the avenues, the plaza and
  the track, so it blocks no way and tells nothing of trials to come
  (`scenery_dresses_the_lawn_the_same_whatever_is_unlocked`).
- **Fixed plots.** Every trial has a fixed plot (its index within its
  district in `TRIAL_ORDER`), whatever is unlocked, so a doorway never moves.
  Open trials (the gallery's cards) get a doorway; `next_hints` trials get a
  roped-off plot (fence posts) with the hint on a sign; the rest stay grass,
  so nothing tells how many there are. Signs carry names and hints only.
- **Writing it.** The layout covers the whole built area, air included, and
  is written column by column as each column's floor chunk exists (a write
  into an ungenerated column would conjure an empty chunk the flat generator
  then skips: a hole with no floor). Only differing cells are written, so the
  write is idempotent; it runs on every visit, so new unlocks appear and a
  hint plot becomes a doorway (its sign removed). Changed columns get a fresh
  light pass and a remesh.
- **Liquids in dioramas** are cased in glass wherever they would touch air,
  and lava is lidded, so nothing flows or sets fire to the island.
- **Protection.** A block aimed at in the built area (main island and isle,
  sand and water included) or the ring round it cannot be broken or built on, in any game mode (the break
  and place intents are dropped). Beyond it the player may build.
- **Doorways.** A card opens when the feet step into an arch's opening from
  outside it (arriving in one, or standing on after closing, opens nothing)
  and closes when the feet leave its plinth. The card is the gallery's hero
  view (`trials_gallery_ui::draw_hero`, Play not focused, so the movement
  keys still move) in a panel on the right; the cursor is freed for Play
  (`cursor_must_be_free`). Enter also plays. Opening a card clears its New
  mark. On touch, entry releases held actions and movement. Only Pause and
  the stick remain active beside the card, or above and below it on a narrow
  phone. Start a fresh drag on the stick to step away. It continues as the
  card closes. A finger reading the brief or tapping Play cannot also move,
  look, select a slot or use an item, even if another finger walks out.
  A modal or world handover takes priority over the card.
- **Launch and return.** Play stands the player on the doorway's return spot
  (on the walkway, three in front of the arch, facing it, so the arch, its
  diorama and sign are in view; for the clock corner four along the track), leaves the island with a save, and
  queues the trial's `PlayScenario` (not `launch_scenario_from_world`, which
  would overlay a kit-less trial in the island itself), then sets
  `GameState.island_return` (the token and the trial's folder). A trial's end
  card "Back to Trials" (race panel or challenge card) reads it before
  leaving and, from that trial's world, queues the island again with
  `island_arrival` set to the doorway, where the visit puts the player.
  `leave_world` clears `island_return`, so the pause menu's Save & Quit
  ("Back to menu") still goes to the lobby. A Challenge's "Try again" and "Next" carry
  it across their hop (§8b.6); Next points it at the new trial's doorway.
- **Postcards.** Each open doorway whose trial has a postcard
  (`postcard::newest_png`) hangs it as a wall exhibit on the arch's top, the
  image written as `island-postcard-<token>.png` in the island world's
  `exhibits/` folder (on the web, handed to the exhibit loader in memory). The
  island's own exhibits are replaced on each visit; others are kept.
- **Known limits:** doors, chests and machines in dioramas are inert only
  because right-click is dropped in the built area; the weather is not locked
  (no scenario runs on the island); on the web the cursor stays free after a
  card closes until the player clicks back into the game.

### 8b.6 Results on short screens

The Race and scenario result cards (`hud_ui_results.rs`) fit the seat's viewport intersected
with the platform safe area, in egui points. Fixed card heights used to leave the last actions
below the edge of a phone once a postcard or the recovery flower appeared.

- Reserve the actions first. Every action has a plain text label and a 48-point target. A
  Race offers **Back to Trials** and **Try again** (stacked below 266 points of content
  width). A Trial (a Challenge) offers **Next: <title>** when there is a next trial (the
  primary, on a full-width row of its own), then **Keep playing**, **Try again** and **Back
  to Trials**, sharing a row when each gets 128 points, else two to a row, else one to a row;
  the panel grows by the extra rows. A long Next title is truncated. Other experiences offer
  only **Back to Menu**.
- **The loop round a Trial** (`trials_loop.rs`, 2026-12-18). The card names the trial by its
  short title (`trial_title`: the display name before the dash) over "Trial complete!".
  - **Try again** is one function, `GameState::scenario_try_again`, for the end card and
    the pause menu (`pause_try_again`; a Race re-arms in place there), routed by
    `world_exit::retry_mode`. A run in its fresh arena, or one that needs a world of its own,
    is relaunched through the gallery's Play path
    (`world_exit::relaunch_in_fresh_arena`: leave with a save, queue `PlayScenario`), so
    the world is remade (`ArenaMode::Reuse`), the arena and its mobs are laid and the kit
    is handed out once. Before, it restarted the steps in the used world: dead raiders stayed
    dead (four fighting trials could not be won again) and the pause menu's restart dropped
    the Grey Quarry's tempo, so it could never finish. Only an overlay that needs nothing of
    its own restarts in place. In a networked session an arena trial's Try again is refused
    with `ARENA_ONLINE_REFUSAL` (review 2026-12-19, #3: the in-place restart there handed the
    kit out again over dead raiders and a founded Place); the Place-trial rewind that served
    it is gone. A trial launched from the island keeps `island_return` across the hop. An
    automatic relaunch (Try again, Next, a J board or `/scenario` hop) carries Player 1's
    controller and the local seat count (`local_join::RelaunchSeats`, set by `hop_to_arena`,
    read by the lobby frame that fires the launch instead of a fresh press, then by the new
    world's first play tick, which sits the couch again before the kit goes round; review #9).
    Once the arena is laid round Player 1, each re-seated player stands on the nearest cell
    that holds them (`local_join::seat_spawn_clear`: beside Player 1 as a couch join places
    it, else behind, else round them), never over the arena's lava (review 2, N7).
  - **The launch** (`MenuAction::PlayScenario`): a fresh arena's old folder is deleted and its
    meta written through `world_exit::prepare_fresh_arena`; if either fails nothing is armed,
    `pending_scenario_launch` is cleared and the lobby shows `ARENA_SETUP_FAILED` (review #8).
  - **Keep playing** sets `GameState.trial_end.closed`: the card closes, the cursor is
    captured again and the finished run stays in place (still ended, so nothing fires
    again). Every end-card gate reads `GameState::scenario_end_card_up`, not the scenario
    alone. The badge reads "<title> · Done", timed trials included (`hud_ui::scenario_badge_label`,
    review #18); the pause menu's Leave is the way out. The
    postcard is taken when the card first shows, as before.
  - **Next** is `trials_unlock::next_trial(token, bests, show_all, fresh)`: a trial the
    gallery shows this player (`gallery_shows`: the front shelf, unlocked by doing, or every
    one with `show_all`), not done (a race: has a best time), not the one just played. One
    this run made appear (`fresh`, the gallery's list now less its list when the run began)
    wins; otherwise the next in `TRIAL_ORDER`, wrapping round to the start. It is worked out
    once, on the card's first frame after the run is marked done, and launched through the
    same relaunch; an island launch's way back follows it to the new trial's doorway. When
    the run made trials appear the card says so in one line ("New trial: <title>").
    In a networked session the card offers no Next (`trials_loop::offered`) and
    `play_next_trial` refuses with `ARENA_ONLINE_REFUSAL` (review 2026-12-19, #2).
    `show_all` is passed `false` until the gallery's "Show every trial" switch is wired
    (`trials_loop::SHOW_EVERY_TRIAL`, a bridge).
- **Short names in the HUD.** The top-centre badge, the start toast ("🎯 Trial: <title> —
  press H for Steps"), the Steps title and the end card use `trial_title`. The badge is
  centred on its measured width (egui pivot) and wraps inside the seat's view.
- **The top of the view** (`hud_ui/trial_top.rs`, 2026-12-19). One reading order: the
  minimap (top right), then the trial line (top centre: the badge, or a race's clock; on
  touch, the line above the controls), then Satoshi's briefing under it. Every piece of
  that strip notes its rect for the pass, and what comes later is placed below what is
  already there: the briefing (`hud_ui/brief.rs`) takes the free spot that ends highest in the
  centre column or the column left of the minimap, never past the middle of the view
  (the crosshair) and never over the minimap or a touch control; with no free spot it is
  not drawn (the Steps carry the same words). The nostrich and blimp meters sit under
  the noted strip. A keyboard briefing that the player closed with the Steps stays
  closed. The badge (`hud_ui/trial_badge.rs`) reads title and progress ("2 / 4",
  "Score 12", "5 mined") on one row and the step to do now under it; a timed trial's
  clock is the number. A race clock reads name, time, then a progress bar with
  "d / t blocks" and the best. All of them use one panel: deep fill, a shelf-coloured
  stripe on the left (the trial's shelf colour; races copper), a 1-point border.
  Satoshi's face is the 16-pixel `entity/satoshi/head_front` tile scaled by a whole
  number in a copper frame (`hud_ui/satoshi_face.rs`). The Steps panel draws its text as
  rows (`hud_ui/steps/doc.rs`): a gold diamond for the step to do now, a green tick for
  a done one, a dot for later, headings in copper, a wrapped line hanging under its own
  text, Satoshi's tip with his face. `hud_ui::trial_top::tests` checks that nothing
  overlaps at 1280 x 800, 834 x 1112, 390 x 844 and 844 x 390 for keyboard and touch.
- **Postcards are framed** (`renderer/postcard_capture.rs`, `postcard::aim`). The capture
  is always drawn 16:9 with a lens about 15% wider than the player's (so a portrait phone
  gets a landscape photograph, not a sliver of its view), and a race's finish beacon or a
  Place trial's first area is the subject: the camera stands a little back and above
  the player and looks at it (from behind the player when the player stands on it). A
  subject further than 48 blocks keeps the player's own view. The burst goes up over the
  subject. Postcards taken before stay as they are.
- The card is sized to what it holds (measured in a sizing pass), not to the screen, and
  centred in the safe view; a race card shows the time large, a "New best" or "First time"
  flag, the best and the rival line under it, with the trial's shelf emblem by its name.
- Hold the same 16:9 picture area while the postcard develops and when the picture arrives.
  A capture failure leaves the result usable without a picture. Short wide screens put the
  picture beside the result. Portrait screens put it above. On a seat with less than 144
  points of body height the picture scrolls with the details.
- Wrap and scroll the result separately from the actions. Keep the Race time, best and
  rival verdict, a timed result, the completed route, or the Place flower, recovery
  sentence and Satoshi's line as applicable. A new attempt starts at the top.
- `hud_ui::results::tests` drives touches and scrolls against the painted controls with
  safe-area insets, including 765 × 344, 866 × 387, 320 × 480 and both tablet orientations.

---

## 9. Mob System

#### Entity System (Step 7 — Foundation)

hecs ECS stores all mob entities with components: Position, Velocity, MobKind,
Hitbox, OnGround. Entity physics runs at 20 TPS (gravity, ground collision).

Initial mob types rendered as coloured cubes:
- Cow: 0.9x1.4x0.9, brown, 10 HP
- Brigand: 0.6x1.95x0.6, tunic-clad humanoid, 20 HP
- Chicken: 0.4x0.7x0.4, white, 4 HP

Test spawning: ~1 mob per 4 chunks, hash-deterministic placement on terrain surface.
Weighted distribution: 50% cow, 30% chicken, 20% Brigand.

#### Mob AI (Step 8 — Idle, Wander, Chase)

Hierarchical state machine per mob, ticked at 20 TPS:
- **Idle**: Stand still for 60-160 ticks (3-8 seconds), then pick wander target.
- **Wander**: Walk in a straight line toward a random point within 8 blocks. Return to Idle on arrival or if stuck (wall, cliff edge).
- **Chase** (hostile only): Walk directly toward player. Triggered when player is within 16 blocks. Give up at 32 blocks.
  - **Chase speed of the human raiders (playtest 2026-12-01, owner: "max a little faster than walk, so will catch if walking, but can easily sprint away"; "cap only" after P2).** The pace of a Brigand, Marauder or Berserker is held to a **ceiling**, `mob_ai::humanoid_chase_speed()` = min(1.15 x walk, halfway between walk and sprint) = **4.9645 b/s over the ground** (walk 4.317, sprint 5.612). A raider slower than the ceiling keeps its own speed and only a faster one is lowered to it, so nothing is faster than before and a sprinter always pulls away. It wanders and chases at the same pace. The ground speed is what counts: the AI sets the velocity each tick and `entity::DRAG` (0.91) takes its share before the move, so the toml `speed` x 0.91 is the figure: Brigand 4.5 x 0.91 = **4.095** (below walk: it still cannot catch a walking player), Marauder **4.55** (catches a walker), Berserker 6.0 x 0.91 = 5.46 lowered to **4.9645** (catches a walker). A first version of this change (P2) set all three to 4.9645, which made the Brigand and Marauder faster; the owner ruled that out. Test-pinned in `mob_ai::tests` (`a_raider_chases_at_its_own_speed_and_only_a_faster_one_is_lowered_to_the_cap`, `no_raider_is_faster_than_before`, a marauder and a berserker catch a walker, a sprinter gains on every raider), through the shared `sim_mobs` phases. Other hostiles keep their toml speed.
  - **Bears are neutral (playtest 2026-12-01, owner: "bears only fight back").** `mob_ai::is_neutral` (the Bear and the Polar Bear) never acquires a player in the generic AI (Idle, Wander or a campfire visit) and drops a Chase it is in. See §9.2 for whom it fights.
  - **Stops at the player's box (playtest 2026-11-24).** A chaser steps toward the player only until its box is `mob_ai::MELEE_CONTACT_GAP` (0.02 blocks) short of the player's, then holds there (still facing the player) while it is in melee reach, and steps again as soon as the player moves off. The step is `mob_ai::melee_approach_step`: the boxes are axis-aligned, so the stop line is the larger horizontal axis offset reaching the sum of the half-widths, and the last step is clamped to land on it (a diagonal approach stops on the box, not on a circle). It holds only where the mob could hit from: the player's feet level with the mob's or up to 1.8 above (`combat::in_melee_height`, the band `hostiles_in_reach` lands hits in). A mob on a ledge above the player keeps stepping, drops and attacks (while it is still above, its box overhanging the ledge, it can push the player 1.5 to 2.3 blocks across the drop, as before the fix; once down it holds: test-pinned, `a_hostile_on_a_ledge_above_still_comes_down_and_reaches_the_player`), and a player two or more blocks up is walked under as before. The shark's stop (`mob_ai::approach_step_to_box`) is not height-gated, as its bite ignores height. **What was wrong:** the chase walked on into the player at full speed every tick, and `entity::push_player_from_entities` (which moves only the player, out of any mob box it overlaps) carried the player backwards at the mob's speed. An unshielded player barely noticed, as each landed hit's knockback parted them; behind a raised shield (no knockback) the tester was walked back until something stopped them, though every frontal hit was blocked. The rule covers every mover that closes on a player: the generic Chase (every `MobCategory::Hostile` species), the hyena's Hunt and Aggro, the bear's Aggro and the shark's hunt (its horizontal advance; it still dives), in the one `sim_mobs` pass that standalone, lending and dedicated worlds all run. Every hostile stopped on the diagonal is still inside the 1.5-block hostile melee reach (the widest, the bear: (0.3 + 0.7 + 0.02) x sqrt 2 = 1.44; test-pinned). The shove itself is unchanged: a player who walks into a standing mob is still pushed out and the mob stays put. The goat's charge is a deliberate ram that knocks back and is not changed.

Movement is direct-line (no A* pathfinding). Mobs follow terrain with 1-block step-up. Passive mobs avoid edges; hostile mobs drop up to 3 blocks.

Speeds: Cow 0.7 b/s, Brigand 1.1 b/s, Chicken 0.5 b/s. (Tuned down for better feel.) *As built the speeds are the `data/mobs/*.toml` values less drag (x 0.91 over the ground); the human raiders' chase is set by the rule above.*

Scan interval: Hostile mobs check for player every 10 ticks (0.5s).

Since built: a flee state (`AiState::Flee`, prey bolt when struck) and a chase state. Still not implemented: A* pathfinding (movement is direct-line with ground following, `mob_ai.rs`), line-of-sight and group behaviour.

#### Textured Mob Models (Step 9)

Multi-cuboid entity models with per-face procedural textures and walk animation.

Each mob is defined as a list of `ModelPart` structs: origin, size, pivot point, per-face texture layers, animation flag + phase offset. Models defined in `entity_model.rs`:
- Cow: 6 parts (body, head, 4 legs)
- Brigand: 6 parts (torso, head, 2 arms, 2 legs)
- Chicken: 6 parts (body, head, 2 wings, 2 legs)

Rendering: Entity pipeline reuses the chunk shader (lighting, fog, textures) but with `cull_mode: None` (no back-face culling — required because yaw rotation can flip winding). 18 procedural mob textures added to the block texture array (layers 16-33).

Walk animation: Animated parts rotate around their pivot on the X axis. Frequency 2.5 Hz, amplitude ±0.4 radians. Phase offset alternates legs (0.0 / 0.5).

Entity hide distance: Entities within 0.5 blocks of camera are not rendered (prevents seeing insides).

#### Combat System (Step 10)

**Player health:** 20 HP (10 hearts). Displayed as red squares above the hotbar via the crosshair pipeline. Half-hearts shown as half-width squares.

**Melee attack (left click):**
- Reach: 3.0 blocks
- Fist damage: 1.0
- Cooldown: 10 ticks (0.5 seconds)
- Critical hit: 1.5x damage when falling (not on ground)
- Knockback: 0.4 blocks horizontal + 0.3 upward pop. +0.4 extra when sprinting.
- Target selection: Closest entity along look direction with dot product > 0.5.

**Entity health:** Health component (current, max, flash_timer, invincible_timer). Damage flash: all vertex normals overridden to [0,1,0] for 6 ticks (bright white flash). Invincibility: 10 ticks after being hit.

**Hostile contact damage:** 3.0 damage when player within 1.5 blocks horizontally and overlapping vertically. Uses same invincibility/knockback system. **Playtest 2026-12-01 (owner, "lower early damage"):** a Brigand or Marauder hits for **2** (`combat::RAIDER_MELEE_DAMAGE`, per contact through `combat::hostile_melee_damage`; the shield's wear follows the same figure); every other hostile keeps the baseline 3 (Berserker, Bear, Polar Bear, Hyena share it, unchanged; a Bear or Polar Bear only hits the player it is angry with). After the difficulty table: Easy min(d/2 + 1, d) = 2 (was 2.5), Normal 2 (was 3), Hard 3 (was 4.5). A neutral bear is in reach only of the player it is angry with (`combat::hostiles_in_reach` takes the body's player slot).

**Death & respawn:** Player dies at 0 HP → 40-tick delay (2 seconds) → auto-respawn at world spawn with full health. Dead entities despawned from ECS. *(Superseded: no timer, the player chooses Respawn, and the spot is the one rule of §6.7 item 5.)*

**Player-entity collision:** AABB push-apart on X/Z axes. Player is pushed out of mob hitboxes each tick (prevents walking through mobs), except a pet on a shoulder (`companion::is_perched`). **The push never puts the player inside a block (playtest 2026-12-01 — "enemy knockback also pushed the player into blocks"):** `entity::push_player_from_entities` takes the world and clamps the push on its axis at the first collision box ahead (`physics::clear_push`, with the X/Z passes' insets); a box the player already touches on that side allows none, and the player then stays overlapping the mob's box. Before, it moved the position by up to 0.3 plus the mob's half-width (a whole block for a bear) with no look at the world, so a mob beside a player in a 1-wide shaft put the body into the wall, and nothing pushed it out. Knockback itself is velocity and goes through collision. Every caller (the local game loop, `GameServer::tick` for server-simulated joiners) shares the one function. Test-pinned: `a_mob_beside_a_player_flush_on_a_wall_never_pushes_it_into_the_wall`.

Left click priority: Entity attack first, fall through to block break if no entity hit.

Since built: armour (`armour.rs`, `PlayerSlot.armour_slots`), hunger (`combat.rs`), item drops on death (`death_drops.rs`) and a death screen (`hud_ui::draw_death_screen`). Weapons exist as tools (e.g. `ToolType::Sword`).

#### World Persistence (Step 11)

Simple prototype format (production region files are future):
- `worlds/<folder>/world.dat` — bincode-serialized `WorldSave` struct: seed, player position, health, hotbar slot, inventory (36 slots as block_id + count).
- `worlds/<folder>/world_meta.json` — JSON: display name, description, game mode, creation date, icon (reserved). See World Metadata below.
- `worlds/<folder>/chunks/<cx>_<cy>_<cz>.chunk` — raw little-endian u16 array (4096 blocks × 2 bytes = 8192 bytes per chunk). Only non-empty chunks saved.

`chunk_record::encode` / `chunk_record::decode` for the files (the chunk's `Chunk::wire_bytes()` plus, when it has a free cell, its 512-byte free mask: Tier 3 S3, Spec "Tier 3" §11.2); `Chunk::wire_bytes()` / `Chunk::from_wire_bytes()` for the wire.

**Save triggers:** Escape→quit, window close. **Load triggers:** On initial_load if save exists.

On load: restore player state, mark loaded columns, register water sources, generate missing columns within render distance, mesh everything, scatter mobs.

Since built: an autosave timer and entity / block-entity persistence (`WorldSave`, see Spec 02 as-built banner). Still not implemented: region files, zstd compression, CRC checksums.

##### World Metadata (`world_meta.json`)

```json
{
  "display_name": "My Castle World",
  "description": "A massive castle project with underground mines",
  "game_mode": "survival",
  "created_at": "2026-03-28T14:30:00Z",
  "icon": null
}
```

- `display_name` — player-facing name, independent of the folder name on disk. Renaming changes only this field, never the folder.
- `description` — optional short text shown on the world card in the menu.
- `game_mode` — `"survival"` or `"creative"`. Displayed as a badge. Default: `"survival"`.
- `created_at` — ISO 8601 timestamp, set once at creation.
- `icon` — reserved for future custom world icons/thumbnails. Always `null` for now.

**Backward compatibility:** Existing worlds without `world_meta.json` get auto-generated defaults on menu scan: folder name becomes display name, empty description, `"survival"` game mode, `world.dat` mtime as creation date. Auto-generated metadata is not written to disk until the player edits something.

**Derived data (not stored):** Last played = `world.dat` mtime. World size = sum of all files in the directory. Both computed at menu load time.

##### World Entry (Menu Display)

```rust
#[derive(Serialize, Deserialize, Clone)]
pub struct WorldMeta {
    pub display_name: String,
    pub description: String,
    pub game_mode: String,
    pub created_at: String,
    pub icon: Option<String>,
}

pub struct WorldEntry {
    pub folder_name: String,
    pub meta: WorldMeta,
    pub last_played: std::time::SystemTime,
    pub size_bytes: u64,
}
```

#### World Select Menu + Pause Menu (Step 12)

All menus rendered via **egui** (immediate-mode GUI). See Spec 03 Section 8 for the UI rendering architecture and design philosophy. The UI is modern and clean — anti-aliased fonts, smooth panels, thematic colours — not pixel-art.

##### Main Menu — World List (`menu.rs`)

Dark slate background (`#0d121c`), "AXE'N'STAX" title in gold accent, "Your Worlds" subtitle.

Each world is a **card** showing:
- Display name (large, white text)
- Game mode badge (green pill "SURVIVAL" or blue pill "CREATIVE")
- Description (small grey text, or italic "No description" if empty)
- Last played (relative time: "2 hours ago", "Yesterday", "3 days ago")
- World size ("27 MB")

Cards sorted by last played (most recent first).

**Selection and actions:**
- Click a card to select it (blue border highlight, action bar revealed).
- Double-click to play immediately.
- Action bar on selected card: **Play** (green, prominent), **Edit** (name + description dialog), **Fork** (duplicate world), **Delete** (red, two-button confirm).
- "+ Create New World" button below the list (dashed border).

**Empty state:** If no worlds exist, centred "No worlds yet" message with prominent "Create Your First World" button.

##### Create New World Dialog

Modal overlay with:
- **World Name** — text input, required. Placeholder: "My New World". Becomes `display_name` in metadata and sanitised folder name on disk.
- **Seed** — optional text. A number is used directly and other text is hashed to a u32. Blank selects a random seed.
- **Millrace Crossing** is a Survival-only world choice. When selected, a fixed-landscape note replaces the seed field. Returning to Normal retains the typed seed. Choosing Creative clears the Crossing choice. The player chooses a pace and commands as for other new Survival worlds. See §16.14 and Spec 02 §5.3.11.
- Buttons: **Create & Play** (green), **Cancel**.

Folder name: lowercased, spaces to underscores, non-alphanumeric stripped, truncated to 32 chars. Collision appends `_2`, `_3`, etc.

Native Create reserves the folder exclusively and enters the world only after its metadata is written. On failure the form keeps all choices, including a seed hidden by Millrace Crossing, and offers a retry. Cleanup only attempts to remove an empty reservation.

##### World Actions (from main menu)

- **Play** — load and enter the world.
- **Edit** — modal dialog with name (pre-filled) and description (pre-filled) fields. Changes only those fields in the current `world_meta.json`. Folder name unchanged. Native Edit and Delete check the selected card and save again at confirmation (Spec 02 §8.4). A detected change prompts the player to review the refreshed list.
- **Fork** — duplicates entire world directory to a new folder. New world gets display name `"<original> (fork)"`, description `"Forked from <original>"`, fresh `created_at`. Brief "Forking..." status on card.
- **Delete** — a two-button confirm (changed 2026-11-15: it used to ask for the world's name typed exactly, which on a phone meant a keyboard that does not capitalise against a case-sensitive match):
  1. Title "Delete this world?"; body "Are you sure you want to delete <name>? This can't be undone."
  2. **Cancel** on the left, **Delete** on the right in a warning colour. No text field, so no on-screen keyboard is raised for it, on desktop or touch.
  3. **Cancel holds the keyboard focus** whenever the dialog is up, so Enter (or a pad's A) can only cancel. **Delete fires on a mouse click or a tap and on nothing else**: Enter or Space on a Delete the player has Tabbed or arrowed to does nothing, so no number of key presses can delete a world. Esc and Back cancel (the dialog reads Esc, a pad's B injected as Esc, and Android Back as egui's `BrowserBack` itself: a focused button makes egui swallow the key before the lobby's Escape handler sees it, so the earlier test that called `lobby_escape` directly missed it); a click outside the card does nothing. The same dialog on desktop and touch.
  This keeps accidental deletion hard (a deliberate pointer action on the button named Delete, with Cancel the default) without a typing step. Pinned by `menu_delete_tests.rs`.

##### Pause Menu (in-game)

Semi-transparent dark overlay. Three buttons only:
1. **Resume** (green)
2. **Save** (blue)
3. **Save and Quit** (orange, → main menu)

Delete is deliberately absent from the pause menu. Destructive actions belong in the main menu where you can see all worlds and make a deliberate choice, not in the heat of gameplay.

##### Menu State Machine

```
GameMode::Menu { worlds, selected, dialog }
  dialog variants:
    None              — world list visible
    CreateDialog      — name + seed input
    EditDialog        — name + description input for selected world
    DeleteDialog      — two-button confirm (Cancel focused) for selected world
    Forking           — brief progress indicator (auto-dismisses)

GameMode::Playing
GameMode::Paused
```

Esc from dialog → close dialog, return to world list.
Esc from world list → quit game.
Esc from Playing → Paused.
Esc from Paused → resume Playing.

**Tick timing reset**: Whenever the game transitions to `GameMode::Playing` (from menu, from pause, from any UI state), the tick accumulator must be zeroed and `last_tick` reset to `Instant::now()`. Without this, time accumulated during pause/menu causes the tick loop to run up to 10 ticks in a single frame on resume, making everything run in fast-forward. This was a real bug — `reset_tick_timing()` must be called at every transition into Playing.

Current world folder name stored in `Mutex<Option<String>>` static. Cursor captured in Playing, free in Menu/Paused.

##### HUD (during gameplay, `hud_ui.rs`)

- Hotbar: 9 slots at bottom centre, styled with slate backgrounds and selection highlight. Item icons rendered from block texture atlas as egui textures. Stack counts in clean anti-aliased text.
- Hearts: above hotbar, red for full, grey for empty, half-heart support.
- Block name: held item name displayed above hotbar in clean text.
- Debug overlay (F3): position, chunk info, FPS, world time — left-aligned, semi-transparent background.
- Crosshair: rendered via dedicated GPU pipeline (not egui) — see Spec 03 Section 8.6.

##### Crafting UI (`craft_ui.rs`)

- 2×2 (player inventory) or 3×3 (crafting table) grid with result slot
- Arrow indicator between grid and result
- Full inventory grid below with hotbar and 27 main slots
- Drag cursor item follows mouse
- All rendered via egui with block textures as managed textures
- Drawing, hover and open state only: every item move is a `WindowClick` applied by `window::apply` (§3.6, "One window model")

##### Touch platforms + Android (`touch_input.rs`, 2026-10-03)

- **One gate.** `touch_input::TOUCH_PLATFORM` (`cfg!(any(wasm32, android))`) gates
  every touch site: event intake (`WindowEvent::Touch`), resize/pixels-per-point,
  the 20 Hz tick and 60 Hz frame intent merges, hold-to-zoom, touch look, the
  pause/chat buttons, the overlay draw, and per-frame edge clearing. Never add a
  bare `#[cfg(target_arch = "wasm32")]` touch gate: if one site drifts the game
  draws controls it never reads, or replays every tap because edges are never
  cleared. `GameState.touch` exists on every target for the same reason.
- `android_main` calls `set_touch_device(true)`, so the on-screen controls show
  immediately (the web sets it from `navigator.maxTouchPoints`).
- **Text entry: the text prompt (`text_prompt.rs`, 2026-11-14).** winit + egui
  cannot raise a soft keyboard (Android's `NativeActivity` has no text-editor
  view, so `showSoftInput` is ignored; the web build runs no hidden text agent),
  so on a touch device where `OS_KEYBOARD_PROMPT` is true (web and Android) a menu
  text field is a tap-to-type button and the touch Chat button asks for an OS
  text prompt. The prompt is **async on every platform**: the caller requests once
  (`request_text_prompt(key, label, initial, kind, max)`) and polls
  `take_text_prompt_result(key)` every frame it is drawn (`None` not ready,
  `Some(None)` cancelled, `Some(Some(text))` typed); a menu field does both through
  `text_field_prompt(caption, buf, tapped)`. Broker rules, each unit-tested on a
  fake backend: one prompt at a time (a request while one is open is ignored); an
  answer reaches only its own key, at most once (a menu field's key is
  `field:<caption>`, chat's is `chat`); an answer nobody collected is dropped by the
  next request, never filling another field; no dead keyboard (a backend that cannot
  show a prompt, or reports it gone, answers "cancelled"); and **a prompt belongs to
  the screen that asked** (2026-11-14 fix: "Room code" is on both Play together and
  Join Game, "World name" on both Create and Edit). Every frame the lobby
  (`draw_main_menu`, first thing: `menu::prompt_screen`, the Settings panel, else the
  open dialog's kind, else the page) or the world (the touch Chat block, in Playing or
  Paused: the world, with or without the skin panel) names the screen on show
  (`text_prompt::enter_screen`); a different screen is a new owner, and an answer for
  the old one, held or still to come, is dropped, even if a screen of the same kind
  opens again. A dialog replaced from outside by one of the same kind (an external
  link replacing Join Game with a new Join Game that holds the same address) is also a
  new screen: `LaunchLinks::offer` calls `text_prompt::note_dialog_replaced`, and
  `prompt_screen` hashes that count, so the old answer is dropped. Ordinary per-frame
  redraws and field edits never bump it. A menu field also takes an answer only while
  it still holds the text its prompt opened with. Kinds: Name (capitalised words: "World name", "Rename skin"), Chat (no
  suggestions or autocorrect, so `/give torch` survives), Plain (seed, room code,
  npub). **Caps** (`text_prompt::field_max_chars`, by caption; Android's
  `LengthFilter`, the web prompt has none): names 128 ("World name": the handover
  wire's world-name limit; "Rename skin" the same), "Minecraft username" 16 (the
  Mojang rule `mc_import::validate_username` checks), and one shared 4096
  (`TEXT_MAX_CHARS`) for everything else (room code, server address, Keep link, npub,
  seed): a Keep link is 145 characters and may sit inside a
  pasted message of several hundred, a `wss://` address may carry a long path, and the
  join parser has no fixed longest, so real join text is never cut. A
  prompt's cap is never below what its field already holds, so OK on an untouched
  prefill cannot cut it. Every lobby text field a phone can reach is this field (2026-12-11, after a phone playtest found Add a friend raised no keyboard): the sign-in window's bunker:// paste ("bunker:// link", 0.5.1), Add a friend ("Friend's address"), Your relays ("Relay address", in Settings and the sign-in window's Relays) and the Online port ("Port"); a field that reacts to edits compares its text before and after the draw, since the tap-to-type button reports no `changed()`. Chat is capped at `comms::MAX_CHAT_TEXT_LEN`. **Web:** `window.prompt()` at request time; the caller polls right after
  asking, so the answer lands on the tap's own frame, unchanged from before.
  On **Android**, `AxenstaxActivity.showTextPrompt` opens an asynchronous
  system dialogue. Search, names, book titles and chat use single-line input.
  For signs, book pages and world descriptions, Enter adds a line and OK
  returns the draft. The ordinary Done, Sign or Save action still commits the
  change. Cancelling leaves the draft alone. The broker rejects stale answers
  after switching screen, world, persona, catalogue, draft or page. Existing
  writing and visibility permissions still apply. Losing focus clears active
  touches. Desktop fields continue to use egui.
- **Chat and commands.** Commands off hides the touch Chat button. Check again
  when requesting text, accepting a reply and dispatching a command. A denied
  reply leaves no command in history. Apply the ordinary sender checks. Where
  applicable, the room-sharing notice and the guardian-copy notice occupy
  separate lines above the Android text field. The closed touch log keeps
  those notices after messages fade. It has no tap targets and sits above
  the stick, clear of the controls and held item.
- **Back = Escape.** Android's Back arrives as `PhysicalKey::Unidentified` +
  `NamedKey::BrowserBack`. Map the raw key to Escape for egui as well as
  mapping it to `KeyCode::Escape` in the engine. Drop repeats so it runs the
  same layered close (menu dialog → explorer → recipe book → inventory →
  villager → build choice → any open panel → pause; quit only from the lobby
  root). The manifest's `android:enableOnBackInvokedCallback="false"` is
  required: with targetSdk 36 on Android 16+, predictive back otherwise finishes
  the Activity without ever dispatching KEYCODE_BACK.
- **Widget + dialog sizing.** On Android only, egui uses thumb-sized targets
  (interact height 44, wider non-floating scrollbars). `draw_dialog_frame`
  switches to a compact card — height-capped, scrolling under a pinned title
  with an always-visible bar, width-capped — on Android **or** any viewport
  under 620 points tall (a landscape phone is ~411 points). Taller desktop and
  browser windows render exactly as before. Dialogs that bypass
  `draw_dialog_frame` (egui `Window`s such as Relays and Playing online) set
  `.vscroll(true)` on Android so their buttons stay reachable.
- **Hotbar hit-band scale (2026-11-14).** The hit-band is the hotbar `hud_ui`
  draws (`hotbar_geom`, in points) times the scale egui draws with. That scale
  is read from the window (`scale_factor` times egui's zoom factor) by
  `GameState::sync_touch_metrics`, on every resize, every `ScaleFactorChanged`
  and every touch start; never from `egui.ctx.pixels_per_point()`, which is 1.0
  until egui's first frame and on Android stayed 1.0 (every slot tap fell above
  the drawn hotbar and became a look drag). `layout_buttons(w, h, ppp)` takes the
  same scale so Inventory sits at the action end of the hotbar, or beside
  Chat when space is tight. The free-slot count sits above the action end.
- **Left-handed controls.** On Android and touch-enabled web devices, Settings
  in Pause and the lobby offers a checkbox above the presets. The local
  `GraphicsSettings.left_handed_touch` defaults to false for new and existing
  settings and survives changes of graphics preset. It affects neither world
  data nor multiplayer messages. The default stick is on the left. Ticking
  the box moves it to the right and puts the main actions on the left.
  `TouchLayout` exchanges button and stick positions within the usable area
  before applying window offsets. It moves the off-hand swap to the stick end
  of the bar. The nine slots still select 1 to 9 from left to right. Movement,
  camera drags, the avatar's hands, inventory, keyboard and pad keep their
  usual meanings. A change of layout drops all fingers, pending taps and
  motion, including any part of a double-tap. A fresh press is required.
- **Buttons hide behind a menu or the death screen.** `GameState::touch_suspended`
  is true when not `Playing` (pause, lobby, loading), when player 0 is dead, or
  when any panel is open (`p0_ui_modal_open`). While it is true the overlay is
  not drawn and a new touch is ignored (egui owns it, so Respawn is always
  tappable). On each change (open and close) `TouchInput::set_suspended` drops
  every held finger, button, stick and look drag, so nothing stays stuck and a
  drag begun in a menu never turns into a camera look afterwards. The death
  panel is centred in points (`hud_ui::death_panel_centre`). The inventory window
  gets a "Close" chip (top right) because the Inventory button, its only touch
  way out, is hidden then.
- **Jump and movement in 0.5.5.** A short press survives until the next
  simulation tick. Holding continues to swim or jump. Releasing ends the hold.
  A second finger cannot steal a held control or replace a look drag.
  The first 12% of stick travel is a dead zone. Movement increases radially
  and sprint starts above 92% of the drawn radius. Display scale is applied
  once. Cancel, focus loss and suspension clear holds, motion and queued edges.
  A host pause or handover clears gestures and keeps only Pause available in
  the gameplay overlay. Resuming requires fresh presses.
- **Context controls.** The off-hand box swaps items. Zoom takes touches only
  with a spyglass or during painting. A grapple needs the hook in the off-hand.
  During a Plan preview Turn rotates clockwise, Build requests the normal
  placement check and Cancel dismisses the preview. Changing into or out of
  the preview releases held touches. Cancel wins simultaneous presses.
  Neither preview press reaches the simulation as a block action. The inventory action
  cannot also fire. In a Trial use Steps or Hide for the objective. Back
  dismisses it after higher-priority panels. The clock continues to run.
  Touch labels the current step **Now** and completed steps **Done**. A race
  clock, distance and any personal best are shown in the scrollable card.
  A blocking result takes over all the gameplay touch targets, just as
  the race finish does. A non-blocking celebration leaves movement available.
- **Backing out of a recipe.** Back or Escape unwinds one ingredient at a
  time, then closes the guide before the inventory. The Close button still
  addresses the whole inventory. A frozen crafting window goes to Pause.
  A refusal to return the grid keeps the player's items and controls in reach.

#### Day-Night Cycle + Mob Spawning (Step 13)

World time: 0-23999 ticks, wraps. 0=sunrise, 6000=noon, 12000=sunset, 18000=midnight.
24000 ticks = 20 minutes real time per full day.

Sun direction computed from world time via sinusoidal elevation. Passed to shader as
`camera.sun_dir` uniform (xyz=direction, w=sky brightness 0.05-1.0). Ambient light
and fog colour scale with brightness. Sky clear colour transitions blue→dark.

Mob spawning: every 400 ticks (20 seconds), when brightness < 0.3 (night), try to
spawn up to 3 Brigands 24-64 blocks from player on solid ground. Soft mob cap of 80.

**Passive wildlife (column scatter) is reclaimed on chunk-column unload.**
`scatter_mobs_in_column` deterministically spawns passive wildlife and tags each
with the `Scattered` marker. When a column unloads, `despawn_mobs_in_column`
removes its `Scattered` mobs, so re-entering re-scatters the *same* deterministic
set rather than piling new mobs on the old — the latter grew passive-mob counts
without bound (the 80-cap above is hostile-only; engine audit 2026-06-04, B).
Villagers, iron golems and tamed pets are **not** `Scattered`, so they persist
across unload. A global `MAX_SCATTERED_MOBS` (512) backstops the count against a
teleport outrunning the unload pass. Regressions:
`entity::despawn_mobs_in_column_removes_only_scattered_mobs_in_that_column`,
`entity::reloading_a_column_does_not_accumulate_scattered_mobs`.

**Scatter surface = the real column top, not generator noise (#129, 2026-06-22).**
`scatter_mobs_in_column` previously placed land animals at
`BiomeGenerator::terrain_height` — which is sea-level *noise* (~`SEA_LEVEL` 62),
**not** the actual top of the column. Any world whose real floor differs buried
animals in the ground: authored worlds (the 600 Billion world's y64 floor) and
flat worlds (y79 floor) both spawned passives ~2–15 blocks underground. Fix: a
land spawn now uses `entity::real_surface_y`, which scans down from the world
ceiling to the first non-air block (mirroring the night/hostile spawner in
`spawning.rs`); **Ocean** keeps `terrain_height` (the seabed) so Squid still
spawns inside the water column at `surface + 1`. The existing AIR / WATER /
below-sea-level guards are unchanged. Regression:
`entity::real_surface_y_finds_authored_floor_not_noise_height`.

**Authored placed animals (#129 request, 2026-06-22).** A world-builder can pin
a *guaranteed* wild animal — e.g. a donkey by the donkey statue — with
**`/place <mob>`** (alias `/placemob`, `/anchor`; commands-gated). It spawns the
mob beside the player tagged with the `entity::Authored` ECS marker (no
`Scattered` marker → it survives chunk unload like a tamed pet, but it has no
owner). Authored mobs **persist in the `.axeworld`** by riding the existing
tamed-pet list: `tamed_mobs_to_saved` collects every `Authored`-marked mob into
`WorldSave.saved_mobs` as `SavedTamedPetData::Authored { kind }` (a new,
last-appended enum variant — discriminant-safe), and `chunk_stream::initial_load`
respawns each on world entry and re-attaches the marker. So a placed creature
reappears every load (even if killed in a prior session). Native + web both
persist it (shared `tamed_mobs_to_saved`). Mob names resolve via the safe
`MobType::from_name` (full roster incl. donkey/mule). Regressions:
`commands::builtins::place::places_donkey_as_authored_mob_offset_from_player`,
`save::tamed_mobs_to_saved_extracts_authored_placed_mobs`.

F3 debug overlay shows HH:MM game time.

#### Tools and Crafting Foundation (Step 14)

Tool system in `crafting.rs`: ToolMaterial (Wood/Stone/Iron/Diamond) × ToolType
(Pickaxe/Axe/Sword/Shovel). Each has durability, attack damage, mining speed multiplier.

Weapon damage: Wood Sword 4, Stone 5, Iron 6, Diamond 7. Axes: 7/7/7/9.
Durability: Wood 59, Stone 131, Iron 250, Diamond 1561.

Mining speed multipliers: Wood 2x, Stone 4x, Iron 6x, Diamond 8x (only when correct
tool type matches block). Block hardness values defined per block type.

Crafting recipes (stub): only log→planks implemented. Full 3×3 grid recipes coming
with crafting table UI.

#### Unified Item System (Step 15)

`item.rs` defines the core `Item` enum: `Block(BlockId)` or `Tool(Tool)`. Future
variants: Food, Armour, etc.

`ItemStack` wraps Item + count. Blocks stack to 64, tools stack to 1.

Inventory rewritten to use `ItemStack`. Tools and blocks share the same inventory.

**Starting inventory:**
- **Survival**: empty. Players must mine and craft to acquire items.
- **Creative**: hotbar populated with a starter block set (stone, dirt, grass, oak log, oak planks, cobblestone, sand, sandstone, crafting table) by `chunk_stream::initial_load`. Future change: replace this with a creative item picker so the hotbar isn't pre-spent.

`held_tool` field removed — the selected hotbar slot IS the held item. Attack damage
reads from `inventory.hotbar_attack_damage(slot)`. Tool durability via
`inventory.use_hotbar_tool(slot)`.

Save format: **resolved** — all item types (blocks, tools, materials, armour) are serialised with full data; legacy block-only saves auto-upgrade on load.

### 4.5 Slash Commands

Chat-driven slash commands available during play. Press **T** to open the chat
overlay; **/** opens it pre-filled with `/`. Esc closes without submitting,
Enter submits, ↑/↓ walks the history. While the chat is open, gameplay input is
suspended (no walking, looking, or hotbar input — keystrokes go to egui).

Spec: `docs/foundations/2026-05-07-engine-commands.md`. Module:
`game/engine/src/commands/` (parser, registry, dispatcher) + `chat_ui.rs`
(overlay). Plugin-shaped: registry + parser + UI are game-agnostic. Built-in
commands assume the AxeNStax voxel surface; lifting to other games means
swapping `builtins/` and the `CommandContext` field types.

Built-in surface (v1, single-player only — multiplayer dispatch is Phase 5,
gated behind the Spec 1 + Spec 2 `hosted_server.rs` queue):

| Command | Op | Cheat? | Description |
|---------|:--:|:------:|-------------|
| `/help [cmd]` | — | no | List commands or show details for one |
| `/time get` | Op | no | Show current world time + speed |
| `/time set <day\|noon\|night\|midnight\|N>` | Op | yes | Set world time |
| `/time speed <1..64>` | Op | yes | Set day-length multiplier (1=20min, 4=alpha-fast 5min) |
| `/gamemode <survival\|creative\|adventure\|spectator>` (alias `/gm`, shorthands `s\|c\|a\|sp`) | Op | yes | Set world play mode (world-level; per-`[player]` deferred) |
| `/tp <x> <y> <z>` | Op | yes | Teleport self |
| `/seed` | — | no | Show world seed |
| `/clear` | Op | yes | Empty inventory |
| `/give <item> [count]` | Op | yes | Add item to inventory. The item name may be several words (`oak planks 64`, `satori helmet 2`): the count is only a trailing whole number, and only when the complete words name nothing (pt1124: `Wheat Stage 2` is that block, one of it). A registry name with its namespace gives the same item as the bare name; an economy block (Bounty Board, Tip Jar, Repair Bench, Plot Marker, Market Bell, Auction Block, Bazaar Block) is its item form either way (`genesis:tip_jar` = `tip_jar` = `TipJarItem`). A bag that takes only part of the hand-over keeps what fitted, says how many ("inventory full: gave 1 of 2 × …") and marks the World Integrity Ledger (cheats used and pure survival broken) whenever at least one unit was accepted. Every armour piece of every tier is a name (`<tier>_<slot>`: `satori_helmet`, `iron_boots`; tiers leather, iron, chainmail, diamond, satori, rubber; slots helmet, chestplate, leggings, boots), typed with underscores, spaces or hyphens, in either order, with `helm`, `chest`, `legs` and `boot` as short forms; `<tier> armour` or `armor` (`satori armour`) gives the whole set of that tier, and `satoshi` is accepted as a typing alias for `satori` (never shown). A wrong name answers with the nearest real one ("Did you mean 'satori_helmet'?"), not a count error. Tab completes names, sets, and the next word of a multi-word name. One name table (`give_names.rs`) feeds the resolver, Tab and Trials item names (`ItemKind::from_name`). |
**Removed 2026-11-01 (owner decision): the game has no in-game feedback channel.**
`/bug`, `/idea` and `/mailbox`, the hidden Settings tester unlock (tap the version
line 7 times), the native outbox/worker/status board, the tester-unlock setting
and the Suggestion Box trial (`SendFeedback` objective) are all gone; they are
unknown commands everywhere. The web build lost its channel on 2026-10-01. A
start-up clean-up deletes the files the feature left in the profile directory.
History: `docs/foundations/2026-06-07-lobby-mailbox-feedback.md`.

Cheat semantics: the World Integrity Ledger flag `cheats_used` is set when any
command marked `is_cheat()` succeeds. `/gamemode creative` additionally sets
`ever_creative` and clears `pure_survival` (one-way ledger flags). The dispatch
layer uses out-param markers on `CommandContext` so the commands module stays
free of save-format dependencies; the game loop persists `WorldMeta` after
each command that mutates ledger state.

The `world_time_step` field on `GameState` (default `4` for alpha 5-min day,
`1` for standard 20-min day) replaces the previous `+ 4` tick BRIDGE in
`game_loop.rs`. Commands change it at runtime; the default remains 4 until
pre-release polish flips it to 1.

### 4.6 World Chat

A submitted line that does **not** start with `/` used to be echoed straight
back into the local log and go nowhere — chat and commands ran entirely
client-local, in-process. That dead end is closed: a non-`/` line now becomes
a `ChatSay` packet (Spec 04 §2.3 addendum, v60) instead of a local echo.
`/` lines are unaffected and still dispatch through the local commands
pipeline described above.

`ChatLineKind` (`commands/dispatch.rs`) gains two variants alongside the
existing `Info | Echo | Success | Error | System`:

| Kind | Meaning |
|---|---|
| `Player` | Somebody in the world said something (delivered to this client because the tier/level rule in `docs/foundations/2026-09-05-world-chat.md` §2.3 permitted it). |
| `Room` | Somebody in the attached KithMoot room said something (§4 of the same foundations doc). |

**The T and `/` open gates are unchanged.** Chat is drawn behind the same
overlay as commands and inherits both existing gate conditions —
`GameMode::Playing` and `state.is_commands_enabled` — with no new gate of its
own. A world created with Commands OFF has no chat, which falls out of this
for free rather than needing a separate switch.

**Length**: 256 bytes max. A line that is empty/whitespace-only, over length,
or contains a control character is **rejected, not truncated** — a truncated
sentence is a changed sentence — and produces a `System` line back to the
sender only, naming which rule was broken.

**Rate limit**: 30 lines per minute per player, checked server-side before
any permission evaluation. Going over produces one `System` line to the
sender and then silence until the bucket refills.

**Guardian copy indicator**: whenever a child's chat is being copied to their
guardian (§3.4 of the foundations doc), the HUD shows a **persistent,
non-dismissable indicator** for as long as copying is on. This is not
cosmetic — a child who does not know they are being copied is being
surveilled, not parented.

The indicator shows that copying is enabled. Leaving queues the remaining
lines. Even a relay acknowledgement cannot tell the player whether a guardian
has received or read them (Spec 08 §10.1b).

Native only — the web build has no chat overlay and none of these packet
types (`check.sh`'s forbidden-symbol gate enforces this on the built bundle).

### 9.1 Mob Categories

| Category | Behaviour | Despawn? | Examples |
|---|---|---|---|
| **Passive** | Never attacks. Flees when hurt. | No (persistent once spawned). | Cow, pig, chicken, sheep, rabbit, goat, horse. |
| **Hostile** | Attacks players on sight (or when provoked). | Yes (if > 128 blocks from nearest player). | Brigand, Marauder, Berserker (the human-bandit roster). |
| **Neutral** | Passive until provoked, then hostile. | No (persistent). | Bear, Hyena, untamed Wolf. |
| **Defender** | Guards villages; attacks hostiles, not players. | No (persistent). | Knight (sole village defender). |
| **Ambient** | Decorative. Minimal AI. | Yes (if > 128 blocks from nearest player). | Bee, squid, Nostrich. |
| **Boss** | Scripted combat encounter. | No (persistent). | Future content (TBD). |

The hostile roster is the **human-bandit family** — `Brigand`, `Marauder`,
`Berserker`. There are no Minecraft-flavoured undead/arthropod/slime mobs
(Zombie/Skeleton/Spider/Creeper/Slime/WitherSkeleton) and no Iron Golem;
those were removed entirely from the engine on 2026-05-24 for open-source IP
cleanliness (see `docs/foundations/2026-05-24-fantasy-roster-excision.md`).

### 9.2 Mob AI Architecture

Mob AI uses a **hierarchical state machine** with utility-based state selection:

```
States:
  Idle        -> Wander (after random interval 3-8 seconds)
  Wander      -> Idle (reached destination or timeout)
  Chase       -> Attack (target within attack range)
  Attack      -> Chase (target moved out of range)
  Chase       -> Idle (target lost: > 32 blocks or line-of-sight lost for 5 seconds)
  Flee        -> Wander (distance from threat > 16 blocks or timeout)
  Any         -> Panic (on fire: move erratically, seek water)
```

**State selection** uses a priority system:
1. **Panic** (on fire, highest priority).
2. **Target acquisition** (hostile mobs scan for players within detection range; neutral mobs check if damaged).
3. **Chase/Attack** (if target exists and reachable).
4. **Flee** (passive mobs, when damaged).
5. **Wander/Idle** (default).

**Animal water movement and food lures (0.11.0).** Fish, Squid, Glow Squid
and Sharks swim in three dimensions while in water. Their drift selects wet
destinations and they dive until covered, with no automatic surface flotation.
Sharks swim after underwater prey when hunting and drift between hunts.
Terrestrial animals avoid entering water by choice, including when a species'
own AI overrides the generic wander. Animals knocked or led into water still
float and seek dry land, and players can use a Lead or steer a ridden mount.
Crabs retain their tidal shore habitat. A living player holding Wheat in the
selected hand attracts Sheep and Cows within six blocks; Potato attracts Pigs.
Each animal approaches the nearest matching holder, stops short and turns to
face them. Water, pen boundaries and lack of footing still prevent a step.
Putting the food away or moving out of range ends the lure, and a struck
animal still flees. Showing food takes no item; feeding and breeding retain
their own interaction rules. The same mob phases apply to standalone, hosted
and dedicated worlds using the players' current main-hand item.

**Rabbit hops (0.11.0).** The species dispatcher gives a wandering or fleeing
rabbit its upward impulse only while it is grounded. Fleeing continues to steer
away horizontally at panic speed during each hop. Gravity completes each hop
before the next launch, including when a player keeps following the rabbit.

**Species-specific hit reaction — Bear and Hyena (wired 2026-07-07).** Hitting a Bear
or Hyena (melee or arrow) now provokes it: it enters an `Aggro` state keyed to the
attacking player and beelines that player for the aggro duration, rather than the
nearest player generically (distinguishes it from Hyena's separate `Hunt` chase, which
does target nearest). Melee contact damage back needs no separate wiring — both
species are `MobCategory::Hostile`, and hostile contact damage already applies
unconditionally at melee range regardless of AI sub-state. (Both species' data files
mark them `Hostile`, not `Neutral`, so — as a pre-existing, separately-tracked design
tension — they were already capable of chasing/hitting players on sight via the generic
hostile AI before this fix; this wave's change is specifically "hitting one makes it
beeline *you*," not "it was previously harmless.")

**Bears only fight back (playtest 2026-12-01, owner).** A Bear stays `MobCategory::Hostile`
(the night cap, knights, parrot alarms and the spawn mix are unchanged) but is **neutral**
(`mob_ai::is_neutral`): the generic AI never sends it after a player, and its contact
hits land only on the player it is angry with (`combat::hostiles_in_reach`, keyed by the
body's player slot, on a standalone client, a lent world's local bodies and a joiner's
server body alike). It is angry with (its `Aggro` state, `bear_ai::AGGRO_DURATION_TICKS`
600 = 30 s, refreshed by each hit): **the player who hit it** (melee or a shot), and **a
player within 6 blocks (`species_ai::CUB_GUARD_RADIUS`) of a bear cub within 16 blocks of
it** (a Bear with `breeding::Baby`; no parent link is kept, and a cub picks no fight).
*Nothing makes a bear cub yet, so the cub rule waits on cubs.* A bear whose attacker is
not there (left, died, spawn-protected) is **not** turned on the nearest player: it holds
still for what is left of its 30 s (the Hyena keeps the nearest-player fallback). No AI targets a grave; the tester's "bear
by the grave" was the old generic chase plus a night bear that never left (it now leaves
at dawn, §9.4). The **Polar Bear** is neutral
in the same way (owner, after P2): it carries the same `BearData` hit memory (about 30 s, the
player who hit it), turns on a player near a polar bear cub the same way (none are born
yet), lands its contact hits only on the player it is angry with, and never camps a grave;
it keeps only the hit memory and does not smell or raid crops or chests (that stays the
Bear's), and charges at its own toml speed.

### 9.3 Pathfinding

Pathfinding uses **A\* on the voxel grid** with modifications for the 3D block world:

- **Navigation mesh**: Pre-computed walkability per block. A block is walkable if it is solid on top and has at least 2 blocks of air above it (for standard-height mobs). Climbing mobs (if any future mob has the trait) can ascend vertical surfaces. Swimming mobs navigate water columns.
- **Path update frequency**: Mobs recalculate paths every **10 ticks** (0.5 seconds) when chasing, every **40 ticks** (2 seconds) when wandering.
- **Max path length**: 32 blocks for standard mobs, 64 for boss mobs. If no path is found within this range, the mob gives up and returns to Idle.
- **Jump-capable**: Pathfinding includes 1-block vertical steps. Mobs can jump up 1 block as part of their path.
- **Drop-capable**: Hostile mobs will path over edges (drop down) if the fall is <= 3 blocks (no fall damage). Passive mobs avoid all edges.

**Performance budget**: Maximum **200 pathfinding requests per tick** across all mobs. Excess requests are queued for the next tick. This prevents pathfinding from consuming disproportionate server resources during mob-heavy scenarios.

### 9.4 Spawn Rules

**Natural spawning** occurs in spawn-eligible chunks around each player:

- **Spawn radius**: 24-128 blocks from the player (nothing spawns within 24 blocks).
- **Despawn radius**: Mobs > 128 blocks from the nearest player are despawned (hostile/ambient only).
- **Mob cap**: Maximum mobs per category per player:
  - Hostile: 70
  - Passive: 10
  - Ambient: 15
  - Water: 5

**Spawn conditions**:

| Mob Category | Light Level | Surface | Biome | Block |
|---|---|---|---|---|
| Hostile (surface) | <= 0 (effective) | Solid, opaque | Any (unless biome-specific) | Not on slabs, glass, etc. |
| Hostile (cave) | <= 0 (effective) | Solid, opaque, underground | Any | Standard |
| Passive | Any | Solid, opaque, grass/dirt | Biome-specific | Daylight preferred (initial spawn) |
| Water (fish) | Any | In water, 2+ deep | Ocean, river | Water source blocks |

**Spawn cycle**: Every 400 ticks (20 seconds), the server performs a spawn cycle for each loaded chunk within player range. It selects random positions, checks spawn conditions, and spawns mobs up to the cap.

**Sheep (0.11.0).** Natural sheep are scattered only on exposed Grass blocks. The
column scatter checks the actual topmost non-air block at the sheep's position,
including generated terrain, a reopened world and a returned streamed column.
A leaf canopy, trunk, tall grass, dirt, snow, sand or a built roof above the
ground prevents that sheep spawn. The check is made after the deterministic
species pick, so a rejected sheep roll does not produce another species instead.
Explicit commands, authored Trial mobs and breeding use their existing paths.

**Habitat checks (0.11.0).** Across the thirteen biome tables, all 24 wild
animal types use live terrain. Land animals start on grass, dirt, sand,
gravel, stone, sandstone, limestone or snow, subject to species rules.
Bees and parrots can also start over leaves. Crabs require exposed sand or a sandy bed under up to three water blocks
within three blocks of sea level. Fish, squid, glow squid and sharks require
at least two blocks of actual water and space for their whole body in it.
Rivers exclude sharks. The entire collision box must be clear on land.
Each member of a hyena or nostrich family needs its own spot within one step
of the leader, inside the same biome and streamed column.

**Night wildlife (0.11.0).** Bears and hyenas use the physical ground and
body-clearance rules of the wildlife scatter. Each hyena in a night pack
stands on its own valid ground, within one terrain step of the pack's origin,
and must be in darkness and outside a quiet Place at its own spawn cell.

> **As built (Phase B1 review, 2026-10-06).** The night spawner
> (`spawning::tick_mob_spawning`) caps hostiles at 80 world-wide and counts only
> hostiles in a *present* column (`World::is_column_present_at`: generated or
> restored, not dropped, evicted or never loaded). Each night spawn carries
> `entity::NightSpawn`, and when its column streams out (`ColumnSims::stream_out`,
> on the client and the dedicated server) it is despawned along with the
> column's `Scattered` wildlife. Each spawn cycle also despawns any night spawn
> standing in a column that is not present, because one that walked out of the
> loaded area into a never-loaded column gets no stream-out. Night spawns are
> never saved, so this is the as-built despawn radius: the streaming radius
> plus `UNLOAD_HYSTERESIS`. Every
> other entity in a column that is not present (pets, villagers, hideout
> brigands, whose hideout counts them) is frozen: no physics
> (`entity::tick_entities` zeroes its velocity) and no AI (`mob_ai::tick_mob_ai`)
> until the column streams back in. Before this, such entities fell through the
> missing terrain and were put back at y=80 in a loop, still ticked and
> broadcast, and far hostiles filled the cap.
>
> **Dawn (playtest 2026-12-01, owner: "night mobs leave at dawn").** By day (the
> effective day clock, `brigand::is_night_at` false) every living night spawn leaves
> once its own delay after sunrise has passed: a fixed 0 to 599 ticks from its entity
> id (`spawning::dawn_departures`, `DAWN_STAGGER_TICKS` 600), so they go one by one over
> about 30 s, each with a puff of smoke where it stood (`sim_mobs::SimEvent::Departed`).
> It is a plain despawn: no drops, no kill credit. Stateless, so a bed or `/time`
> that moves the clock sends whoever's time has come. Only `NightSpawn` mobs go:
> hideout brigands, raid and quest spawns carry no marker and stay, and a leashed
> (`tether::Tethered`) or ridden night spawn stays. No night hostile can be named,
> tamed or carry a player's item today (there is no name tag or mob pick-up), so those
> exclusions have nothing to act on yet. `sim_mobs::dawn` runs every tick wherever the
> night spawner runs (`SimSystem::MobSpawning`): a standalone game, a lent world's
> server (the puffs reach the host's screen through the outbox), a dedicated server.
> **Gap:** a joiner sees the mob vanish with no puff (the entity diff carries a bare
> despawn; a puff for joiners needs a wire field).

### 9.5 Loot Tables

Mob drops are defined by **loot tables** — data-driven JSON structures that specify what items a mob drops on death and with what probability.

> **Implementation note (2026-07-11).** The live drop routing is
> `death_drops.rs` — a shared free function (`spawn_drops_for_death`) called
> by the shared `sim_death` pass (D4 slice 4): standalone/offline play and
> every server use the same rescue, despawn and loot rules. It covers the per-species table (`mob::drops_for`), the
> wolf tamed/untamed table, a dead steed's cargo-pack spill, and the
> salt-lick bonus, seeded deterministically on (x, z, world_time). Before
> this, `GameServer::tick` **discarded** `despawn_dead`'s result, so a mob
> killed in the hosted/dedicated-server sim dropped nothing at all.
>
> **Death/rescue contract (D4 slice 4, 2026-10-27).** Eligible Pet Bed rescue
> happens before any real-death drop, kill credit, hideout or raid decrement;
> a deliberate owner cull retains its original eligibility while delivery waits.
> Tame flags and cargo snapshots use generational entity IDs, so colocated wild
> and tamed mobs cannot share flags or packs. Dead victims waiting behind the
> bounded 32-candidate phase cannot heal, breed, produce eggs, move, attack or
> have their attacker replaced by later hits. Save/capture waits for pending
> deaths rather than restoring them alive. Local credit drains at the early
> pre-projectile boundary; client projectile deaths wait until the next tick.
> Owned-server projectile deaths retain their same-tick late sweep. No new
> raid monetary policy or joiner settlement is introduced.
>
> **Phase 2 closed the wire (2026-07-11, protocol v57+v58).** Server-side
> drops now broadcast as `EntityKind::Item` spawns (stack payload in the
> `ItemRef` wire encoding on `EntitySpawn.item_kind/item_id/item_count`),
> with per-tick position updates and exactly-once despawn. A remote client
> folds the diff into a render-only `remote_entities::RemoteItems` table
> (never its ECS — the client sim would re-run pickup/lifetime on the
> ghosts) and renders them via the shared drop-cube mesh. Pickup is
> server-authoritative: `GameServer::tick` runs `tick_item_lifetimes` +
> `tick_item_pickups` over server-simulated, connected, living players; the
> stack lands in `ServerPlayer.inventory` AND rides a per-connection
> `InventoryGrantPacket` (v58) that the client decodes into its local
> inventory (overflow spills at the player's feet — C3a-fix-1, v76: the
> stack lands in `ServerPlayer.inventory` only once the client reports it
> applied the grant, a window event, and what doesn't fit the client is
> reported back, `ItemAction::GrantUnfit`, and spawned by the server as a
> real ground item; Spec 04 §4.2e). Until v61 only stacks
> that survived the `ItemRef` encoding were granted remotely — blocks and
> materials — because tools/plans/armour collapse on the wire (tier-only /
> `Empty`); see the phase-3 note below for what replaced that.
>
> **Superseded by MP-D2a (protocol v68):** each client now has its own
> interest set (`entity_broadcast::ClientInterest`, Spec 04 §4.2c); a late
> joiner's starts empty, so every entity near it enters — with its full
> payload — on its first broadcast, and the separate backfill below is gone.
>
> **Late-joiner backfill (2026-07-12, no wire change).** The server's
> `known_ids` diff set stays global (a spawn broadcasts once), but a client
> whose handshake completes later now gets a one-shot **backfill**: at
> join-accept the server snapshots every already-broadcast entity
> (`hosted_server::backfill_entity_events` — mobs, carts, and items with
> their stack payload) and *prepends* those spawns to that client's next
> StateUpdate. It is merged into the regular packet — never sent separately
> — so each client still receives at most one StateUpdate per tick; an
> entity that dies the same tick nets out (spawn + despawn ride the same
> packet, despawns apply last). Entities born the same tick are excluded
> from the backfill — the regular diff owns them, so nothing arrives twice.
> Client side, `RemoteClient` now **accumulates** entity spawns/updates/
> despawns and block changes across StateUpdates (`pending_entity_*`,
> `pending_block_changes`) instead of the last-write-wins `latest_state`
> those deltas used to ride — a frame hitch that batches two server ticks
> into one poll no longer drops loot spawns/despawns or desyncs blocks.
> (`latest_state` remains last-write-wins for genuine snapshot fields:
> player positions, world_time, reserve.)
>
> **Full-fidelity item wire — phase 3 (2026-09-06, protocol v61).** The
> `(item_kind, item_id)` pair is lossy: it collapses a tool to its bare
> material tier and an armour piece to `Empty`. Both `EntitySpawn` and
> `InventoryGrantPacket` now carry a trailing `full_item: protocol::WireItem`
> — a **bincode-positional, append-only** enum (`None`, `Tool { tool_type,
> material, durability }`, `Armour { slot, material, durability }`) whose u8
> fields map to the gameplay enums by explicit match in both directions
> (`inventory::item_to_wire_full` / `item_from_wire_full`; no `as`-casts, an
> unrecognised byte refuses the item). Both server encode sites populate it —
> the per-tick `diff_entities` item pass **and** `backfill_entity_events` for
> late joiners. Server pickup eligibility (`GameServer::tick`) and
> `build_grant_packets` widened from `Block | Material` to *everything except*
> `Item::Plan`, so a dead steed's half-worn iron pickaxe reaches a remote
> player's inventory as Iron Pickaxe, durability 37. Decode precedence: a
> `full_item` other than `None` **wins** over the pair, and a payload that
> fails validation refuses the grant outright rather than falling back to the
> pair (which for a tool would mint a fabricated full-durability item).
> Validation clamps over-max durability to the kind's cap and refuses zero
> durability; grants are server → client only, so this is defence-in-depth,
> not a trust boundary. Client-side, `RemoteItems` stores the payload and
> `entity_model::item_textures` is now shared by the local and remote drop
> passes, so armour drops render (they previously encoded `Empty` and drew
> nothing). **Plans stay floor-bound by design** — `plan::PlanData` is far too
> heavy for a per-tick broadcast; the append-only enum leaves room to add a
> `Plan` variant later without renumbering. Spec:
> `docs/foundations/2026-07-12-full-fidelity-item-wire.md`. Remaining gap,
> riding the dual-sim rework: kill attribution / bounty / Vow stay
> client-side.

```json
{
    "entity": "genesis:brigand",
    "pools": [
        {
            "rolls": { "min": 0, "max": 2 },
            "entries": [
                { "item": "genesis:coin", "weight": 1 }
            ]
        },
        {
            "rolls": 1,
            "conditions": [{ "type": "killed_by_player" }],
            "entries": [
                { "item": "genesis:iron_ingot", "weight": 1 },
                { "item": "genesis:carrot", "weight": 1 },
                { "item": "genesis:potato", "weight": 1 }
            ],
            "chance": 0.025
        }
    ]
}
```

Loot tables are plugin-extensible. Plugins can add, modify, or replace loot tables for any mob. The `conditions` system supports: `killed_by_player`, `random_chance`, `looting_enchantment` (future), and custom conditions registered by plugins.

**Bone re-sourcing (2026-05-24).** With the fantasy roster removed, the Skeleton no longer exists to drop `Bone`. To keep the `Bone → 3 Bonemeal` fertiliser loop (and Bone Block crafting) reachable, **livestock now drop bones**: Cow, Sheep, and Pig each drop 0–1 `Bone` (~12.5%) on death, alongside their meat/leather/wool. `Bone` and `Bonemeal` are generic items and were kept. See `docs/foundations/2026-05-24-fantasy-roster-excision.md` §3.3.

### 9.6 Data-Driven Mob Definitions

Mob types are defined in data files (TOML or JSON), not hardcoded:

```toml
[mob]
id = "genesis:brigand"
category = "hostile"
health = 20
width = 0.6
height = 1.95
speed = 2.28          # blocks/second
attack_damage = 3     # Easy: 2, Normal: 3, Hard: 4
detection_range = 40  # blocks
attack_range = 1.5    # blocks (melee)
drops = "genesis:loot_tables/brigand.json"
spawn_weight = 100    # relative likelihood in spawn cycle
spawn_group_size = { min = 1, max = 4 }

[mob.ai]
states = ["idle", "wander", "chase", "attack", "panic"]
hostile_to = ["player"]
can_break_doors = false   # true on "hard" difficulty
```

This data-driven approach means:
- Modders can add new mobs by creating definition files and registering them via plugins.
- Balance tweaks do not require code changes.
- Server operators can override mob stats per-server.

### 9.7 Pets & Companions — SHIPPED 2026-07-06 (pets-debt-water wave)

Finishes the deferred "1C pet framework" work from
`docs/foundations/2026-06-22-animals-six-wave-master-plan.md` plus the
per-species deferrals (Cat, Parrot, Donkey/Mule, Crab). Substrate reused, not
rebuilt: `tameable::OwnershipData` + `attempt_tame_generic`, `CompanionData`
(`companion.rs`), `species_ai::dispatch_companions`, the wolf state machine
(`wolf.rs`), and `HorseData` steed persistence (`horse_ai.rs`, §7.6).

**Command states.** `CompanionState::{Follow, Stay, Wander, Perch}` on
`CompanionData` (appended `#[serde(default)]`, default `Follow` — old saves
unchanged). Empty-hand right-click on an owned companion cycles the state with
a toast naming it; non-shoulder species skip `Perch`. `Follow` = current
behaviour, `Stay` = hold position, `Wander` = generic ambient wander, `Perch` =
shoulder-ride (Parrot, see below). The wolf keeps its own state machine —
`wolf::try_toggle_sit` is wired to the same empty-hand-right-click grammar
(same input, different underlying store; `WolfData`/`NostrichData` were **not**
unified into `CompanionData` this wave — migration risk outweighs tidiness,
recorded as future cleanup).

**Friendly-fire protection.** Attack **target selection** itself (melee and the
right-click interaction picker) skips entities owned by the attacker
(`CompanionData`/`WolfData`/`NostrichData` ownership, and kept steeds via
`HorseData.kept_by`) **unless the attacker is sneaking** (an intentional-hit escape
hatch) — the swing retargets to the next-nearest hostile in the cone rather than
cancelling outright (hardened 2026-07-07: previously the exclusion cancelled the
whole swing *after* targeting, so an own pet body-blocking a hostile — e.g.
wolf-assist pushing the wolf in front of the enemy — silently swung at nothing
instead of hitting the enemy behind it). The sweep-attack arc (§6.4) honours the
same filter. A **perched** parrot (see below) is excluded from both selectors
unconditionally, sneaking or not — it's cosmetic while perched, never a valid
melee/interaction target.

**Anti-loss — Pet Bed + Recall Whistle.** A **Pet Bed** block (craft: wool +
planks) rescues a tamed pet on death instead of letting it die: the pet
teleports to the nearest loaded Pet Bed and is restored to full health
("knocked out, crawls home"). Bed search is loaded-chunks only and beds are
communal (no per-bed ownership v1). **This rescue runs in the client-driven
tick (`game_loop.rs`, alongside drops/kill-counter) and does not yet exist for
a hosted multiplayer session** — `server.rs`'s death path has no
death-consequence layer at all today (pre-existing single-player/GameServer
dual-sim debt, not a regression introduced here). A pet that dies in a hosted
multiplayer game is not rescued yet. Rescue is **skipped when the owner
deliberately sneak-culls their own pet** (hardened 2026-07-07): a sneak-hit
landing on the attacker's own pet marks it `DeliberateCull` for a 5-second
window (`CULL_MARK_TTL_TICKS = 100`), and a marked pet's death is not eligible
for Pet Bed rescue during that window — otherwise the friendly-fire
escape hatch above was unusable within range of any bed, since the pet just
revived every time. The mark auto-expires so one accidental non-lethal sneak
tap can't permanently disable rescue for that pet. A hostile's kill on the
same pet is never marked and rescues exactly as before. A **Recall Whistle**
(craft: bone + string) teleports every tamed/kept animal you own —
companions, wolf, nostrich, kept steeds including a cargo-laden donkey — to
you on use, reporting the count; it fires regardless of what's under the
crosshair (no block-target gate) and its landing ring avoids solid cells.
**Excludes any steed a player is currently riding** (hardened 2026-07-07,
split-screen: whistling no longer teleports a mount out from under whoever is
riding it, dragging them across the world via ride-follow — the recall count
and toast already reflect the exclusion).

**Wolf combat-assist.** `WolfAction::AttackTarget` now drives real movement +
melee damage (the wolf paths to the target and hits on contact), and the
trigger is wired end-to-end: a wolf organically enters assist/revenge from
real "owner attacks something" / "owner is attacked" combat events
(`combat.rs`/`block_interact.rs`, feeding the existing pure
`should_pivot_assist`/`should_pivot_revenge` gates), gated so a sitting wolf
(`WolfAiState::Sit`) never self-pivots into a fight. **Give-up-follow
(wired 2026-07-07):** a following wolf gives up at `FOLLOW_GIVE_UP_DISTANCE =
32` blocks from its owner (state → `Idle`, stops chasing across the world),
and resumes following once the owner comes back within `FOLLOW_MAX_DISTANCE =
8` blocks — the asymmetric thresholds are deliberate hysteresis so an owner
hovering near either boundary doesn't flap the wolf between states every
tick.

**Cat.** Tame with fish (1-in-3) or a guaranteed-tame **Cat Treat** (craft: raw
fish + wheat → 2). Tamed cats project a threat-ward aura
(`CAT_WARD_RADIUS = 12.0` blocks): hostiles (Brigand/Marauder/Berserker/Hyena)
veto targets inside the radius and get a flee bias away from the cat.

**Parrot.** Flies (the `Flying` marker, bee pattern) and follows with a Y
component. `CompanionState::Perch` gives a shoulder-ride — position pinned to
the owner's shoulder offset each tick, AI/physics skipped while perched,
dismounts to `Follow` on a hit to its owner, or when the owner **sneaks and
uses an empty main hand**, whatever the crosshair is on (a perched pet never is;
a joiner asks with `SitToggle` and `sneak`, `HostedServer::joiner_perched`).
**A perched pet pushes nobody** (playtest 2026-12-14): it is pinned inside its
owner's space, so `entity::push_player_from_entities` skips it. Before, the push
ran every tick and slid the owner left at 2 blocks a second, through menus and
after a reload, and no click could get the parrot down. The shoulder anchor is
**rotated by the owner's yaw** (body-space offset, hardened 2026-07-07 — it
was previously a fixed world-axis offset, so facing certain directions put the
parrot inside the first-person interaction cone and every swing/right-click
near an animal hit the parrot instead: melee no-op'd, feed/milk/shear/mount
silently misfired). A perched parrot never blocks attack or interaction
targeting at all (see Friendly-fire protection, above) — it's excluded from
both target selectors unconditionally, independent of the yaw fix. Any tamed
parrot squawks (toast + particle burst) when a hostile comes within
`PARROT_ALARM_RADIUS = 16.0` blocks, on a `PARROT_ALARM_COOLDOWN = 200`-tick
(10 s) cooldown. The parrot→Electricity signal bridge stays deferred with the
Aether design.

**Donkey/Mule cargo.** `HorseData.pack: Option<ChestData>` is runtime-only
(`serde(skip)`, frozen HorseData layout); Steed3 persists 27 marker-safe wooden
slots and its explicit keeper, retaining legacy Steed2 full-body readers.
Right-click a kept Donkey/Mule while holding a Chest to equip the pack
(consumes the chest); sneak-right-click with an empty hand on a packed
mount always opens its 27-slot pack, including an empty one. The dialog's
**Remove pack** button is enabled only for an empty pack and rechecks live
emptiness when it executes. Successful removal returns exactly one Chest to
the player's inventory, or spills its genuine overflow as a world item; a
non-empty removal refuses without a refund or loss of cargo. Horse never
carries a pack (speed vs utility niche). A packed donkey rescued by a Pet Bed
keeps its pack. **A donkey/mule that dies away from a Pet Bed now spills its
pack's contents plus one Chest item** (hardened 2026-07-07 — previously the
pack and everything in it were silently destroyed on death unless rescue
happened to fire; a rescued pet still keeps its pack with zero spill, no
double-drop). Death records retain the exact generational entity identity;
each cargo snapshot is consumed once, so two colocated deaths cannot spill
one pack twice or lose the other. Mounting a wild Horse/Donkey/Mule for the first time now also
**removes the `Scattered` tag** the instant it's kept (hardened 2026-07-07 —
previously a kept, possibly packed, steed retained `Scattered` and could be
permanently despawned by ordinary chunk unload before the next save, unlike
every other tame path).

**Joined shared packs (D2c-2, private wire91; acceptance pending).** A signed
player's accepted first mount keeps a wild steed by npub; a guest may ride it
without creating durable keeping. Any genuine keeper permits pack equip/open/
use/removal under the applicable world/plot policy and current reach. Guests
and signed players have equal access to an already-kept pack: this adds no
keeper-only cargo ACL. Existing LegacyLocal seats keep their own-pet behaviour;
a hosted joiner never inherits a numerical local owner's powers, and later
mounts never claim or transfer that keeper automatically.

Each joined pack operation is sequential and unpredicted, with actual named
personal sources and the current live 27-slot cargo in either advertised
inventory mode. During its flight, inventory movement and spending wait while
movement, close/pause and required network controls remain usable. A stale
revision, removal race, lost entity or old body gets an exact zero-effect
terminal and current canonical window/view; ordinary stock races do not
require a disconnect. Private Plans cannot cross a shared pack boundary;
legacy local full-body Plans may still move within its cargo without losing
the body. Host and local clicks mutate current live ECS cargo, never a stale
rendering copy. The Mirror default and parked global Strict recovery remain.

**Mule cross-breeding.** The horse family now breeds on Wheat
(`breeding::breeding_food`). A **plain right-click with Wheat mounts** a
rideable adult Horse/Donkey/Mule as before (wheat is not consumed, no love
mode) — **sneak + right-click with Wheat feeds** it into love mode instead
(hardened 2026-07-07: enabling cross-breeding briefly broke plain wheat-mount
by routing every wheat right-click into the feed branch first; the sneak gate
restores the mount gesture while keeping the feed gesture one sneak away).
Non-horse-family breeding feed (Cow, Pig, Chicken, Sheep, Goat, Rabbit) is
un-gated, as before. A Horse×Donkey in-love adjacent pair is the one
cross-species exception to the same-species pairing rule and produces a
**Mule** with blended `Genetics`. **Mules are sterile** — they never pair,
regardless of partner.

**Salt Lick.** A Salt Lick block (`docs/foundations/2026-05-23-salt.md`)
doubles the natural HP regen rate for livestock (Cow, Sheep, Horse, Pig, Goat)
within 8 blocks (`salt_lick::regen_multiplier_at_pos`). The 2× multiplier was
documented at ship but never actually applied — the regen tick used a flat
`+1.0` and ignored the (tested) multiplier helper; fixed 2026-07-07.

**Crab + Reach Claw.** `MobType::Crab` (appended last, save-order discipline)
spawns passively on sand near sea level (coastal biome). Drops **Crab Claw**
on kill. The **Reach Claw** tool (craft: crab claw + sticks) extends block
place/break ray distance by `REACH_CLAW_BONUS = 2.0` blocks over the base
reach while held — see §2.5 for the current (2026-07-07-hardened) multiplayer
reach-gate rules: the bonus is honoured for the local/hosting player, but a
hosted session's remote players get a flat, client-claim-immune base reach
regardless of what item they claim to hold. No durability drain v1.

**Trials integration.** Taming a companion (Cat, Parrot, or Fox) now fires the
same `ChallengeEvent::TameMob` the wolf-tame path already fired, so it counts
toward Trials (hardened 2026-07-07 — previously only wolf tames were visible
to the challenge system). The Tend track gained two trials this wave: **Mule
Maker** (breed a Mule) and **A Friend in Need** (tame any one of Cat, Parrot,
or Fox). (2026-11-07: both merged into Two of Every Kind and Best Friend as
ways to do them — §8b.)

**Known, not a bug: placeholder meshes.** Cat, Parrot, and Crab all render with
a placeholder mesh (the established cat-uses-wolf-mesh pattern) — dedicated
models are the tester-playtest-boundary work, not shipped this wave.

---

## 10. Chat and Commands

### 10.1 In-Game Chat

**Chat system**:
- Press `T` to open the chat input (or `/` to open with command prefix).
- Chat messages are broadcast to all players within the same world by default.
- Maximum message length: **256 characters**.
- Chat history: last **100 messages** are retained client-side (scrollable).
- Messages are prefixed with the sender's display name: `<PlayerName> message here`.

**Chat formatting**: Messages support a limited markup syntax for colour and style:
- `&1`-`&f` for colours (hex palette, 16 colours).
- `&l` bold, `&o` italic, `&n` underline, `&r` reset.
- Only operators can use formatting codes in regular chat (to prevent abuse). Players can use formatting in signs, books, and named items.

**Chat moderation**:
- Server-side word filter (configurable list, disabled by default).
- Rate limiting: max **3 messages per second** per player. Excess messages are silently dropped and a warning is sent to the sender.
- Mute command: `/mute <player> [duration]`.
- Chat logging: all messages are logged server-side with timestamps for moderation review.

### 10.2 Command System

Commands begin with `/` and are processed server-side.

**Core commands** (built-in):

| Command | Permission Level | Description |
|---|---:|---|
| `/help [command]` | 0 (all) | List commands or show command help. |
| `/msg <player> <message>` | 0 | Private message. |
| `/me <action>` | 0 | Emote / action message. |
| `/gamemode <mode> [player]` | 2 (operator) | Change play mode (`survival\|creative\|adventure\|spectator`). `[player]` targeting deferred — modes are world-level today. |
| `/tp <target> [destination]` | 2 | Teleport player. |
| `/give <player> <item> [count]` | 2 | Give items. |
| `/time set <value>` | 2 | Set world time. |
| `/weather <type> [duration]` | 2 | Set weather. |
| `/kill [target]` | 2 | Kill entity/player. |
| `/ban <player> [reason]` | 3 (admin) | Ban player. |
| `/kick <player> [reason]` | 2 | Kick player. |
| `/op <player>` | 3 | Grant operator status. |
| `/deop <player>` | 3 | Revoke operator status. |
| `/save-all` | 3 | Force world save. |
| `/stop` | 3 | Gracefully shut down the server. |
| `/seed` | 2 | Display world seed. |
| `/difficulty <level>` | 2 | Set difficulty (peaceful, easy, normal, hard). |
| `/spawn` | 0 | Teleport to world spawn (if permitted by server config). |

### 10.3 Permission Levels

| Level | Name | Description |
|---:|---|---|
| 0 | Player | Default. Chat, basic commands. |
| 1 | Moderator | Kick, mute, view reports. |
| 2 | Operator | Game mode, teleport, give, world management. |
| 3 | Admin | Ban, op/deop, server control, plugin management. |
| 4 | Console | Server console only. Full access. Not assignable to players. |

Permissions are stored per-player in the server's player data. The permission system supports **granular permission nodes** in addition to levels. A plugin can register `myplugin.command.foo` and grant it to specific players or groups regardless of their level.

### 10.4 Plugin-Provided Commands

Plugins register commands during initialisation:

```rust
// WASM plugin API (conceptual)
fn register_commands(registrar: &mut CommandRegistrar) {
    registrar.register(
        Command::new("economy")
            .description("View your balance")
            .permission("genesis.economy.balance")
            .handler(handle_economy_command)
    );
}
```

Plugin commands are namespaced: `/economy:balance` (or just `/balance` if no conflict). If two plugins register the same command name, the server logs a warning and the first registration wins. The conflicting command remains accessible via its fully qualified name.

**Tab completion**: Commands support tab completion for arguments. The server sends completion suggestions to the client based on the command's registered argument types (player names, item IDs, coordinates, etc.).

---

## 10b. The Workshop — community visual redesign (Spec 40)

Foundation: `docs/foundations/2026-06-04-the-workshop-community-redesign.md`. Built (local) 2026-06-05; Phases A/B/C/F on `main`. Distribution (open-stash share / official adoption) deferred to the owner.

**What it is.** A blank/void **Workshop world**, entered from the Lobby ("🔧 The Workshop" button → `MenuAction::EnterWorkshop`), where players **redesign assets that already exist** — repaint a flower and *every* flower updates; repaint a cow and *every* cow updates. Purely visual (block ids, mob types, saves, behaviour untouched) ⇒ multiplayer-safe by construction.

**The space.** The Workshop is a real saved world (`WorldMeta.is_workshop`, always creative), generated as a single flat floor at `workshop::WORKSHOP_FLOOR_Y` (= 79, one below the default spawn) with no terrain (`World::generate_workshop_column`). Projects are persistent objects: the `workshop_projects` side-table (`workshop::WorkshopProjects`) rides the world save (`#[serde(default)]`, append-only invariant), so **many parked, half-finished, still-inflated projects survive save/quit**.

**The gesture (design).** Place an asset → **bellows**-inflate to a working size (`WorkshopProject::pump`/`deflate`, scale `inflation_scale`) → edit → **pin** (`pin()` — deflate + commit). Un-pinned = *parked WIP* (persists inflated); pinned = *committed* to the override registry. The lifecycle is `Placed → Inflated(n) → Pinned`.

**Two authoring modes:**
- **Mode A — reskin** (`commit_project_override`): paint the asset's faces (16×16, the block's native texel grid); pinning writes an `AuthoredFaces` into the `OverrideRegistry` (Spec 03 §3.2). Works on blocks AND mobs (mobs are textured exactly like blocks; the same painter reskins both — NOT the player-avatar 64×64 atlas).
- **Mode B — reshape** (`capture_box_as_plan` → `micro_model::from_plan` → `micro_registry`): build the new form (single-block, ≤16³) and capture it into a baked micro-model shape override (reuses #18). Multi-block sculptures + mob reshape (#19) are parked.

**Control surface.** The **16×16 paint-grid editor** (`workshop_painter.rs`) opens with `/ws edit <asset>`: six face grids seeded from the asset's current texture, a 16-colour palette, click/drag to paint, Pin → global reskin (headless-rendered via `--shot-painter`). The **`/ws` command** (`commands/builtins/workshop.rs`: `place` / `edit` / `paint` / `pump` / `deflate` / `pin` / `reshape` / `list` / `reset`) drives the whole loop. Remaining tactile *feel/flavour* — the **bellows-inflate gesture** as a held tool, an **in-world 3D inflated copy**, the **mob mannequin + play toggle** — is the **playtest boundary**.

**Avatar painting on touch, including Fresh Coat.** This is a local first-seat
Workshop gesture. On a fresh touch launch of the bundled Fresh Coat arena, face
the standing mannequin once from the ordinary Workshop spawn. Its position
can fall outside a portrait camera's initial view. Preserve the spawn, kit,
equipped slot, stored camera settings, ordinary Workshops and resumed games.

- The old touch Place sent one press, too short for the Bellows. With Bellows
  selected, its target reads **Pump**. A held finger drives the same aim,
  nearer-block check and 18-tick charge as the mouse. Early release collapses
  the copy. Sneak and Pump keep the existing discard route.
- When the mannequin locks, the shared touch message strip prompts the player
  to select an empty slot until the Bellows are put away. The usual rule is
  any non-Bellows slot. Only a live paint session matching the locked avatar
  offers **Paint** and **Dab** in the Place and Break positions. Inventory,
  movement, look and zoom stay available. A Plan preview, a modal, a handover,
  an ended Trial card or a joined client cannot acquire these controls.
- **Paint** hides Steps and opens the session's modal. **Close**, **Pin**,
  **Undo** and **Redo** stay visible while the colour and tool rows scroll.
  Named dye swatches, recent colours and RGB sliders edit the existing colour.
  Both layers, all six tools, brush size, mirror, grid, arm style and the
  limbs-apart pose use the desktop session. The eyedropper and straight-line
  modifier keep their keyboard bindings. Touch controls here cover the avatar.
  Block sculpting has separate controls.
- A tap on **Dab** survives a lift between frames. Holding it continues a
  stroke on the avatar ray, with a new undo snapshot for each new press.
  Missing the body cannot mine a block. Pump and Dab stay out of gameplay
  packets. A context change drops held fingers. **Close** preserves the
  draft. Undo, Redo and Pin close the panel so the normal frame handler can
  consume each request with the cursor captured again. Opening another draft
  clears stale requests. Only the existing avatar Pin path updates the
  wardrobe, applies the look and fires `SaveSkin`. The event, unlock rules,
  household controls, local storage and multiplayer permissions are unchanged.

Device checks and the focused test names are in
[Fresh Coat on touch](../testing/fresh-coat-touch.md).

**The v2 gesture — blow-up-and-sculpt (Spec 40 evolution, `docs/foundations/2026-06-08-workshop-blow-up-and-sculpt.md`).** The authoring *front-end* was redesigned from `/ws place` + 2D paint-grid into one in-world gesture (the 2D grid + `/ws place` are kept as a power-user/test fallback). The player **places a normal block**, **aims the Bellows at it**, and **holds right-click** to blow it up to a fixed **×4** working size:

- **Cage preview + room-check (Phase 1).** While aiming, a green/red 4×4×4 wireframe cage shows where it will grow — anchored at the block's near-bottom corner, growing up and away from the player (`workshop::blow_up_cage_min`/`_cells`/`_clear`, drawn via the ghost-wireframe path). Green = clear, red = blocked (the blow-up refuses with a toast). The crosshair resolves the exact texel via `raycast::face_texel`.
- **Hold-to-charge fixed ×4 (Phase 2).** A tick-based charge (`workshop::BlowUp`, `BlowUpPhase::{Charging,Locked,Collapsing}`) drives 3 smooth swells (×2/×3/×4) via `blow_up_scale_for_charge`; release before full → collapse to ×1 (only ×1 and ×4 are stable); reach full → **lock**. Sneak+right-click on a locked copy collapses it. ×4 (4 blocks tall) is the floor-reach ceiling — no flying. The balloon renders from its cage corner at the animated scale (`entity_model::build_workshop_inworld_vertices`).
- **In-world dye editing (Phase 3).** A locked ×4 copy carries a **16³ `EditBuffer`** (`workshop.rs`) — each cell is `Option<BlockId>`: `Some(id)` = an occupied coloured microblock (colour = the dye's WALLPAPER block via `MaterialId::paint_block`; 16 dyes), `None` = carved-away. One field is **both colour and occupancy** (the paint-with-blocks model — there is no per-vertex colour). The crosshair selects a cell via `raycast::pick_cell_in_cage` (a DDA into the cage AABB, since the balloon is a render overlay, not world blocks). With a dye in hand: **left-click paints** the aimed cell, **right-click places** a coloured microblock against the aimed face; a **pickaxe/empty hand left-click carves**; the **G key eyedrops** a colour; the **M key cycles symmetry** (off / left-right / all-sides, default all-sides via the 90° XZ rotation — matches the native 3-surface block model). Edits are click-edge (one cell per click) and gated to a `Locked` Block balloon. The balloon renders live from the buffer by baking it through `micro_model::bake_micro_model` (greedy-merged, `block_id`-textured) scaled ×4 to the cage corner — so paint and sculpt are visible. The WIP buffer is transient (`#[serde(skip)]`; persists on pin only). **Playtest boundary (the tester):** the paint *feel*, the ¼-block aim comfort, the tiled-wallpaper look of an edited balloon, and the symmetry default.
- **Pin bake (Phase 4).** The player presses **P** (or `/ws pin` on a locked, edited balloon) to commit the working copy as a global appearance override; every placed instance of that block type immediately wears it. The balloon then collapses ×4→×1 (reusing the Phase-2 collapse animation). Pin output path depends on whether the buffer was shape-changed (`EditBuffer::shape_changed`):
  - **Pure-paint** (no cells added/removed): `EditBuffer::to_authored_faces` collapses the 16³ colour buffer down to the block's 3 native surfaces and writes an `AuthoredFaces` entry via `override_registry`. The greedy mesher and texture array continue as normal.
  - **Shape-changed** (any place or carve): `EditBuffer::to_micro_model` bakes a coloured micro-model that is registered in `world.micro_registry`. The chunk mesher now handles registered micro-models for **solid** blocks: the greedy pass detects the micro-registration and skips that block's faces, instead emitting a per-instance micro-model draw (plus a far-LOD billboard) — completing the previously-deferred solid-block micro hook. Transparent/fluid blocks are unaffected.
  - **Re-pin / last-pin-wins:** re-pinning a block replaces its design cleanly (paint dedups texture-array layers via `rebuild_layers`; shape calls `Renderer::clear_micro_geo` before `sync_micro_models` so the new shell actually uploads — `sync_micro_models` skips already-uploaded ids). If a block is pinned as a shape after a paint (or vice-versa), the shape path wins visually (the mesher routes any micro-registered block to the shell and ignores its texture override); the earlier kind goes dormant. An all-carved (empty) shape pin is refused so a block can't be made invisible.
  - **Visual-only / multiplayer-safe:** block ids, world saves, and game behaviour are untouched by both paths. See `docs/foundations/2026-06-08-workshop-blow-up-and-sculpt.md`.

- **Phase 5 — the wardrobe (many designs per block).** Phase 4 pin-bake landed a single-slot override (re-pin = last-wins). Phase 5 promotes each slot to a **per-key `DesignLibrary`** (`designs: Vec<NamedDesign>` + `active: Option<DesignId>`) so a block can carry multiple named looks:

  - **Pin APPENDS** — pinning a new design (paint or shape) appends a `NamedDesign` into the library and immediately sets it active (wears it). It never silently overwrites an earlier design. Library cap is **16 per key**; if full, the **oldest non-active** entry is evicted (with a toast) to make room. The active design is never evicted.
  - **Adopt slots inactive** — adopting another player's design appends it into the library in an *inactive* state; it does not silently replace what you are wearing. Adoption is also bounded at 16 (same eviction rule).
  - **Render reads the active design** — the greedy mesher / texture-array path reads the active `DesignLibrary` entry for each key; stock appearance is used when `active = None` (use-original). `apply_active_designs` rebuilds the block texture array (`Renderer::rebuild_block_textures`) and/or re-syncs `micro_registry` (shape) live across all loaded chunks when the selection changes.
  - **The Wardrobe egui panel** — **K** key (Workshop-only) or `/ws gallery` opens a per-block design browser; actions: **set-active** (wear this), **rename** (label a design), **delete** (remove non-active entry), **use-original** (set `active = None`, revert to stock).
  - **v1→v2 blob migration** — the `OverrideSet` blob gains a **version byte 2** (`to_blob_bytes` writes v2). `from_blob_bytes` version-branches: v1 blobs (previously omitted shape data) are decoded as `OverrideSetV1` via a private `migrate_v1` helper that promotes them to the library layout; v2 is decoded direct; v>2 is rejected with an error (forward-compat: an old client sees an unknown version and refuses cleanly rather than misparsing). **Shape designs now ride the v2 blob** — this supersedes the earlier "coloured-micro-model sharing wire format deferred" note in `docs/foundations/2026-06-08-workshop-blow-up-and-sculpt.md §Out of scope`; that deferral is resolved. `world.dat` carries no `OverrideSet` so no world-save migration is needed. Official catalogue blobs live-published before v2 must be re-baked by the owner (`tools/bake-beacon.js`); the alpha PWA auto-updates so old live blobs are a one-time owner re-bake.

- **Persistence — the wardrobe survives reload (Spec 40 follow-up).** Phases 4/5 authored a wardrobe that lived only in memory (lost on world reload — a known gap). It now persists:
  - **Per-player-global by default.** A player's wardrobe (the `OverrideSet` of per-block `DesignLibrary`s + active selections) is **global** — it follows them into every world. Storage seam: `wardrobe_store`. On **WASM/PWA** it rides the **private Stash** (NIP-44 encrypted-to-self) as a player-scoped, cross-world singleton blob (`kind:"wardrobe"/name:"designs"`, mirroring the cosmetic skin) via `cloud.js`. On **native** it rides a local `profile/wardrobe.blob`. Wire format is the existing version-prefixed v2 `OverrideSet` blob (`to_blob_bytes`/`from_blob_bytes`) — no new format.
  - **Per-world override.** A world MAY carry its own override wardrobe on `WorldMeta.world_override` (a trailing `#[serde(default)] Option<Vec<u8>>` — an `OverrideSet` blob) that **supersedes** the player-global *for that world only* (e.g. a creator pinning a fixed look). Absent (the default) ⇒ the player-global is used. Append-only / `#[serde(default)]` ⇒ old `world_meta.json` loads clean.
  - **Load order (single apply point, `GameState::reapply_overrides` via `chunk_stream::initial_load`).** Render view = `official_overrides::resolve_render_set(official, player_wardrobe, world_override, remember)`: official catalogue **beneath** → the **player-global** wardrobe → the **per-world override** supersedes. On native the player-global loads synchronously on world enter; on WASM it loads asynchronously from the Stash (a `wardrobe_load_slot` drained by the main loop), with a `wardrobe_user_acted` guard so a late load can't clobber a same-session edit.
  - **Remember-last setting.** A Wardrobe-panel checkbox "Remember my designs when I enter a world" (default **on**). When **off** ("Start at standard"), `resolve_render_set` drops the personal + per-world layers (stock + official only) — but the saved wardrobe is **not erased** (toggling back restores it). Persisted per-pubkey (localStorage on WASM, a `profile/` file on native).
  - **Save triggers.** Authoring (pin, Wardrobe-panel set-active/rename/delete/use-original, adopt) sets a dirty flag; a debounced flush (`WARDROBE_SAVE_DEBOUNCE_TICKS`) batches rapid edits, and world exit (`PAUSE_SAVE`/`PAUSE_SAVE_QUIT`) flushes immediately. Best-effort (native profile file; WASM Stash, which no-ops cheaply when no capable signer is present).
  - **Architecture.** `World.player_wardrobe` is the authored set (saved); `World.override_registry` is the **derived** render view the renderer reads. All authoring mutates `player_wardrobe` then `reapply_overrides` rebuilds the render view. Authoring is Workshop-only; play worlds are render-only. Visual-only / multiplayer-safe is unchanged (block ids, gameplay, world block data untouched).

**Render apply.** Pinning a reskin/reshape (or `/ws revert`) raises `CommandResult::ApplyWorkshopOverrides` / `ApplyWorkshopReshape`; the game loop rebuilds the block texture array (`Renderer::rebuild_block_textures`) and/or registers the micro-model, then re-meshes loaded chunks so block faces/shapes update live. Entity (mob) faces resolve per-build — no re-mesh.

**Sharing + adoption (Spec 40 Phases D/E, on `@forgesworn/beacon`).** A pinned reskin produces an `OverrideSet` (serde + `content_hash` + `author_npub` + derivation chain) that a player can adopt from a followed creator or the official catalogue (publishing was removed in S0):

- **Publish — removed (S0, 2026-11).** `/ws publish`, `CommandResult::PublishOverrideSet`, its game-loop arm, `World::beacon_publish_pending` and the `beacon_publish` extern are deleted: the path was unreachable in the shipped web build and was the only code that would write a player's key into a public post. The `workshop-publish` Trial went with it (nothing could fire its `WorkshopPublish` event; the enum variant stays so an old scenario file still parses). `tools/smoke/forbidden-symbol.mjs` lists `axenstax_openstash_publish`. An `OverrideSet` blob is still the format of the baked official catalogue.
- **Discover + adopt** — `/ws follow|unfollow|following <npub>`, `/ws browse [npub]`, `/ws adopt <n>`. Follow set is NIP-51; browse lists `override-set` items across followed creators (item-capped, attributed by **npub**); adopt fetches the blob → `apply_adopted_override_bytes` (version-checked + a **texture-array layer guard** that rejects an over-cap set *before* mutating the registry, so a huge shared blob can't crash the renderer) → `merge_adopted` (whole-set, **last-adopted-wins** per asset key, appends exactly one derivation link for attribution) → live re-texture + re-mesh. Adopted designs slot into the wardrobe **inactive** (Phase 5). Per-asset on/off + a conflict-picker are deferred (Spec 40 Open Q #2).
- **Official catalogue** — an owner-curated bundle baked at build time (`tools/bake-beacon.js` → `official_overrides.json`, bounded + sha256-verified) and embedded via `include_str!`, applied **beneath** personal overrides at world entry (`apply_official_beneath` — personal wins per key; official is a base layer, no provenance bleed). Ships **empty** ⇒ byte-identical to a stock game until the owner bakes the real official npub's content. Offline on both platforms (data, not live Beacon).

The transport is **`@forgesworn/beacon`** (the SDK owns manifest build/parse/**schnorr-verify**); the engine keeps only thin byte-marshalling externs to `window.AxeBeacon`. Author attribution renders **npub** (NIP-19); hex stays internal (decoded at the input boundary, encoded at the display boundary). The live publish→adopt round-trip + the real official npub are owner-verified (no relay/Blossom on the build host). Full design: `docs/foundations/2026-06-04-the-workshop-community-redesign.md` (Phases D/E) + `<workspace>/forgesworn/beacon/CONSUMING.md`.

---

## 11. Particle and Sound Systems

### 11.1 Particle System Overview

Particles are **client-side visual effects** with server-triggered events. The server tells clients "emit particles at position X with type Y," and the client handles rendering.

**Particle event types**:

| Event | Trigger | Particle Description |
|---|---|---|
| Block break | Block destroyed | 8-16 fragments of the block's texture, scattered with physics. |
| Block place | Block placed | Subtle puff at placement position. |
| Footstep | Player/mob walks | Small dust puffs at feet. Surface-dependent (snow particles on snow, etc.). |
| Critical hit | Melee critical | Star-burst particles around target. |
| Enchantment glint | Future: enchanted item | Sparkle particles spiralling toward the item. |
| Flame | Fire, lava, torches | Animated flame sprites. |
| Smoke | Fire, furnace, torch | Upward-drifting dark particles. |
| Water splash | Entity enters water | Radial splash particles + ripple. |
| Explosion | Blasting Keg (Spec 49) | Large expanding sphere of smoke and debris. **Deferred** — no particle framework yet; Spec 49 ships the boom sound + crater, particles follow when the framework lands. |
| Portal | Nether portal equiv | Purple drifting particles near portal blocks. |
| Rain / snow | Weather | Falling particle sprites across the visible sky. |
| Redstone | Signal wire active | Small red particles above active wire. |
| Heart | Animal breeding | Floating heart sprites above mobs. |
| XP orb | XP collection | Green-yellow glow orbs that travel toward the player. |

### 11.2 Particle Rendering Architecture

**Hybrid CPU/GPU approach**:

- **Simple particles** (dust, smoke, flame): Rendered as **GPU-instanced billboarded quads**. The CPU updates a position/velocity buffer each frame; the GPU renders thousands of sprites in a single draw call. This is the default path and handles the vast majority of particles.
- **Complex particles** (block fragments with per-fragment textures): Rendered as **small meshes** (2-4 triangle quads per fragment) with the block's texture. CPU-managed but batched by texture atlas page.
- **Weather particles** share the world-space billboard pool. Rain checks live shelter for each drop and each local eye. With particles Off, exposed eyes get a clipped screen-space fallback. Reduce motion keeps the overcast tint and shelter cue and gives exposed eyes a still Rain label at every detail level (Spec 03 §6.4 and §9.4a).

**Particle budget.** Full allows 2,048 particles and Reduced allows 512 with half the ambient emission rate. The pool drops new arrivals while full. Off clears it.

**LOD (Level of Detail)**: Particles beyond **32 blocks** from the camera are simplified (reduced count, no physics simulation, simple fade-out). Particles beyond **64 blocks** are not rendered at all.

### 11.3 Sound system

The client chooses sounds locally from gameplay events, weather, visible
entities and nearby blocks. It sends no listening information to a server.
The [catalogue](../../tools/sites/game/static/audio/v1/manifest.json)
lists both encodes of each recording, including provenance and changes.

- Six footstep families each have three takes. Blocks use different impacts
  for striking, breaking and placing. Longer mining actions strike every
  six ticks, with the break taking precedence on the last tick.
- Jump, landing, water entry, ladder rungs, rope travel and release,
  take-off, mounting and dismounting use actual movement or a change of
  state. Nearby remote walkers and swings follow the existing pose flags
  and displacement. One nearby action per snapshot limits crowd noise.
  A seated avatar has no footsteps of its own.
- The material of a craft result, tool or block affects its contact sound.
  Inventory moves, food, switches, storage, fishing, animal care, combat,
  carts and machine operations share these textures. A refused operation
  normally stays quiet. A worn tool can warn before its final snap.
  The first Satori uses Quartz Bloom. Later pickups use a short chime.
- The local Trials island selects its music on the first playable frame,
  even if the first simulation tick has yet to start the island visit.
- Trial and race cues mark starts, progress, setbacks, time warnings and
  finishes. A death cue alone does not end a run. A new personal best
  uses a brighter ending. Quest hand-ins, builds, raids and explicit saves
  use short confirmations. Nearby player-count changes and accepted chat
  lines have separate rate limits. The UI plays at most one focus or
  confirmation cue per frame, with a 75 ms guard against rapid repeats.
- The living world keeps its light, weather and bloom rules for birds
  and insects. Every 350 ms each listener contributes a share of the
  local forest, wind, water, heat and cave mix. The thirteen biomes
  determine canopy and wind levels. Exposed coastal water near sea level
  uses surf, inland water uses a stream and a submerged ear hears only
  the underwater layer of this mix. Lit fires, lava and burning furnaces
  share one ember layer, weighted by distance to the strongest source.
- All 31 mob types, including people and the Blimp, have individual
  profiles. The client samples nearby live bodies in its own simulation
  or the joined world's mirror at most once per 85 ms. At most one
  movement or call plays per sample. Individual rests and at least
  three seconds between calls leave room for player actions. Feet, wings,
  paws, hooves and water movement follow body travel. Quiet species use
  motion in place of an invented voice. A resting mount adds no gait.
  These decisions affect neither the world clock nor simulation randomness.

### 11.4 Device controls

Master volume is squared before mixing. Mute overrides it. Music, sound
effects and ambience are independent linear multipliers. Thunder has a
further slider. Gains default to full and mute to off. These preferences
live in GraphicsSettings, outside world saves. They persist across presets.
Lightweight (0) uses local synthesis alone. Standard (1, default) and
Ultra (2) use Ogg Vorbis at quality 3 and 7 respectively. Missing or invalid
quality preferences select Standard. Settings and Trial Pause expose
the mix and credits. Captions remain independent of volume.

### 11.5 Playback and delivery

Native desktop and Android builds embed both tiers. A background decoder
prepares short cues and decodes beds on demand. The current tier retains
shared signed 16-bit samples. Rodio sinks handle gain, speed and lifetime.
At most 20 one-shots play, with room reserved for priority cues. With no
output device the client continues silently.

Browsers share one gesture-unlocked AudioContext. A suspended context
drops events. The initial game cache excludes optional recordings.
Standard and Ultra check a separate manifest at startup.
The client uses the same origin under /static/audio/v1/. It checks file
length and SHA-256 before decoding. Playback can warm short effects after
entering play. Data saver suppresses this extra work. At most two decodes
run together. Standard retains up to 64 MiB of decoded samples and Ultra
128 MiB. Limits are 24 one-shots and ten continuing or fading voices.
The pack uses stereo panning, short cave reflections and compression.

The full web Settings panel can save the selected tier for offline use,
report progress, cancel, retry or clear both audio caches. The downloader
allows 8 MiB for saves when the browser supplies a quota estimate. It
checks reusable files and installs the new manifest after verifying all
assets. Failed or evicted recordings never block a gameplay action.

### 11.6 Sound event timing

A Strict multiplayer drop reservation gives a quiet rustle and the caption
“Drop queued”. The host can still refuse the action. Only the player using
a tool receives its wear or break caption and warning. In split-screen play
the warning appears in that player's viewport.

On a cache miss the existing tone and noise recipes play immediately where
available. A missing animal call or score has no substitute. If a creature
call is still loading, the client can check one caller again at intervals
of at least 200 ms for up to two seconds. Each check requires the same live
creature and species in range, with current motion where required, and
uses its current direction and distance. Only the first observation can
show a caption. Strides are never retried. Decoding alone never triggers
a sound. World sources use the nearest
local listener's camera for stereo direction and distance gain. The usual
range is 18 blocks, with 52 for a blast. Per-seat actions share headroom.

Stride follows actual travel, typically 1.68 blocks between contacts,
0.86 for quiet movement and 1.35 in water. A seat blocked by a wall,
flying or riding cannot generate walking steps. Teleports clear stride.
A travelling cart marks each 2.25 blocks. Captions describe an onset or
surface change without repeating on each step. Each seat has a single
event line with priority for damage and Trials. Thunder takes precedence.

**Rain and shelter.** During local play, `GameState::present_ambience` reads the
existing weather window, including weather received from a host. The Workshop
stays dry. Shelter changes only local presentation. Every local eye uses the
same vertical cover test as the falling drops (Spec 03 §6.4), even with
particles Off or sound muted.

An exposed eye hears a low wash of rain. Under a roof the bright spray gives
way to quieter, lower taps. Roof patter is strongest within eight blocks of
the eye and falls linearly to silence at 24 blocks below the highest cover.
Submerged eyes contribute silence. Each local seat contributes an equal
share to one device mix, with at most two rain loops on the device. Gains ease
towards their targets with a 160 ms time constant, including when rain ends.
The HUD gives each seat its own short shelter cue.

`audio/ambience.rs` synthesises each fallback rain loop once on first audible use, with filtered
noise, damped taps and a 100 ms equal-power overlap at the join. The 5.3 s
and 6.2 s loops total 184,000 mono samples. Master volume and mute apply live.
Thunder keeps its own slider, delay and distance gain. A muted, unavailable
or suspended output starts no loop and queues nothing. Pause, focus loss,
Android suspension and leaving play stop the loops. Weather rules, network
packets and saved worlds are unchanged.

**Water wheel.** The local listener uses the same `WATER_WHEEL_TURNING`
block as the turning face and hover text, including changes from a host.
The wheel has eight paddles. In the 6.8 s loop each has a slightly different
timing, pitch and load. One board taps twice. Short damped timber resonances
lead into a filtered splash, then silence. The 108,800 mono samples are made
once on first audible use. The loop shares the rain player's volume, mute,
browser unlock and stop rules. The existing face and hover text work in silence.

Every quarter second of presentation time `audio/wheel.rs` looks for the
nearest wheel to any local eye, within 28 blocks in three dimensions.
It checks only held, live sections and skips voxel scans when the section's
runtime count of turning faces is zero. The count follows writes and chunk
decoding. It adds no saved or transmitted data. The chosen cell is checked
every frame so a stall, break or unload silences it immediately. One shared
mono voice covers all wheels and seats. Its gain is full within three blocks
and follows a smoothstep to silence at 28, easing over 80 ms while in range.
No line of sight is needed. Returning along the railway, a player can hear
the paddles through the trees.

For listening review, set `AXENSTAX_WHEEL_DIR` to a private output directory
and run the ignored library test `write_wheel_preview`. It writes one turn at
full master volume to `wheel.wav`.

**Sound captions.** A device preference in Settings, also available in
Trial Pause, defaults to off (Spec 03 §9.4a). Captions use the sources
before master volume, mute and the Thunder slider. A silent device with
captions on still runs the same bounded wheel probe. It starts no audio
loop. With sound and captions off the same probe can still drive the
stock wheel face (Spec 03 §3.4). If none of the three cues is active it
skips the probe. The turning block remains the authority's power decision.

- Each seat reads its own rain target before the shared mix and fade.
  “Rain falls” changes to “Rain taps above” under audible cover. Submerged
  eyes and eyes 24 blocks or more below the highest cover get no rain line.
- “Wheel clacks” follows only the active wheel voice. A seat must itself be
  within 28 blocks of the selected live face. A second wheel elsewhere
  gets no independent cue. The caption gives no direction, coordinates,
  stock or production state.
- The two loop cues last at most 2.6 seconds from onset or change. They
  combine into one short line when simultaneous and clear on silence or
  loss of the source. A sustained sound does not keep repeating the words.
- “Thunder rolls” takes priority for two seconds from the delayed rumble,
  never from a weather roll or a flash. As with the speakers, all local
  seats share the delay based on the first eye. A joined client still
  presents its own strikes. No strike or caption event travels on the wire.
- Timers use presentation time. Pause, focus loss, suspension, handover
  and leaving play clear the captions. Returning to play can announce a
  live loop again. No caption history enters the world or a profile.

Check with sound muted on a short landscape phone and a 4:3 tablet. At
Millrace Crossing, start the wheel, approach it, stall it and restart it.
Compare the two sides of the bothy roof in rain. On split screen keep one
seat by the mill and the other outside hearing range. In a storm check
the delay after the flash. Open Steps or a menu while a line is visible.
The ignored `game_harness_sound_captions_in_silence_and_after_focus_changes`
also exercises the real tick queue, silent listener and HUD priorities.

### 11.7 Music

Lintel plays in the lobby. First Light accompanies exploration,
High Pass covers the island and active Trials, and Depths plays under
deep cover. The device chooses one theme, easing down the previous
theme and quietening music during a hurt flash. The lobby can repeat
three times before a rest. World music plays a single phrase, followed
by silence. The phrase cycles last 90, 113, 83 and 129 seconds respectively.
Loading and pause fade out the mix. Focus loss and suspension stop the
pack immediately. No score is required to start a world.

### 11.8 Discoverability polish — UX polish sweep (2026-07-07)

On top of the particle categories in §11.1, twelve previously silent-or-weak
action beats now carry concrete particle/toast feedback: baby-born on
breeding success (green poof + "A baby &lt;mob&gt; was born!" toast — the
only one of the twelve that was 100% silent before), bonemeal green sparkle
(hand and dispenser paths), tame-success poofs (Cat/Parrot/Fox/Wolf/Nostrich),
breeding love-mode feed puff, seed-plant poof, blueprint-capture burst, Recall
Whistle puff per recalled pet, mob-kill smoke, furnace smelt-complete smoke,
and milk/shear puffs. All additive, no new mechanics; audio cues for the same
beats are deferred (§11.3).

The same sweep rewrote the free-play `H` help panel (previously near-empty)
into a controls cheat-sheet (since rebuilt from the shared controls table —
see §11.10), and added a session-only (not persisted to save)
first-encounter hint system: the first successful tame of any species teaches
the pet-command gesture in the same toast that confirms the tame (see §9.7),
and a one-time hint fires on each of a player's first Recall Whistle, Reach
Claw, and Cat Treat craft. The recipe book (§4.6) gained a one-line "what it
does" `usage` field on 7 non-obvious cards: Reach Claw, Cat Treat, Recall
Whistle, Salt Lick, Bone Meal, Lead, Shears.

### 11.9 Longer-term design targets

The original audio design below describes the intended destination. See §11.3–11.7 for the implemented sounds, timing and controls.

#### Sound categories and volume sliders

Sound design is critical for game feel. Every interaction must have audio feedback.

**Sound categories**:

| Category | Examples | Volume Control |
|---|---|---|
| Master | Everything | Global volume. |
| Music | Background music, biome themes | Separate slider. |
| Blocks | Breaking, placing, stepping on | Separate slider. |
| Hostile | Brigand shouts, weapon clangs | Separate slider. |
| Friendly | Cow moo, chicken cluck | Separate slider. |
| Players | Footsteps, damage grunts | Separate slider. |
| Ambient | Wind, cave drips, underwater hum | Separate slider. |
| Weather | Rain, thunder | Separate slider planned. Thunder already has its own slider. Rain follows ambience, master volume and mute. |
| UI | Button clicks, inventory sounds | Separate slider. |

#### Positional audio

All in-world sounds are **3D positional** (except music and UI):

- Sounds attenuate with distance using an **inverse distance model** with rolloff.
- Full volume within **1 block** of the source.
- Linear falloff to silence at **16 blocks** (default; configurable per sound).
- Stereo panning based on the listener's (camera's) orientation relative to the source.
- Vertical attenuation: sounds above or below the player attenuate slightly faster (1.2x multiplier) to account for the fact that vertical distance in voxel worlds often means "through solid blocks." This is a subtle improvement over Minecraft, which does not account for obstruction.

**Sound obstruction** (enhancement over Minecraft): If a direct line between the listener and the sound source passes through more than **3 solid blocks**, the sound is muffled (low-pass filter + 50% volume reduction). This makes caves sound like caves and rewards building enclosed spaces.

#### Audio abstraction and format

Axe'n'Stax targets both web (WASM + WebGPU) and native (desktop) from a single codebase (see ADR-002).

**Audio abstraction layer**:

| Platform | Audio Backend | Notes |
|---|---|---|
| Web (WASM) | Web Audio API | Browser-native. Supports 3D positional audio via `PannerNode`. Limited to formats supported by the browser (typically OGG Vorbis, MP3, WAV). Web Audio API handles mixing and effects natively. |
| Native (Desktop) | `cpal` + `rodio` (Rust crates) | Low-level audio output via `cpal`. `rodio` provides decoding and mixing. Supports OGG Vorbis, WAV, FLAC. |

**Unified audio interface** (Rust trait):

```rust
trait AudioEngine {
    fn play_sound(&self, sound_id: SoundId, position: Vec3, volume: f32, pitch: f32);
    fn play_music(&self, track_id: MusicId, fade_in: f32);
    fn stop_music(&self, fade_out: f32);
    fn set_listener(&self, position: Vec3, forward: Vec3, up: Vec3);
    fn set_category_volume(&self, category: SoundCategory, volume: f32);
}
```

The `AudioEngine` trait is implemented separately for Web Audio API (via `wasm-bindgen` bindings) and native (`rodio`). Game code calls the trait interface and is platform-agnostic.

**Audio format**: All sound assets ship as **OGG Vorbis** (good compression, wide support, royalty-free). The asset pipeline can accept WAV inputs and transcode to OGG during build.

#### Key sound events

Sound responsiveness is as important as visual responsiveness. These sounds must play **within 1 frame** of their trigger:

| Event | Sound | Timing Requirement |
|---|---|---|
| Block break | Material-specific break sound | Immediate on break completion. |
| Block place | Material-specific place sound | Immediate on placement. |
| Footstep | Surface-dependent step sound | Every 0.45 seconds while walking, 0.35 while sprinting. |
| Jump | Soft "hup" + surface sound | On jump initiation. |
| Landing | Impact thud (scaled by fall distance) | On ground contact. |
| Damage taken | Hurt grunt + damage type sound | On HP reduction. |
| Item pickup | "Pop" sound | On item collection. |
| Menu click | Click sound | On UI interaction. |
| Door open/close | Wooden/iron door sound | On state change. |
| Chest open/close | Creak sound | On interaction. |
| Eat food | Crunching (4 bites over 1.6 seconds) | During consumption animation. |
| Explosion | Boom + debris | On detonation. **Implemented Spec 49** (the blast cue has a low boom and debris fallback). |
| Ambient cave | Random cave sounds (every 5-15 minutes) | Low volume, slightly eerie. Not too scary (Genesis is 12). |

#### Music system

- **Background music** plays intermittently: a track plays, then silence for 5-15 minutes (randomised), then another track.
- Music selection is **biome-aware**: different track pools for overworld, caves (below Y=50), and any future AxeNStax-native alternate dimensions when they ship.
- Music cross-fades over 3 seconds when transitioning between biomes.
- Music pauses (not stops) when the game is paused (single-player) or the inventory is open.
- Music volume defaults to **50%** of master volume. Many players play with music off, so this must be easily togglable.

### 11.10 Controls card and the H help sheet (built 2026-10-05, W2)

`game/engine/src/controls.rs` is the **single source of truth** for what the keys do. The keyboard and mouse, touch and pad tables use rows `{keys, action, source, native_only}`. Each row cites the binding it documents. Tests exercise the keyboard with a real `InputState` and the native controller handlers with a virtual device. Three surfaces read these tables.

- **First-spawn controls card** — shown once per device when the first world finishes loading (`GraphicsSettings::controls_card_seen`, persisted like `has_seen_license_onboarding`, so it survives a web reload). A player-0 modal (`GameState.controls_card_open`): frees the cursor, freezes movement, closes with "Got it", Enter or Esc, then re-captures the cursor.
- **Pause menu "Controls" button** (normal and Trial pause menus) — reopens the same card any time.
- **Pause → Settings** includes Reduce motion, Sound captions, Large guide text and, on touch, Left-handed controls. These are the only options in Trial Settings. Leaving the panel returns to Pause. The Trial still controls the difficulty, Save and Creative restrictions (Spec 03 §9.4a).
- **Free-play H help sheet** — built from the same tables (`controls::help_sheet_text`), replacing the hand-written cheat-sheet.

**Platform.** A touch device uses the touch table (`touch_input::is_touch_device()`, from `navigator.maxTouchPoints` on the web and always true on Android). For other devices, the Controls card shows pad bindings if player one used a pad to enter the world and it is still connected. The default is keyboard and mouse. H continues to show the keyboard guide on desktop. On the pad card the Survival field guide starts expanded below the bindings. D-pad up and down scroll, A and B dismiss. The card takes its own seat's input and blocks joining, so a dismissal cannot seat another player or toggle inventory. A keyboard player alone may also dismiss the card with the unassigned first pad.

**Reading.** Large guide text uses the same preference in Controls, the Survival field guide and Steps. The Controls card owns Page Up and Page Down while open. A key assigned elsewhere remains available during play. The header and Got it button stay in view.

**Steps in play.** Handle the Help binding, Steps button and the first seat's pad once per rendered frame, including frames without a simulation tick. The panel lets play and any Trial timer continue. Hide it behind inventory, notices that block play, other modal panels, the Director and the island doorway. The clock, objective and map give way while Steps shows its own live progress. On every input path, touch included, the opening Trial introduction sits at the top of Steps while they are open; the first Steps to close ends it, so it never returns as a card over play. Changing worlds clears it.

- On touch the player scrolls the instructions between the controls and dismisses with Hide or Back. Editor shortcuts stay outside the scrolling text.
- On desktop, H (as bound) opens the keyboard sheet. D-pad left opens the pad sheet. Either toggles Steps. Page Down or D-pad right advances a page and wraps to the first. Page Up moves back. A rebound Page Down leaves F2 available to advance. A rebound Page Up keeps its assigned action. Only a fresh press turns a page. Reopening begins on the first page. Keep the wheel on the hotbar.
- Only player one's connected UI pad can operate Steps. This includes the spare first pad in solo keyboard play until another player takes it. The inventory, chest and menu retain their own D-pad navigation.

**Loading tips** (`assets/loading_tips.json`, shared by the engine and the web loader) no longer contain "New — tell us how it feels" cards or gamepad mentions: the game has no feedback channel (the native one was removed 2026-11-01), so no tip may ask for feedback (a unit test in `loading_screen.rs` enforces it). A card may supply `touch` wording. Android and browsers with touch points use it in place of the keyboard instructions, both while the browser downloads the game and when a world opens. A card without that field uses the same wording on every device.

The in-game loading screen measures the wrapped title, body and optional signer message inside the usable display before sizing the header. On short phones the mountain mark and wordmark share a row. This keeps the entire tip clear of the navigation bar, where the previous fixed stack cut off its body. The plain **TIP** label works without an emoji font. The bar still shows completed column work and the signer message sits below it. Card rotation and the minimum reading time are unchanged.

---

## 12. Local Co-op and Split-Screen Systems

Local co-op allows two players to share a single machine, window, and game session. Player 0 owns the keyboard and mouse; Player 1 owns a gamepad. All gameplay systems tick independently per player within a single shared world simulation.

### 12.1 Multi-Player Input Routing

Input is collected from all sources (keyboard, mouse, gamepads) and dispatched to the correct player each tick via a `PlayerIntent` abstraction:

```rust
pub struct PlayerIntent {
    pub move_forward: bool,
    pub move_backward: bool,
    pub move_left: bool,
    pub move_right: bool,
    pub jump: bool,
    pub sneak: bool,
    pub sprint: bool,
    pub attack: bool,
    pub use_item: bool,
    pub scroll_delta: f32,
    pub look_delta: (f32, f32),   // (dx, dy) in radians
    pub hotbar_slot: Option<u8>,  // direct slot select (1-9 keys or D-pad)
}
```

**Default two-player routing**:

| Source | Player |
|---|---|
| Keyboard + mouse | Player 0 |
| Gamepad 0 (first connected) | Player 1 |

**With two gamepads**:

| Source | Player |
|---|---|
| Keyboard + mouse + Gamepad 0 | Player 0 |
| Gamepad 1 (second connected) | Player 1 |

The routing table is determined at session start and is not hot-swapped mid-game (to avoid accidental reassignment). A future settings menu will allow explicit source-to-player assignment.

**Look delta sources**:

- Mouse: `mouse_dx * sensitivity`, `mouse_dy * sensitivity` — accumulated since last tick, applied to Player 0's yaw/pitch. `sensitivity` defaults to `graphics_settings::DEFAULT_SENSITIVITY` (0.002, lowered from 0.003 on 2026-06-16). A persisted profile (native `settings.json` / web `axenstax_gfx`) still carrying the old 0.003 default is migrated onto 0.002 on load (`GraphicsSettings::load` → `migrate`, 2026-09-06) — a deliberately-chosen value that merely differs from both defaults is left untouched.
- Both sticks use an independent dead zone on each axis. Magnitude 0.15 or less gives zero, 0.95 or more gives full input, with linear scaling between. The left stick supplies movement to the ordinary 20 Hz player physics. The right stick rotates each player's camera once per rendered playing frame, up to 2.5 radians per second per axis. The control interval is capped at 100 ms and resets on interruption. Do not threshold the result after multiplication by time. That lost fine turns at high frame rates. A seat with a modal window open does not turn behind it. Other seats retain their own view.

**Gamepad button mapping** (fixed). Table corrected 2026-06-12
to match the shipped code (`gamepad.rs::state_to_intent`) — the earlier
version of this table (B=sneak, X=sprint, Select=inventory) had drifted from
the implementation:

| Gamepad Button | Action |
|---|---|
| Left stick | Move (analog) |
| Right stick | Look |
| A (South) | Jump, double-tap = toggle flight (in-game) / take-or-place whole stack (crafting slot-cursor) / Confirm (menus, injected as Enter) |
| B (East) | Toggle inventory open/closed (in-game) / Back (menus, injected as Escape) |
| X (West) | Cycle camera perspective (in-game) / split stack or place one (crafting slot-cursor) |
| Y (North) | Toggle debug overlay |
| Right trigger (RT) | Attack / break |
| Left trigger (LT) | Use item / place |
| Right bumper (RB) | Scroll hotbar right |
| Left bumper (LB) | Scroll hotbar left |
| L3 (left stick click) | Toggle sprint |
| R3 (right stick click) | Toggle sneak (2026-06-12) |
| D-pad up | Grapple or release |
| D-pad down | Drop one held item (in-game, Bedrock standard, 2026-06-12) |
| D-pad left / right | Show or hide Steps / Advance to the next page in play (desktop, first seat) |
| D-pad | Move crafting slot-cursor (inventory open) / navigate menus |
| Start | Pause menu |
| View / Share / minus (`Button::Select`, web button 8) | The seat's **Go to** menu in play (2026-12, below) |

**Controller mapping matches Minecraft console standard**: RT = break (right index finger, dominant action), LT = place (left index finger). This was initially mapped backwards and caused confusion during testing.

**Controller timing.** A short A press and a Creative double-tap (less than
300 ms apart) survive render frames until the next 20 Hz tick. Each edge is
used once even if several ticks run together. Holding A remains continuous.
Menu presses and the A that joins a seat cannot jump, rise or arm a later
flight toggle. Pause, loss of focus and disconnection cancel pending edges.
Disconnect clears the old sticks, triggers and toggles before reuse.
A trigger held through a menu, a seat's own modal panel or joining stays
inactive until that trigger reaches 0.5 or less. Each trigger rearms
independently, for both the frame and tick paths. A Start or Back that
resumes play consumes this poll's button edges on all seats, including a
spare pad's join press. If a pad disconnects during play, simultaneous
controller presses cannot dismiss the resulting pause.

**Menu navigation.** Inject paired key presses and releases before
`Context::begin_pass`. The first direction on Home or Your worlds uses the
page's primary action instead of tabbing to an unrelated header control.
Opening Create with A focuses **Create & Play** for the auto-name route.
This request lasts only for the next egui pass. A pointer click owns its
pass and cannot also activate a focused lobby button via the pad.
From the pinned actions, D-pad down visits the selected game mode, then
the selected world type. Up reverses this and returns to **Create & Play**.
Left and right wrap through each group in reading order, even when the
choices span several lines. Scroll the focused choice into view. Only use
the preceding Create pass's visible set of buttons, including the Survival
restriction on Millrace Crossing. Optional text fields and lower settings
retain normal egui focus handling. A direction and A in one menu poll
move focus without activating a button.
Keyboard entry keeps its normal field focus. Start opens Pause on **Resume**.
Where a confirmation needs a focus seed, prefer **Go Back**. Other surfaces
can seed with Tab. Use directional arrows from there. A confirms with Enter.
B first closes the appropriate dialog or Settings, backs out of a pause
confirmation or resumes from the bare Pause screen. Other layers such as
Performance and Your look receive Escape. B never quits at Home. A consumed
Back press cannot open the inventory. Focus on custom buttons is shown by
`ui_safe_area::paint_focus_ring`.

**The Go to menu and the panels it opens** (2026-12-14, `pad_menu.rs`,
`window_pad.rs`, `window_pad_game.rs`). View opens a menu in the seat's own
part of the screen (`PlayerSlot.pad_menu`, one of the seat's modal dialogs).
Every seat has **Every item** and **Swap hands**. Seat 0 also has the Map,
Challenges, Satoshi and, where typed commands are allowed, **Commands**: a
short list of whole lines that run through `submit_command_line` as typed.
Game mode is not among them because the pause menu asks first. The menu opens
only where nothing else holds the seat, never for a dead seat or one placing a
Plan. View closes what it opened. Over an open bag it opens the item list.
- All are drawn with `window_pad`: the D-pad frames a button, A presses the
  framed one, B goes back one layer and the opening press chooses nothing.
  The Map (left stick pans half its width a second at any zoom, LB/RB zoom)
  and the Challenges belong to seat 0's pad. The item list is long, so left
  and right go ten rows and scrolling with the stick lets go of the framed
  row: the D-pad goes on from what is in sight. LB/RB change its category.
- While a pad drives one of these, its other buttons reach nothing behind it
  (the hotbar, the camera, the hook, a drop), and its A can neither jump
  after the panel closes nor seat a new player. Keyboard keys still close
  them. With the Map or Challenges over another window of seat 0, neither
  takes the pad until B closes the one on top.
- The **Build a Plan** choice (automatic, or guided) takes the pad the same
  way. While a Plan is being placed, LB/RB turn it instead of the hotbar.
- At a Site Board, Y goes to the jobs: the D-pad goes through them and on to
  the ones that can be added, A ticks or adds and X takes off. A press acts
  only on a row that was shown, in sight, in the frame before it.
- Not on a pad: free typing (chat, other commands, item search) and the
  Workshop editing keys.

**Inventory/crafting slot-cursor** (2026-06-12): with the crafting UI open,
the d-pad moves a gold-highlighted slot cursor (`craft_ui::PadSlot`,
`pad_move` — pure, clamped, unit-tested) across armour column | crafting
grid | result | main rows | hotbar. A emits the slot's left-click
`ClickTarget` (take/place whole stack), X the right-click one (split-half /
place-one); armour and result have no right-click semantics so both buttons
act the same there. The cursor stays `None` until the first d-pad press, so
mouse users never see it; the first press seeds it at hotbar slot 0 without
moving. While active, the carried item anchors beside the focused slot
(there is no meaningful pointer on a pad) and the footer legend swaps to
button hints. Presses are read per-frame in the render path (snappier than
the 20 TPS tick) and feed the same `craft_clicks` queue as mouse clicks.
The press-A-to-join rule is suppressed while any player's crafting UI is
open — solo KB+M P1's UI listens to the unowned `gamepads[0]`
(`local_join::ui_pad_index`), which is exactly the pad the join rule
watches, so an A press aimed at a slot must not seat P2. The menu-open
intent gate also zeroes `camera_cycle` so X doesn't cycle the camera behind
the panel. Deferred: chest/furnace/vendor panels reuse the same PadSlot
pattern (own spec), console-style recipe book (blocked on a data-driven
recipe registry — `crafting::match_recipe` is procedural), left-stick
navigation with key-repeat, d-pad direct hotbar select.

### 12.2 Player Join Flow (up to 4 local players)

Player assignment follows two simple rules:

1. **Whoever pressed Play on the main menu is Player 1** (keyboard+mouse, or controller if they clicked Play with A).
2. **Any unowned controller that presses A joins as the next player** (up to 4 total). No popup, no prompt, no configuration dialog. The controller that pressed A is the one bound to the new character — the per-tick intent collector uses the same formula (`local_join::expected_controller_index`).

On desktop, the first connected pad drives the lobby. When it confirms
Play, move its device ID and input state together into logical slot zero
and capture the cursor for the merged first seat. This also enables RT
and LT on a return visit without an opening Controls card. When another
pad joins that local session, assign its device and state to the next
unowned slot even if earlier devices disconnected. Never move an occupied
slot to admit a newcomer. The existing modal, claimed-button and online
gates still apply. Keyboard-first and browser slot ordering is unchanged.

An earlier design showed an A/B popup when a controller connected, asking the player to choose their role. This was over-engineered and confusing (especially for kids). The implicit join-by-pressing-A approach is simpler and matches console game conventions.

**Join sequence**:

1. **No gamepad connected**: single-player mode. One viewport fills the window. Keyboard+mouse only.
2. **Gamepad presses A** (at any point — startup or mid-game): the engine detects the button press via the `gilrs` event stream.
3. **Transition to split-screen**:
   a. A new `PlayerSlot` is created (spawn position: fanned along +X from Player 0's current position so successive joiners don't pile on each other; full health; fresh inventory; flying flag inherited from world creative mode).
   b. `compute_screen_layout` is called with the new player count and returns 2 side-by-side / 3 in a 2×2 with the bottom-right empty / 4 full quad viewports (see §12.6).
   c. A new `PlayerGpuResources` (camera buffer, bind group, entity buffer, wire buffer) is allocated.
   d. The chunk streaming system switches to union mode (see 12.4).
   e. The new layout takes effect immediately on the next frame; in the 3-player case the bottom-right quadrant shows a "Waiting for Player 4" join prompt.
4. **Gamepad disconnected mid-game**: that player's `PlayerIntent` falls back to `PlayerIntent::default()` (no movement, no look, no actions). The character stops moving. The split-screen layout is retained until the player explicitly leaves via the pause menu or the controller reconnects. A HUD message ("Controller disconnected") appears in their viewport.

### 12.3 Per-Player Gameplay Systems

Every gameplay system that has per-player state ticks independently for each player. The world simulation (blocks, mobs, fluids, signals) is shared and authoritative. Player systems that tick per-player:

| System | Per-player behaviour |
|---|---|
| **Movement / physics** | Each player has independent position, velocity, on-ground state, and yaw/pitch. Physics tick at 20 TPS per player. |
| **Camera** | Each player has an independent camera derived from their position + look angles. Different FOV computation (half-width viewport). |
| **Block interaction** | Each player has an independent block target (ray from their own eye position), break progress, and placement preview. |
| **Inventory** | Fully independent inventories. Players do not share items unless they drop and pick up. |
| **Crafting UI** | Independent open/close state. Player 0 can have crafting open while Player 1 is mining. |
| **Health / hunger** | Independent HP, hunger, and saturation bars. Damage to one player does not affect the other. |
| **Combat** | Independent attack cooldowns, hit detection, knockback. |
| **HUD** | Independent hotbar, hearts, block name label, debug overlay. Each rendered in that player's viewport (see Spec 03 section 12.6). |
| **Crosshair** | Independent crosshair in each player's viewport, centred on that viewport. |

**Shared systems** (single instance, affects all players):

- World block data (chunk grid) — all players see the same blocks.
- Mob simulation (AI, health, position) — mobs react to all players.
- Day/night cycle, weather, fluid simulation, signal system.
- World save — one world file, all player states serialised together.

### 12.4 Union Chunk Streaming

In single-player, the chunk loader maintains chunks within render distance of the one player. In co-op, chunks must be loaded for the **union of all player positions**:

```rust
fn required_chunks(players: &[PlayerState], render_distance: u32) -> HashSet<ChunkPos> {
    let mut required = HashSet::new();
    for player in players {
        let player_chunk = world_pos_to_chunk(player.position);
        for dx in -(render_distance as i32)..=(render_distance as i32) {
            for dz in -(render_distance as i32)..=(render_distance as i32) {
                required.insert(ChunkPos {
                    x: player_chunk.x + dx,
                    y: player_chunk.y,
                    z: player_chunk.z + dz,
                });
            }
        }
    }
    required
}
```

A chunk is **kept loaded** if it is within render distance of any player. It is **unloaded** only when all players have moved beyond render distance.

When players are close together (same area), the union is almost identical to single-player — no extra chunks. When players separate significantly, the union grows: at maximum separation across a world, both halves of the loaded region are retained. The chunk streaming budget (load rate, mesh upload rate) is not doubled — the same budget is distributed across the larger required set, which may mean slower loading at the far player's position when both players are exploring different areas simultaneously.

**Frustum culling** is still per-player: chunks in the union set but outside a player's view frustum are not drawn for that player.

### 12.5 Multi-Player Save and Load

The world save format stores a `Vec<PlayerSaveData>` to accommodate multiple players:

```rust
#[derive(Serialize, Deserialize)]
pub struct PlayerSaveData {
    pub player_index: usize,
    pub position: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub health: f32,
    pub hotbar_slot: u8,
    pub inventory: Vec<(u8, ItemStack)>,  // (slot_index, item)
}

#[derive(Serialize, Deserialize)]
pub struct WorldSave {
    pub seed: u32,
    pub world_time: u64,
    pub players: Vec<PlayerSaveData>,
    // ... other world fields
}
```

**Save**: All active players' states are serialised into `players`. A single-player save has one entry (`player_index: 0`).

**Load — backward compatibility**: When loading a save that has only one `PlayerSaveData` entry, Player 0 is restored from it. If a second player joins mid-session, Player 1 spawns at the world spawn point with a fresh inventory (the save had no data for them). This is acceptable: the save captured the state at save time; new joiners start fresh.

**Load — two-player save into single-player session**: If a save has two `PlayerSaveData` entries but no gamepad is connected, only `player_index: 0` is loaded. `player_index: 1` data is retained in the file but ignored until a gamepad is connected.

**Auto-save**: The world auto-saves every 5 minutes and on pause-menu "Save" or "Save and Quit". All active player states are captured at the moment of save.

### 12.6 Quad Split-Screen and Window-Size Floors

Local co-op supports 1–4 players via `compute_screen_layout` (Spec 03 §12.6). Layouts:

| Players | Layout |
|---------|--------|
| 1 | Single viewport fills the window. |
| 2 | Side-by-side (vertical split). |
| 3 | 2×2 quad with bottom-right empty; the empty quadrant shows a "Waiting for Player 4 — press A on any controller to join" prompt. |
| 4 | 2×2 quad, all four quadrants active. |

**Recommended minimum window size for 4-player split-screen is 1280×720** (so each quadrant is at least 640×360). The HUD elements (hotbar, hearts, hunger) shrink to 0.75× scale at viewport widths below 720 px to keep an ergonomic margin inside each quadrant. The inventory toggle checks the visible portion of each seat in UI points against the same compact layout used to draw the bag. A 512 × 768 seat can stack the grid above the bag. A 640 × 360 seat can put them side by side. If neither arrangement fits at minimum slot size, the player sees the window-size warning and the bag stays closed.

Below 1024×600 (per-quadrant 512×300) the game still runs but is below comfortable play. Above 1080p the HUD stays pixel-identical to single-player.

---

## 12.15 Creator Gallery — visitor kiosk loop (showcase mode) (Phase 2, 2026-06-19)

A **showcase / kiosk-containment** mode turns a dedicated-server world into an
unattended booth: a guest opening the `:8443` page is contained (no escape to the
normal lobby), clicks exhibits to **collect** them into a personal **basket**, and
**exits** to one terminal screen. Spec
`docs/superpowers/specs/2026-06-19-creator-gallery-showcase-design.md` (§8/§10).

- **A flag, NOT a `Scenario` and NOT a `GameMode` variant.** A Scenario's end-card
  returns to the lobby — the exact back-door showcase removes. The pure
  `showcase` module holds `ShowcaseConfig` (`enabled`/`exit_action`/`auto_loop_secs`),
  `should_dead_end_exit`, `ExitDisposition`, the ephemeral per-visitor `Basket`
  (dedupe-by-`image_ref`, `total_price`; **never saved**), and `pick_exhibit`
  (ray-vs-quad, nearest in reach — exhibits are free quads the block raycast can't
  hit). `GameState` carries `showcase`/`basket`/`showcase_exited`.
- **Armed by flag, off by default.** Native server: `--showcase`/`AXENSTAX_SHOWCASE`
  (+ `--exit-action`, `--auto-loop-secs`). The web kiosk is gone (the web rule,
  G4b-1; `index.dedicated.html` and `ws_transport_web` were removed), so a
  visitor uses the desktop app. Every kiosk branch is flag-guarded, so a
  normal server is byte-identical.
- **Safe default = Adventure** (read-only; doors, gates and trapdoors still open for everyone, and since C3d run 20 a guest's toggle is shared with every player) so an anonymous guest can't grief
  (spec §13 #4); building locked; operator moderation via the console.
- **Containment.** When `should_dead_end_exit`, the three exit transitions
  (ESC-quit + both pause-menu quit arms) set `showcase_exited` instead of going to
  the lobby/quitting; `update_and_render` then short-circuits to the full-screen
  terminal `showcase_ui::draw_exit_screen` (rendered from the basket via the
  `ExitAction` slot — `Board`/CTA now, checkout in Phase 4). Optional auto-loop
  resets the session for an unattended booth.
- **2a demo-kiosk slice:** containment + Adventure + exit CTA on a pre-built world
  with **no exhibits** — an independently shippable events demo needing none of
  the curator tooling.
- **Click-to-collect** is app-glue verified by playtest
  (`docs/test-sheets/2026-06-19-creator-gallery-test-session-2.md`); the pure
  cores (config/basket/picker/summary) are unit-tested. No save-format change
  (the basket is session-ephemeral).

## 12.14 Creator Gallery — exhibit authoring (`/exhibit`) (Phase 1, 2026-06-19)

An artist curates a walkable gallery **in-world, natively** (authoring never
depends on the web edit path; spec
`docs/superpowers/specs/2026-06-19-creator-gallery-showcase-design.md`). An
**Exhibit** is a placed, sized 2D art surface (Spec 02 §1.5; rendering Spec 03
§13): a **Wall** piece (flat on a wall, faces the room) or a **Standing**
Y-axis billboard (faces the viewer, transparent PNG cut-out). The artist drops
image files in `worlds/<name>/exhibits/` and places/edits exhibits with the
`/exhibit` command (alias `/ex`), which mutates the live `World.exhibits` list
(snapshotted to the save, travels in `.axeworld`).

- **Commands** (`OpLevel::Op`, `is_cheat` — authoring is creative power, flags the
  World Integrity Ledger; **`/exhibit list` is read-only**, `OpLevel::Op` but no
  cheat flag):
  - `place <image> <wall|standing> [w] [h]` — place at what you're looking at. A
    **wall** anchors in the cell adjacent to the struck face and faces the room
    (floor/ceiling faces rejected); a **standing** piece sits on top of the
    looked-at block, its starting yaw the camera yaw snapped to 45° (the billboard
    re-points each frame anyway). Default size 2×2.
  - `list` — every exhibit with its index, kind, size, position, label.
  - `move <i>` — re-anchor #i to where you're looking (re-resolves by its kind).
  - `resize <i> <w> <h>` · `yaw <i> <deg>` · `image <i> <ref>` · `label <i> <text>` · `delete <i>`.
- **Pure core.** The placement/edit logic (`resolve_placement`, `yaw_from_face`,
  `apply_{resize,yaw,move,set_image,set_label,delete}`, `EditError`) lives in the
  pure `exhibit` module and is unit-tested; the command is a thin parser over it,
  so a future config panel / image-picker (deferred) reuses the same functions.
- **Reserved payload** (`link`/`sku`/`price`) exists from Phase 1, consumed by the
  Phase 2 kiosk loop (basket/collect) and Phase 4 commerce. Phase 1 excludes the
  visitor kiosk, basket, collect, and exit screens.
- **Affordance feel** (is typing filenames ergonomic? default sizes? billboard
  feel?) is a playtest:
  `docs/test-sheets/2026-06-19-creator-gallery-test-session-1.md`.

## 12.13 Combat sweep attack (#23)

A melee swing hits the primary (crosshair) mob for full damage and **every other mob in the swing arc** for `SWEEP_DAMAGE_FRACTION` (0.4) × damage + half-knockback — the Minecraft-style sweep. `combat::in_swing_arc(to_target, look_dir, reach, min_dot)` is the shared pure cone+reach predicate; `player_attack` picks the target and `combat::strike` (shared with a joiner's server-side swing since MP-D2b) collects the other arc targets and applies sweep damage + `LastAttacker` credit. PvP balance is multiplayer-gated; this is the vs-mob model. Swing animation + true swept-volume deferred. Spec: `docs/foundations/2026-06-16-combat-sweep-attack.md`.

## 12.12 Accessibility narration (#24)

Opt-in Web Speech (TTS) that speaks the hotbar selection on change ("Slot 3: Stone"). `narration.rs`: pure `hotbar_phrase`/`health_phrase` + `Narrator` throttle; `speak()` uses `speechSynthesis` on web (no-op native). `GraphicsSettings.narration_enabled` (default off) + Settings checkbox. Broader UI narration + 3D sound-cue orientation deferred. Spec: `docs/foundations/2026-06-16-accessibility-narration.md`.

## 12.11 Minecraft schematic import (#10)

`/import <path.schem>` reads a Sponge `.schem` (gzipped NBT) → `PlanData` and adds it to `world.plan_registry` (use it with `/buildguide`). Hand-rolled NBT reader (`nbt.rs`, no new crate) + `schematic.rs` (v2/v3 palette + LEB128 `BlockData` + best-effort `map_mc_block`: known→equivalent, air→skip, unmapped→stone to keep the shape; oversize >255/axis rejected). `PlanData::from_imported` + `PlanRegistry::add`. Native-only for now (`.litematic` + WASM in-page picker deferred). Spec: `docs/foundations/2026-06-16-schematic-import.md`.

## 12.10a Guided build-along for schematics — SHIPPED 2026-09-06

Laying an `Item::Plan` is no longer a one-shot insta-build: it **branches on game mode + materials** (`game_loop`, the Phase 8 ghost-confirm handler).

- **Survival, short of materials** → the plan is laid as a **build-guide** in layer mode instead of erroring. Nothing is consumed; the HUD panel leads with a **"Go and gather"** shortfall measured against the player's inventory (`build_steps::shortfall` over `plan::inventory_block_count`).
- **All materials, or Creative** → a modal picker (`hud_ui::draw_build_choice` → `BuildChoice::{Auto, GuideBlocks, GuideLayers, Cancel}`) offers **Build it automatically** (the existing `plan::start_build` animated builder, unchanged) or a **guided build-along** in one of two step modes. `pending_build_choice` gates gameplay input like any other modal; Esc closes it via the centralised `EscAction` ladder (`EscAction::CloseBuildChoice`).

The step sequencer is a new pure module **`build_steps.rs`**: `StepMode::{Whole, BlockByBlock, Layers}`, `plan_steps` (cell indices per step; ordering mirrors `plan::order_cells_for_build`, so guided and automatic builds lay a plan in the same order), `step_complete`/`advance_step` (a step advances **only** when every cell in it verifies `Correct` — a `Wrong` block holds it, reusing `build_guide::verify`, no new validation), `step_of_cell`/`focus_of` (current / future for the ghost render), `step_materials` (what this step still wants) and `shortfall`. `BuildGuide` carries `mode`, `steps` and `current_step`; all three are **transient** on `GameState` — a guide re-lays in one click from the Plan item, so no `WorldSave` field was spent.

Render (`game_loop::refresh_build_guide`): the live step's missing cells are **bright**, later steps **faint**, wrong cells **red**, and correct cells draw nothing (the placed block *is* the done state). HUD: **"Step N of M"** plus the per-step material line. Mode picker = the lay dialog, or `/buildguide mode <block|layer|whole>` on an active guide (`CommandResult::SetBuildGuideMode`); `/buildguide <plan> [mode]` takes a trailing mode word. Satoshi's gifted starter hut (`satoshi::starter_hut_plan`) runs this exact flow — the gift teaches building rather than handing over a house. Deferred (P4): smarter logical grouping (connected wall sections, roof as a unit), back-a-step, pacing tuning. Spec: `docs/superpowers/specs/2026-06-23-guided-build-along-schematics-spec.md`.

On touch, **Follow the Plan** goes through **Place** on flat ground, **Place in world**, then **Build** and either **Guide me** choice. Turn rotates the preview. Selecting a material leaves the guide in view. A short block or layer cue uses the Trial status strip only when free. **Steps** opens the scrollable report in Trials and free play. It includes the plan name, mode, verified counts, current step, Survival shortfall and remaining materials, followed by the usual objectives or controls. The desktop panel and touch report share the same calculations. With Large guide text on, desktop Steps includes the same report in place of the smaller materials panel while reading. Closing Steps leaves the guide active. The closed card uses the ghost cursor without scanning the plan. Tests in `hud_ui::guide` cover the little hut and scrolling to the last material.

## 12.10 Blueprint build-guide (#9)

`/buildguide <plan>` projects a captured `PlanData` (from `world.plan_registry`) as a build-along ghost anchored at the player's feet: white wireframe ghosts where blocks are missing, red where a wrong block sits — they vanish as you build correctly (`build_guide.rs` `verify`; `renderer::set_build_guide_markers` per-cell colours, Pass 2.5c). A HUD panel shows progress + the named material list (`remaining_materials`). `/buildguide off|list`. Not a cheat (places nothing). The reverse of plan capture. **Superseded as the player-facing path by §12.10a** (2026-09-06) — laying a Plan item is now the way in, and this command gained the step modes described there. Spec: `docs/foundations/2026-06-16-blueprint-build-guide.md`.

## 12.9 Spawn-proof overlay (#8)

**F7** toggles a builder overlay (`spawn_overlay.rs`): red wireframe markers on every surface cell where a hostile mob can spawn at night. The engine's spawn gate is **binary block-light** — `is_spawnable_surface` = solid, non-water surface with `block_light_at(x, y+1, z) == 0` (mirrors `spawning::tick_mob_spawning`) — so it's one colour, not Minecraft's graded scale. Rendered via a dedicated `spawn_marker_buffer` (Pass 2.5b, parallel to ghost placement); scan throttled, player 0. Spec: `docs/foundations/2026-06-16-spawn-proof-overlay.md`.

## 12.8 WorldEdit region editing (#7)

Creative-power mass editing via the `/we` command group (`worldedit.rs` pure ops + per-player `WorldEditSession` on `PlayerSlot`): `pos1`/`pos2` (corners at your feet), `set`/`replace`/`walls`, `copy`/`paste`, `stack <n> [x|y|z]`, `size`/`clear`. Each cell is written the way a gameplay edit would be (`worldedit::write_cell`): the old block's meta and block entity go first, then the write, so the new block's own state from `World::set_block` stays (a hive's, so a `/we`-set or pasted hive fills: C3c-2-fix L6), and a power block gets its device. Every op is volume-capped (`MAX_REGION_VOLUME`) and returns `CommandResult::RebuildRegion { min, max }` so the game loop re-meshes the touched chunks. **Deferred**: in-world selection-box render (shared overlay buffer with #8), a click-wand, brushes/rotate/flip/sphere/undo. Spec: `docs/foundations/2026-06-16-worldedit-region-editing.md`.

## 12.7 Tiered storage (#15)

Storage **tiers** (`chest.rs` `ChestTier`): the wood `CHEST` is tier 0; Copper / Iron / Diamond / Satori chests add capacity (27/36/45/54/72 slots) — `ChestData.tier` (serde-default `Wood`, append-only) sizes the slot vec, and `ChestData::for_tier` is used on first open. Recipes ring 8× the tier material around a wood chest. **Auto-collect**: Diamond+ chests (`ChestTier::auto_collects`) hoover nearby dropped items within `CHEST_ABSORB_RADIUS` via `tick_chest_autocollect` (throttled). **Deferred** (the Sophisticated-Storage upgrade slots): upgrade-module items + install slots, item filters, stack-size multipliers, backpacks. Gold is omitted (no gold material). Spec: `docs/foundations/2026-06-16-tiered-storage.md`.

## 12.6 Map & Waypoints (#6)

The minimap + full-screen map render is specified in **Spec 03 §10**; the gameplay-facing pieces:

- **Waypoints** are per-world named markers (`Waypoint { id, name, pos, colour, kind: Manual|Death }`), persisted in `WorldSave.waypoints` (append-only, serde-default). They show on the minimap (in-range dots) and the full-screen map (dots + labels + list).
- **Death markers** for a local seat record where it fell, including an ordinary keep-inventory death. A death in a lively Hamlet or above leaves no marker. A joined client adds a marker at a grave the server reports with `GraveAt`. The oldest marker rolls off at `MAX_DEATH_MARKERS`. Manual pins stay.
- **Commands** (`/waypoint` aka `/wp`, `OpLevel::None` — navigation is not a cheat): `add <name>` drops a pin at your feet; `list`; `remove <name>` (case-insensitive); `tp <name>` teleports to a waypoint (**creative only**). The full-screen map UI mirrors these (pin map-centre, per-row remove, TP-in-creative).
- **Full-screen map** opens with **M** outside the Workshop (M cycles edit-symmetry inside it); gameplay input is frozen while open, like the chat overlay.

## 13. Player Identity

A player's identity has two parts: a **persona pubkey** (32-byte x-only Nostr key from their Signet-app install) and a **handle** (display name). Both come from Signet — the pubkey is derived via `nsec-tree`, the handle is published by Signet-app as a `kind 31000` display-name credential signed by the persona key.

The handle is never typed into AxeNStax or sent by the client as an untrusted string. The game — both client HUD rendering and server authority — reads it from the signed credential. A user changing their handle in Signet-app publishes a superseding credential; games pick up the new handle on the next handshake (Phase 2+ multiplayer will periodically re-query to pick up supersessions between sessions).

**Consequences for gameplay systems:**

- **Nameplates / chat author / leaderboard**: all render `ServerPlayer.handle`, which is credential-sourced. If no credential is attached, the host's contacts book names a known npub first (the only name rendered bare); failing that the credential or typed join name is shown but ALWAYS tagged `-<npub suffix>` (display fallback only; generic `Player` ignored), and failing that a short npub (`npub1abcd…wxyz`); guests always read `<name> (guest)` — never hex (Spec 04 §1.8.1 step 3, T2-8).
- **Bans**: keyed on persona pubkey, not on handle. A banned player can't escape by renaming; a legitimate player can safely pick any handle.
- **Personas are first-class for gaming**: the expected pattern is that players maintain a **gaming-specific persona** in Signet-app, separate from their natural-person identity. Their real name stays on-device; their gamer handle is what every game platform sees.
- **Alpha**: website access-request and `/play/` gate both use the same persona pubkey + kind 31000 credential. Multiplayer will use the same artefacts once it lands.

Protocol details (handshake shape, signature verification, supersession handling, open questions) live in `docs/spec/04-networking.md §1.8`. Threat model for impersonation lives in `docs/spec/08-security-anti-cheat.md §9.0.1`.

---

## Appendix A: Gameplay Constants Registry

All tuneable gameplay values in this document are collected in a single configuration namespace. Default values are defined in the engine. Server operators can override any value in their server configuration. Plugin authors can override values programmatically.

```toml
[movement]
walk_speed = 4.317
sprint_speed = 5.612
sneak_speed = 1.295
fly_speed = 10.89
fly_sprint_speed = 21.78
swim_speed = 2.20
swim_sprint_speed = 5.612
climb_speed = 2.35
jump_velocity = 0.42
terminal_velocity = 78.4
ground_drag = 0.91
air_drag = 0.91
ice_drag = 0.98
water_drag = 0.80
air_acceleration = 0.02
ground_acceleration = 0.1
step_up_height = 0.5
sneak_edge_detection = true

[combat]
attack_reach = 3.0
attack_cooldown_ticks = 10
critical_hit_multiplier = 1.5
knockback_base = 0.4
knockback_sprint_bonus = 0.4
sweep_attack_enabled = true
sweep_attack_damage = 1
combat_mode = "standard"  # "classic" | "standard" | "custom"

[interaction]
block_reach_survival = 4.5
block_reach_creative = 5.0
max_placements_per_second = 5   # 4-tick cooldown at 20 TPS = 5 placements/sec
break_animation_stages = 10

[health]
max_hp = 20
natural_regen_rate = 0.25     # HP per second (= 1 HP per 4 seconds)
rapid_regen_rate = 2.0        # HP per second
starvation_rate = 0.25        # HP per second
max_hunger = 20
sprint_hunger_threshold = 6
regen_hunger_threshold = 18

[world]
day_length_ticks = 24000
random_tick_speed = 3
fluid_updates_per_chunk_limit = 1024
mob_spawn_cycle_interval = 400
hostile_mob_cap = 70
passive_mob_cap = 10

[fall_damage]
safe_distance = 3.0
damage_per_block = 1.0

[server]
tick_rate = 20
position_correction_threshold = 0.1
position_teleport_threshold = 4.0
max_pathfinding_requests_per_tick = 200
chat_rate_limit = 3  # messages per second

[particles]
max_active = 4096
lod_simplify_distance = 32.0
lod_cull_distance = 64.0

[audio]
default_sound_range = 16.0
obstruction_block_threshold = 3
obstruction_volume_reduction = 0.5
footstep_interval_walk = 0.45
footstep_interval_sprint = 0.35
```

---

## Appendix B: System Interaction Map

How the gameplay systems interact with each other:

```
Movement ──> Collision Detection ──> Block Grid (Chunks)
    │                                      │
    ├──> Fall Damage ──> Health System      │
    │                        │              │
    │                   Death/Respawn       │
    │                        │              │
    │                   Inventory (drops)    │
    │                                      │
Block Interaction ──> Inventory (consume/add items)
    │                     │
    │                Crafting System ──> Recipe Registry
    │                     │
    │                Tool System ──> Tool Durability
    │                     │
    │                Enchantment Hooks (future)
    │
    ├──> Signal System (redstone) ──> Block Updates
    │         │
    │    Fluid Simulation ──> Block Updates
    │         │
    │    Fire Spread ──> Block Updates
    │
    ├──> Crop Growth ──> Random Tick System
    │
    └──> Day/Night Cycle ──> Mob Spawning
                                  │
                             Mob AI ──> Pathfinding
                                  │         │
                             Combat ──> Health System
                                  │
                             Loot Tables ──> Item Entities ──> Inventory

Chat/Commands ──> Permission System ──> All Systems (admin control)

Particle System <── All interaction events (visual feedback)
Sound System <── All interaction events (audio feedback)
```

---

## Appendix C: Alpha Milestone Priorities

Per the Platform Overview, early alpha priorities are **movement feel, block placement responsiveness, and chunk streaming smoothness**. This translates to the following implementation order:

### Phase 1 (Must-have for first playable)
1. **Player movement** (section 1) — All speeds, jumping, sprint-jumping, collision detection, sneaking edge behavior.
2. **Block breaking and placement** (section 2) — Progressive breaking, placement rules, client-side prediction, server validation.
3. **Hotbar and basic inventory** (section 3) — Hotbar selection, item stacking, pick up/drop. Full inventory UI can follow.
4. **Particle and sound feedback** (section 11) — Block break/place particles and sounds. Footstep sounds. These are mandatory for the game to "feel" right.

### Phase 2 (Core survival loop)
5. **Full inventory and crafting** (sections 3, 4) — Main inventory grid, crafting table, shaped/shapeless recipes.
6. **Tool system** (section 5) — Tool tiers, durability, mining speed modifiers.
7. **Health, hunger, and fall damage** (section 6) — HP, damage types, food, basic combat.
8. **Day/night cycle** (section 7.5) — Visual cycle, light level changes.

### Phase 3 (World comes alive)
9. **Mob system** (section 9) — Passive mobs first (cows, pigs), then hostile (Brigands, Marauders). Spawning, AI, pathfinding.
10. **Furnace/smelting** (section 4.5) — Smelting recipes, fuel system.
11. **Fluid simulation** (section 7.2) — Water and lava flow.

### Phase 4 (Depth and systems)
12. **Signal system / redstone** (section 7.1) — Wire, sources, consumers, repeaters.
13. **Farming** (section 7.4) — Crops, farmland, bone meal.
14. **Combat polish** (section 6) — Ranged combat (bow), armour, full combat modes.
15. **Game modes** (section 8) — Creative, spectator, adventure.
16. **Chat and commands** (section 10) — Full command system, permissions.

This ordering ensures the **Genesis test** passes at every phase: at any point, the game should feel good for what it has, even if incomplete.


### Shared graves for joined players (delivered, protocol v86)

The server handles a joiner's death once, moving its effective 36-slot inventory
and its off-hand item (2026-11-15; the grave's 37th slot, no wire change) into a
real shared grave (or real item entities if no loaded safe cell exists).
A joiner's Plans stay with the joiner, in the bag or the off-hand; armour, cursor and craft grid survive as
before (held things drop, worn things stay). Retrieving an off-hand item is a
bag grant, so it lands in the retriever's bag. Keep-inventory uses the server's live rule. InventorySync replaces the
client's slots in order; the joined client creates no private grave or scatter.
Anyone can retrieve any grave through OpenGrave within the server body's reach;
what does not fit stays in the grave. The host's own grave placement and removal
are broadcast. Single-player keeps its original death and recovery rules.
Fresh Test Lab and Workshop join kits come from the server, including the
deterministic starter-hut Plan, rather than being created twice by each seat.

**Multiplayer carried Plan visibility (2026-10-09).** A refused hang returning
a full Plan to the cursor paints its ordinary icon/name without opening the
bag, including the recipe-book view. The painter creates no hit-test widget,
clips to the player's viewport and uses a local fallback when there is no
pointer/controller anchor. Death and critical screens retain priority. A
Plan parked behind an occupied cursor is not drawn as another carried stack;
freeing a bag slot alone still does not trigger parked reseating (C3d OPEN).


### D2c-3 world scope and ordinary giver carrier (foundation checkpoint)

The appended optional `quest_world` is WorldSave field54, after the unchanged
first53 fields, with save-layout revision3/footer57. It contains the random
world scope and at most512 engaged ordinary giver snapshots, bounded to512KiB.
Old52/footer52 bodies still end at their real rig-clip field; genuine footerless32
bodies still end at bounty refresh before the face tables. Old snapshots default
the absent scope/carrier. No existing VillagerComponent, authored mob or steed
positional encoding is changed.

A giver snapshot preserves its random identity, kind, actual position/velocity,
health/timers, ordinary profession/workstation/gossip and authored flag. Builder
commissions and Satoshi stay outside this carrier. Engagement preparation checks
the full bounded capture before mutation; commit removes disposable Scattered
ownership. Live saves capture their actual ECS, refuse an omitted or mismatched
scoped carrier, and exclude identified authored givers from the older generic
Authored pet carrier. Restore uses the exact identity once, never position
matching, and an existing identity cannot change kind. A dead original giver is
not replaced by another NPC. Live quest dialogue/acceptance/completion and full
continuation acceptance are still pending at this checkpoint.

**Native portable continuation (D2c-3 source checkpoint).** A restored portable
quest or decline timer selects the exact live `QuestNpcId` before the legacy
local offer route. Its saved terms, cumulative Kill baseline and original
village reputation remain in the same bound player holder. Merely loading a
record creates no new offer. Missing, dead, foreign or out-of-reach original
givers cannot complete it; nearby similar villagers are not substitutes.
Legacy local quest generation and monetary payouts keep their existing route.

The portable native turn-in revalidates the current bag and exact quest/giver
IDs, prepares the same domain candidate, and consumes only the shared ordered
material cost from the actual bag. Armour, cursor, grid and unaffected private
Plan bodies retain their allocations. Completion removes the accepted entry
once, applies its frozen item/reputation reward without sats, treasury or tier
payment, and spills only the actual item remainder at the original giver.
Repeats and refused costs leave the player state intact. Selected saves retain
the consumed state; they never restore a completed quest from an older canonical
mirror.

The same holder's gameplay clock anchors at actual native installation and
observes local logical ticks. Remaining decline/penalty timers project together
for reads, mutations and selected captures; offline time is excluded. Only
actual expiry writes a discrete revision. Native attributed kills, the bounded
villager penalty and daily reputation decay update that holder once, without a
second counter or progression store. The remote villager penalty uses the
village resolved by the actual death-world sweep, including a lending host's
native sweep outside the server borrow window. A death world with no village
cannot borrow one from another server world. Kill attribution still uses the
same position and last-hit/nearest/current-attachment-generation rule; a valid
credit retains the existing common-write error and legacy event/counter
behaviour. Joined authoritative counters keep their existing server owner and
do not receive echoed local credits. The checked common-holder carry path is
specified below; its actual current-fence settlement and original/retained
continuation controls must pass before acceptance. Unsupported legacy state
and incomplete current holders retain their guards. This source checkpoint
does not claim full quest or transfer acceptance.

At the first unbound native-to-common cut, the live legacy villager penalty
timestamp migrates once as `max(0, 600 - elapsed logical ticks)`. A future
timestamp refuses before mutation; an expired interval remains zero. The same
holder's clock anchors before the initial capture so the saved interval is
exactly the remaining live cooldown. An already-bound holder is never
remigrated from its legacy timestamp. A second real villager death inside the
same interval cannot charge another penalty; a death after actual expiry starts
one new bounded penalty in the common owner.

Failed native preparation restores exact quest progress, clock, binding, world
scope and local selection and retains the live physical bag, cursor/grid,
armour and private Plan allocations. A post-rename candidate remains selected
on disk without being admitted in memory. Its private retry provenance has no
second gameplay body. Ordinary writers/cuts cannot erase it. Explicit retry
keeps its identity but recaptures current live counters, reputation, holdings
and the current legacy remaining interval, including gameplay since failure;
it never installs stale selected progression or resets elapsed time. Successful
ordinary save plus strict directory confirmation admits that current candidate
once. Checked reopen follows the actual selected primary/autosave and existing
owner/proof validation. Checkpoint27 source and controls still require runtime
verification; full signed/guest isolation and active continuation remain
separate acceptance work.


### D2c-3 reputation day authority (checkpoint30 source, verification pending)

Reputation drifts one point toward zero per 24,000 accumulated **actual natural
solar units** at the active world-clock owner, rather than every 6000 logical
ticks or each visible phase rollover. Native nonjoined play counts its actual
`world_time_step`; an owning dedicated/no-lend server counts its actual +1
advance. Joined visual extrapolation has no reputation authority. `/time speed`
changes subsequent natural units; `/time set` and sleeping only relocate phase
and grant no decay. A lighting `time_lock` leaves natural raw clock advances
running. Existing raid/treasury numerical 6000 scheduling and gossip are unchanged.

A lending host consumes the same genuine native day for its local holders and
passes one private runtime stamped offer to the lending server run that was
already present at that advance. Only that run, owner and same complete fixed
tick may consume it once; duplicate, stale, foreign-owner or later/new-host
windows cannot replay a cached day. Connected in-world authoritative holders,
including dead bodies, are eligible at actual application; server inbound
admission and departure run before the server applies the event. Real current
Personal snapshots and physical/Applied frontiers still settle each mutation.
Offline holders receive neither events nor catch-up.

Event provenance is runtime-only. Temporary hosting, lending and failed leave
preserve the partial day. A true world reopen carries it on too: the authority
clock (tick, day clock and the partial reputation day) has been saved with the
world since format 60, so only the runtime owner is new, and saved scores and
honest remaining gameplay timers restore (corrected 2026-12-02; this text said
"a fresh partial day" until the `d2c3` reopen test was brought up to date). A
dedicated restart was not re-checked against this rule. No cyclic phase, new
record/protocol/save schema, or dedicated persisted clock parity is claimed.
No-lend keeps its existing owning-server+1 natural advance even when native
accelerated phase is mirrored; matching accelerated host/server clock ownership
remains D4. These source changes await reviewed exact runtime controls and do
not claim final quest/carry acceptance.


### D2c-3 active common carry (checkpoint37 source, verification pending)

Only the actual native source and chosen cryptographically verified recipient
project their common holders at the aligned cut. Accepted original-giver terms,
Kill baselines, cumulative counters, reputation, claims and all remaining
cooldowns travel in their existing owner; no offer is regenerated and no
private bag/body is installed from another participant. Each clock anchors once
at the real cut. Frozen or offline time consumes no remaining interval; abort
continues from the committed cut and subsequent honest gameplay, without an old
record/timer rollback. Guests keep their own existing runtime state and receive
no canonical file or participant projection.

The two-holder operation reserves maps, encoded records, checked revisions and
the actual current remote delivery before either participant changes. A fresh
fence must install through the recipient's SAME live slot and Personal Inbox,
even while Paused, and the real returned ACK must reach the source before
capture. Unchanged bytes with complete actual current delivery need no redundant
fence. An old ACK, high event number or merely readable record is insufficient.
Physical bags, armour, cursor/grid and nested private Plan allocations stay in
place through cut and abort. A checked reopen may allocate anew but restores
only that participant's exact own contents from its legitimate selected record
and local Plan store. Authoring private bodies for a control does not prove
those bodies were earned, crafted or sent across the transfer.

Supported common credits do not make every legacy side effect portable. A wild
Nostrich Vow remains outside the common carrier, including actual nearest and
last-hit attribution; tamed exemption is unchanged. Missing or failed common
mutation makes the SAME remote attachment permanently incomplete for this carry
attempt/lifetime, even if a later record succeeds or is ACKed. Missing holder
alone does not alter the existing read-failed save policy. Native failed bound
kill/expiry/decay marks its private current-holder incomplete flag and retains
old maps/clock with no legacy counter fallback. Same-holder success, installation,
ACK, save and abort cannot clear it; only the real existing world/holder reset
or new construction can. No durable completeness field or restart guarantee is
added. Genuine stale-generation work has no mutation, event or completeness
side effect; established current-generation legacy event ordering remains.

Retained and continued own records must keep exact original giver identity,
frozen terms/baselines and honest remaining timers through true menu entry,
Save/Discard, full-folder movement and signed dedicated/native role return.
Completion pays the exact frozen material cost and rewards and reputation once;
repeat and reopen cannot pay again. Portable joined/native completion has zero
monetary/treasury effect. The actual source37 controls and final combined gates
are pending; full transfer acceptance is not claimed here. Reputation's actual
natural-day runtime contract, raid/treasury6000 schedule, existing proofs and
selected-primary guards, Mirror default and D4 qualifications are unchanged.


### D4 slice 5 — machine gameplay ownership (2026-10-27)

Standalone/web and native authorities call the same `sim_machines::step`
(architecture Spec01 §4.1.1). Campfire fuel/cooking/smoke, drying racks,
workstation/gossip maintenance and manual construction/plaque completion now
also run on dedicated servers. The existing four-logical-tick cadence is
preserved; no 20 Hz speed-up is introduced. Hoppers retain their separate
transfer cadence. Joined clients simulate none of these shared machines.

Furnace completions carry already-applied facts to the original local
Charter/Vow/Proof-of-Play consumer once. Dedicated/joined completion introduces
no monetary consumer. Piston-use and expired-keg challenge facts retain their
original frequency and gates. Local blast raw hits and exact chest closures
are recorded per detonation, then consumed in order through armour/i-frames
and parrot dismount; joiner damage still lands immediately on the server.
Critical facts reserve count and actual owned bytes before mutation; full
queues defer furnace input/fuel and expiring fuses rather than losing effects.
Cosmetics may coalesce within the documented bounds.

Manual construction pauses before consuming pace/materials if any actual
rotated target or final plaque is absent, or restored dimensions/coordinates
are malformed. NPC-commissioned anchors are excluded from the generic sweep;
`process_builder_commissions` remains their sole every-tick owner. Previously
the generic sweep could double-advance/remove such an anchor before its
commission observed completion. Dedicated NPC commissions/village population,
joined quest interaction and chest auto-collection remain separate limits.
No save/wire field or default/policy gate changes.


## 14. Bloom (living world), as built (S1, 2026-11-08)

Source of truth for intent: `docs/superpowers/specs/2026-11-08-living-world-tier1.md` §1. This is what slice S1 built.

`game/engine/src/bloom/` works out, on each client, how alive each region (one chunk column) near the local players is.
It is presentation: it reads the world, the ECS and player positions, and writes nothing. The `BloomField` has no wire
packet, no save field and no sim-lend `SimSystem`, and the authority never reads it. Since Tier 3 S1 (2026-11-17) the
rule that changes what a place gives is the Places system in `places/` (§16.13), which measures its own Life from the
world and is a `SimSystem` of its own; colour, sound and particles stay this module's. `GameState.bloom: BloomField` is ticked once per logical tick from `GameState::tick` in
single-player, on a host and on a joined client (call site in `game_loop.rs`, body in `bloom/glue.rs`), and reset in
`reset_for_world_change`. The dedicated server's own field is not part of S1.

Modules: `kinds` (which blocks are alive, kind bits), `eco` (the life term from a tally of columns), `scan` (reads a region's
chunk sections directly), `natural` (the natural top of a touched region by regeneration into a world twin), `people`
(co-presence, Feast, Commons), `level` (target, easing, stage words), `probe`, `field` (`BloomField`).

- Life term: each column's top block is LIVING (1), NATURAL (0.8), SOIL (0.4), BARE (0) or BUILT (placed, left out). Natural
  means it matches what worldgen left (same block, same height) or is snow cover. Kinds are collected by walking each column
  down through living and non-solid cells. `eco = cover^0.7 (0.5 + 0.5 div) wall mono`.
- People term: `P = 1 - (1-c)(1-f)(1-k)`; a lone player adds nothing.
- `target = 1 - (1-eco)(1-0.7 P)`, floored at 0.6 in creative. The level eases (fall 2400 s, rise 360 s, times the world's
  time scale). A newly scanned region starts at its target (or an authored initial level).
- Budget: 4 regions scanned per tick (oldest first, nearest first when never scanned), one natural-top regeneration per
  tick, a passive-wildlife census every 20 ticks. People (villagers, peddlers, knights) and hostiles are not wildlife.
- Read API: `level_at(x, z)`, `grid_around(cx, cz) -> (16x16 levels, origin_x, origin_z)` (unknown 0.6), `add_probe`,
  `remove_probe`, `probe`, `set_probe_goal`, `set_time_scale`, `set_initial_level`, `note_feast`, `set_feast_markers`,
  `set_commons`, `world_summary`.
- `ChallengeEvent::PlaceWentGrey` (unit variant, wire mirror, `matches`, task label, lint name) fires once when a known region
  has level and eco under 0.25, after a 60 s grace, and never in a trial arena or on a joined client.
- Known limits: a joiner reads sections as the chunk push delivers them, so a half-pushed region can read low for a moment
  (the slow fall hides it); grass-only plains with no trees or animals read 0.57. The Feast and Commons inputs are fed since S3 (§15).

## 15. The Feast and Commons (living world), as built (S3, 2026-11-08)

Source of intent: `docs/superpowers/specs/2026-11-08-living-world-tier1.md` §3 and §4, which carry the full as-built notes. In short:

**Blocks.** `FEAST_TABLE` (373), `FEAST_MARKER` (374), `COMMONS_STONE` (375). All solid, in the creative inventory, `/give feast_table`
and `/give commons_stone`. The table's cloth top is texture layer 511 (the last free layer: the atlas is now exactly the 512
device floor); the sides reuse the plank layer; the marker reuses the table's layers; the Commons Stone is cobblestone with a grassy
top. Recipes: Feast Table = three planks (any species) over a stick, a loaf and a stick (`PPP / SBS`); Commons Stone = eight
cobblestone round one sapling of any species. A Feast Marker breaks into a Feast Table. Save layout revision 5 (format 61) and
protocol 97 (Spec 02, Spec 04).

**The Feast.** Using a Feast Table while holding a stack shares the WHOLE stack among its guests (`feast.rs`, one rule for every
path): other players within 48 blocks and villagers or peddlers within 32 (the nearest 12), the holder never a guest. The share
splits evenly, the remainder going one apiece to the nearest guests. A player guest's share is dropped as a real item at their
feet; a villager's is used up. With no guest nothing happens and nothing is taken ("A feast needs guests. Bring friends, or find a
village."). The table becomes a Feast Marker whose `block_meta` byte is the guest count (0-255; every `block_meta` consumer is keyed
on its own block id, so none reads it for this block). Using a marker toasts "The Feast of <Name>, N guests." (name from the
column, two short word lists). Local holders fire `ChallengeEvent::HoldFeast`.
- Single-player and a host's own seats gather guests from the other local seats, the joiners the host draws and the ECS villagers
  (`feast_client.rs`).
- A joiner sends the ordinary `UseBlock`; the authority (`hosted_server/feast.rs`, `serve_feast`) gathers guests from its present
  and alive players except the holder (a lent host's own seats included) and its ECS, spawns every player guest's drops, converts the
  table and broadcasts the change. The pay is the whole stack the server's copy of the joiner's window holds in that slot, believed
  within the existing believed-pay bound when it holds less.
- **Not cheap to repeat (Tier 2 S1, closing review L4).** The stack must be food (`Item::food_value`, the rule eating uses) and
  hold at least four ("A feast needs at least four things to eat."), and a 16 x 16 column that has feasted on the current
  night-calendar number cannot feast again until the next one ("This place has feasted today."). The day record is
  `World::feast_days`, authority-side and unsaved. One function (`feast::hold`) gives both refusals on every path; joiners get them
  as `ItemNote::NeedsFood` (31) and `ItemNote::FeastedToday` (32).
- A Plan (animated build) that skips a Commons Stone or Plot Marker cell because the placement rule refuses it no longer eats the
  item: when the build completes (`plan::complete_build`) the skipped items spill as ground items one block outside the build's
  lowest-XZ corner (`plan::spill_leftovers`), on every path.
- Every client that sees the table become a marker (its own act, the authority's on a lent world, or a received block change) plays
  confetti and calls `BloomField::note_feast`; markers also feed the lasting floor each second.

**Commons.** The footprint is a Plot's (marker +-16). Placing a Commons Stone over any Plot, or a Plot Marker over a Commons, is
refused ("This land is claimed.") on the local path and in `validate_block_edit` for a joiner. Commons areas are found by scanning
loaded chunks whose maintained `has_commons` counter is set; nothing stores them. Anyone may build in a Commons and anyone may
break the stone. `ChallengeEvent::ClaimCommons` fires locally on placement. The bloom `k` term and the doubled co-presence rate
read the same areas.

**Commons protection (Tier 2 S2, 2026-11-09; supersedes decision D10's "no protection").** The world now records who placed a
block (`authorship`, Spec 02 "Who placed a block is saved"). Inside a Commons footprint a block can be broken (or built over) only by
its author: the local break arm, beside the Plot check, refuses with the toast "Someone else built this." and the authority's
`validate_block_edit` refuses a joiner's edit (`EditRefusal::SomeoneElsesBuild`, host-internal, not on the wire) and sends the
authoritative block back as for `ForeignPlot`. A block with no recorded author (natural, placed before this build, a guest's) is free,
creative bypasses, and the message never says who. Blasts, pistons, fire and falling blocks are not stopped. Building over a block or using a tool or bucket on it counts as breaking it (the local place and use arms ask the same rule the authority does), the Commons Stone itself is anyone's to remove, and a block that falls or is pushed by a piston lands with no author (free to anyone). A Plan's plaque is left out rather than put over another author's block, and an NPC commission hands the materials of any cell it skipped back to its commissioner. A Plan or a Builder
commission stamping over another author's block in a Commons skips that cell, as it skips a claim (the item goes to the leftovers
spill), and its plaque goes on the first free cell above. Whoever starts a Plan build is its author (a seat's key; a commission's
commissioner): the key is kept beside the anchor and saved with the world's authorship. The bloom `b` term (below) reads the same
table: `n` = distinct recorded authors of placed blocks in a region (capped at 8), `b = 0` for n < 2, else `1 - exp(-(n-1)/2)`, and
`P = 1 - (1-c)(1-f)(1-k)(1-b)`. It is read when the region is scanned. Only a machine that owns the world has the table; a joined client
is told the count per region it holds (`RegionPeople`, protocol v100, counts only) and reads `b` from that with the same formula.

**Lived days, nights slept and Worn Paths (Tier 2 S3, 2026-11-09).** The world keeps, per bloom region, how it has been used (Spec 02 "Layout
revision 6 and the use record"), on the machine that owns the world and never on the wire or on screen per person. *Lived days:* a world-level
counter goes up by one the first time a player is present on a new world day (the night calendar's number), so an idle dedicated server, `/time` or a
bed that skips the night cannot age a place; a region counts a lived day once however many players pass through it, and a sleeper counts as present in
the bed's region. *Nights:* both sleep paths (the authority's `serve_sleep`, after a successful judge; the local bed arm, before the clock jumps to
morning) add one night to the bed's region, once per night per region (`last_night`). *Presence* is noted about once a second from every present,
living body (a dead joiner is not present). *The bloom `u` term:* `u = 0.6 (1 - e^(-(days + 2 nights)/10))`, only where the region holds at least 16
placed blocks (counted on the scan cadence, `Chunk::placed_count`), faded linearly to 0 between 14 and 28 lived days since the region was last used;
`P = 1 - (1-c)(1-f)(1-k)(1-b)(1-u)`. A joined client has no use record; it is told `u` (times 255) per region it holds and reads that (`RegionPeople`, protocol v100).
*Worn Paths:* a footfall is a body on the ground, standing on a Grass block, entering a cell it was not in at its last grounded sample (standing
still, or jumping on the spot, makes none: the body's real `on_ground` and a solid block under its feet are both needed); sampled every tick. At 24 footfalls the cell becomes a Worn Path (block 376, dirt textures, breaks like dirt
and drops dirt, not placed, never reverts to grass, kept out of the creative inventory; a pick-block gives dirt). The partial counts are a runtime map
(capped at 16,384 cells, least recently stepped forgotten first); off in creative; on in trial arenas. Bloom classes a Worn Path column apart
(`TopClass::Path`): left out of the cover average like built ground and, unlike built ground, not counted as built in the wall term (whose denominator is every
column), so a road is neither bare nor life, a village of roads is not "walls", and walking a ring of paths never lowers the village's bloom.

**Blight (Tier 2 S8, 2026-11-09).** A big field of one crop is fragile; a child's first patch or a mixed field never is. In `growth::tick_growth` (the farming pass, once per growth pass, about every 5 s), the crops the pass collects are counted by kind per region (a chunk column, farmed crops only: a mature flower counts only on tilled soil, so a wild meadow is not a field). A region with at least 64 crops of which at least 90% are one kind is a monoculture. Each crop of that kind that would grow this pass rolls a position-and-tick hash (the sapling pattern, no RNG state, replay-stable) and 1 time in 40 becomes a **Blighted Crop** (block 377) instead. A Blighted Crop remembers its crop kind in `block_meta`; on each later pass it tries each of its four horizontal neighbours at the same height, and a neighbour that is a crop of the same kind blights 1 time in 8 (rolled per source and direction), whatever the region's mix now is. A crop blighted this pass spreads from the next pass. Spread works from at most 512 Blighted Crops a pass (the list sorted, a window that moves on each pass past the cap). The planted crop's placed bit and author are cleared, so it is nobody's. A Blighted Crop never grows, breaks to nothing with no work credit (`break_drops::yields_drops`), is not a crop to bone meal or fertiliser (nothing is used up) and is not an item. Bloom reads its column as bare (0), neither life nor built. Off in creative (`PlayMode::Creative`) and while a Trial runs in the host client (`World::trial_running`, written each tick from the scenario, a pending launch or an active race); a blight already standing stays, and is pulled up by hand.

**Site Boards and crew moods (Tier 2 S7, 2026-11-09).** A Site Board (block 379, three planks of any wood between two posts of sticks three high; an axe breaks it; `/give site_board`) is a crew's job list. Right-click opens a small window: up to eight tasks, each a job picked from twelve (plant trees, build walls, build a roof, dig a well, light the way, make a garden, bring food, gather wood, clear the ground, build a bridge, fence the animals, decorate), a tick box and a Remove button each, and an "Add a job" picker that is replaced by a note when the board is full. There is no free text anywhere (T9): a job is a number with our words, so nothing a player writes can appear on a board. Anyone may add, tick or take off any task, in any play mode, on any land; the list belongs to the block and goes when the block does. Ticking a task to done lifts the board's region with a short people surge (the Feast surge path with two guests: a little confetti and the people term), at most once per board per world day, so ticking and unticking over and over lifts nothing more; unticking never touches bloom. A single-player seat, a host's seat and a joiner all use the one rule (`site_board::use_board`); a joiner asks the authority and is shown the answer as the board's list (Spec 04 v100). A joiner's own bloom does not surge from a board tick (it hears of the list, not of a feast; S10). Crew moods (T10) are presentation only: every two seconds a client looks at the nearest villagers (at most 24, within 32 blocks of a camera) and, about one in six for each, draws a mote at their head: confetti where a Feast surge is running, a green poof where the place is Alive (level 0.7 or more), a grey puff where it is Grey and still; Stirring and Waking up draw nothing. It reads the client's own bloom field and villagers (a joiner's are the mirrored ones), is chosen by a hash of the villager and the beat (no random state), spawns particles only and changes nothing in the simulation. See Spec 02 "Layout revision 8" and `docs/superpowers/specs/2026-11-09-living-world-tier2.md` §7.

A controller scrolls the open Board with the right stick or D-pad and closes it with B. These presses belong to the viewing seat, even on the closing frame. They cannot drop items, open the inventory or change the player's aim behind the Board. A keyboard player can close it with the inventory key. When an open bridge job has drawings, X opens or closes the comparison, D-pad left and right choose a drawing, and LB and RB change its length. These preview choices belong only to the viewing seat. Y selects a job on an editable board. Use up or down to move the focus and A to tick the visible job, or Y to return to reading. If the displayed task changes, a new confirmation is required. Adding and removing jobs still take pointer input.

**Joiners' Plots, last seen and succession (Tier 2 S5, 2026-11-09).** A verified joiner who places a Plot Marker owns the Plot (the same 33 x 33 as a seat's, in its npub); a guest's marker stays a plain block. The claim rules are a seat's: no overlap with another owner's Plot or with a Commons, and no per-player limit. The local break and place arms treat an npub-owned Plot as another player's land, creative bypassing as always. The authority notes when each Plot owner was last in the world by the **wall clock** (a stamp about every minute while they are present; the world's own days are not used, since a dedicated server runs about 72 of them per real day and sleeping skips more). On each new world day, and once after a load, a Plot whose owner was last seen 60 real days ago or more **passes on**: the Plot is released, its Plot Marker becomes a Commons Stone (a real Commons, 33 x 33 on the same ground), and the owner's authorship inside the footprint is cleared, so the blocks stay but anyone may take them and the village can tend the place. A seat's Plot (the household's) never passes on. An owner in the world at the check is never passed over; an owner the table has never recorded is stamped that day, so an upgraded world passes nothing at once. The first time a local seat walks into such a Commons, Satoshi says: "Someone built this and moved on. It's the village's now." (a toast, once per seat per session; joiners get none). Last seen is never shown, never sent and not in an exported world. See Spec 02 "Last seen and passed-on Plots".

**The Commons Shelf (Tier 2 S6, 2026-11-09).** A shared shelf, block 378, opened and used exactly as a chest (27 slots, no owner, no lock, anyone may put or take, a hopper above or below it moves items, a break spills the contents and drops the shelf) and craftable as three planks (any species) over a wood chest between two sticks (`PPP / SCS`, 2 x 3, anywhere on the grid; the Feast Table has a loaf at the centre and nothing else uses a chest there). It may be placed anywhere and counts towards bloom anywhere. Its state is one byte in `block_meta`: fill (the share of its 27 slots holding anything, 0..=127, rounded) and a looted bit. The shared machine phase (`shelf::tick`, run by the dedicated server, a lending host and the standalone game alike) keeps the byte true to the contents; a joiner never computes it. **Looted:** a shelf whose world day began at least a quarter full (fill 32 or more) and whose fill is now half of that or less is marked looted; it stays looted until it is half full again (fill 64 or more), and the day's baseline becomes the restocked fill when the mark clears so a shelf near half full cannot flap. The "world day" is the machine tick counter's 24,000-tick day, and a shelf's day-start fill is the first fill the sweep saw that day (never saved). **Bloom:** `s = 0.5 x (the fullest shelf's fill / 127)` over the region (a chunk column; every height) is a sixth factor of `P`; a looted shelf in the region multiplies the region's target by 0.8 (before the creative floor, so creative stays vivid). Both are read by every client from block and meta alone (`shelf::region_terms` during the region scan), so a joiner's bloom has them with no authority summary. Probes (Trial place goals) read no shelves.

**Plan build counts and the plaque (Tier 2 S4, 2026-11-09).** The world counts, per Plan design (its content hash), how many times it has been built
and how many builds descended from it (Spec 02 "Plan build counts"), on the machine that owns the world, never on the wire and holding no
identities. Every completed build counts: `plan::complete_build` adds one to `built` for the Plan's hash and one to `built_from` for each *distinct*
earlier hash in its derivation chain (its own hash excluded, a repeat counted once). Both completion seams reach it, so a player's build (survival or
creative, `sim_machines::tick_construction`) and an NPC commission (`builder.rs`) count alike on every path; a cancelled, refunded or still-running
build never reaches it and counts nothing. *The plaque* (`plan_ui::show_plaque_dialog`) gains a lineage line from what it already carries ("From a
Plan by npub1abc…, after Hut, Cabin", or "A local Plan" when the Plan's own author is empty, ", after" listing the earlier Plans) and, on the
machine that owns the world, a counts line ("Built 3 times in this world." and, when others descend from it, "2 more were built from it."; singular
"Built 1 time" and "1 more was built from it"; no line for a design with no count, such as a plaque from before the counts). It never names who
built anything. A joined client's plaque shows the lineage only, because the table is not on the wire. `PlanBuilds::ideas_total` gives the world
totals (designs built, builds) for the S9 panel's "ideas" line.

**The grown-up panel's four terms and Satoshi's gardener lines (Tier 2 S9, 2026-11-09).** No save, block or protocol change. *Terms:* `bloom::world_terms(field, plan_builds)` (module `bloom/terms.rs`) is the one pure function behind both the F3 panel and the dedicated server's `ConsoleSnapshot.world_bloom`: **life** is the mean eco over the measured regions, **ideas** is `PlanBuilds::ideas_total` (designs built at least once, total builds), **people together** is the mean `P` read through the field's own `P` (so every term of `P`, including later ones, flows in) and **time** is the mean `u` over the measured regions that have a use record (`BloomField::mean_lived`; a region with a record but too few placed blocks counts as 0). World totals only; nothing per person. *Panel* (`tally_ui::bloom_rows`): the rows run Bloom (mean level), Life, Ideas ("4 designs, 11 builds"), People together, Time, Places measured; Time shows an em dash when no place has a record. A joined client holds no Plan-build table and no use record (the host does), so it shows the em dash for Ideas and Time and what its own world copy gives for Life and People (its `b` and `u` are 0 until S10). *Snapshot:* `BloomFigures` gains `ideas_designs`, `ideas_builds` and `time_permille` (all `serde(default)`, so an older snapshot still parses and an older reader ignores them); `life_permille` and `people_permille` now come from the same function. The console site does not read `world_bloom` and was not touched. *Gardener lines* (`gardener_lines.rs`, shown as a "Satoshi:" toast): standing on a Worn Path ("A path! Feet wore that in. Places people use get paths.") and a Blighted Crop within 4 blocks and 2 up or down ("That crop's gone grey. A field of just one plant gets sick easily. Try mixing in other plants."), each once per local seat per world session (the record is cleared with the bloom field when a world is left). Checked about once a second from the client's own world copy, so a joiner hears them too; skipped while another toast is showing (the sight is tried again a second later, never lost), when the seat is dead and inside a trial. The passed-on Plot line is S5's.


## 16. Living World (act two)

### Early Survival and animal handling (0.3.2)

The first controls card and Pause → Controls offer the Survival field guide. Satoshi's Survival gift explains crafting a Hearth. An overlap refusal identifies a village or another Hearth and gives cardinal spacing. In a world with no pace a Hearth is an ordinary block, and the first one placed in a visit says so, to local and joined seats alike (`places::hearth::no_pace_line`). The field guide ends with the Town and its Great Works. Hearth requests explain what to plant, which pairs of animals count and how to stock a kitchen.

Breaking tall grass rolls one primary drop per tuft. Two outcomes in eight give wheat seeds, one each gives corn seeds, a carrot or a potato, and the other three give tall grass. Harvesting a mature field crop or flower clears its cell above the original soil. Papyrus keeps its regrowing root.

Wooden fence posts connect across wood species, to gates and to solid faces. Ground animals cannot automatically step onto a fence or shut gate. An open gate allows passage. A tethered goat cannot begin or finish a ram. A held Use press cannot attach then release the same Lead. Above three blocks the animal quickens its pace towards its anchor. Past eight horizontal blocks the Lead snaps and drops. A player with a tethered animal within four blocks of a fence post can transfer its existing Lead there with an empty hand or another Lead at zero inventory cost. A local observer sees the rope between the animal and its handler or post.


The game is a two-act world. Act one is survival (§1 to §13). Act two is making places come alive: planting, building together, feasting, sharing and tending. This section is the rules-at-a-glance for act two. Each subsection names its module and the tier-spec section that carries the design and the full as-built notes. Tier 1 shipped as v0.2.30 and Tier 2 as v0.2.31. Tier 3 S1 to S5 build Places, standing, the Works and the Bloomery, and S6a lets a local seat take a copy of a Plan from a plaque (§16.13). On journey-spec (Tier 3 through S9, Great Works, merged at protocol 113; S9 was built as 111 on `tier3-s9`) the engine uses protocol 113 and save format 86 with 69 `WorldSave` fields and layout revision 17. The last block id is 392 (the Ribbon) and `SimSystem::COUNT` is 31 (Tier 3 S9-3's `Works` at index 30). (Corrected 2026-12-06: this line had kept protocol 105, save format 77 and block 384 from S5.) The Tier specs are `docs/superpowers/specs/2026-11-08-living-world-tier1.md` (T1) and `docs/superpowers/specs/2026-11-09-living-world-tier2.md` (T2). The longer as-built prose is §14 (bloom) and §15 (everything else). The Grey Quarry, the one act-two trial, is §8b.3a.

**Hard lines (they bind every item below).**
- Bloom belongs to a place, never to a person. No bloom figure, author, use record or last-seen time is ever shown per person or sent as a name.
- There is no per-child score. The child's dashboard is the world itself: colour, birdsong, pollen, fireflies, villagers' moods.
- Adult figures are the Tally and the world-bloom terms, behind Settings, "Grown-up panel (F3)", off by default.
- Nothing in act two is convertible into money, and no act-two surface frames play as pay.
- Bloom colour is presentation. It changes colour, sound and particles, and the authority never reads it. What a place gives (the Tier 3 turn, §16.13) is decided by the Places system in `places/`, from the world, and is about a place, never a person. Revised 2026-11-17 by Tier 3 J1 and J18 (Tier 3 spec §12). The Tier 3 lines, which bind every slice:
  1. The turn belongs to a place, never a person: capacity, progress, Life and every freedom are properties of a Place. No turn score, contribution count or rank. The host keeps, on its own machine only, the working figures it needs to judge a deed; they are never shown or sent, are dropped on export and are not a score.
  2. Standing is a yes or no per place, shown only as names and never with a number, and it never leaves the world.
  3. Nothing is convertible: no freedom, stage or standing can be traded, sold or turned into anything.
  4. The Hearth is the authority on a place's state. A client's colour is its own impression, so a place can look alive at its edge while the Hearth says quiet; a quiet place gives nothing, whatever colour a client shows.
  5. Adult figures stay behind the Grown-up panel and stay about the world.
  6. (Great Works, Spec W §5.) No number about a person, anywhere. A Great Work's plaque is a record of named deeds at one Work ("Chose it", "Laid the <stage>", "Set a keystone", "Grew the garden", "At the raising"), shown only at that plaque to someone who opens it in that world: names and no number, a person once a line. The working figures that judge a deed (cells laid, columns planted, columns grown) stay on the host's machine, are never shown or sent, and are cleared when the step ends. Field 69 holds keys, never names. A hung Ribbon shows its giver's name to anyone who uses it in that world (`works::plaque::ribbon_text`). Thanks are picked from the Work's parts, with no free text. Garlands are never saved as a number, and never a number about a person: a joined plaque reply carries a capped count about the Work (at most `GARLANDS_DRAWN`), sent only for drawing the garlands and never shown as a number. A fork, an export and an archive import drop the names, thanks and Ribbons. A Work Plaque and a Ribbon are never items.

### 16.1 Bloom: terms and stages

Module `bloom/` (`field`, `eco`, `people`, `level`, `natural`, `scan`, `present`, `probe`, `terms`, `kinds`, `glue`). T1 §1 and §2; T2 §1. Detail: §14.
- A **region** is one chunk column (16 x 16 blocks, all heights). A client tracks the regions within 8 chunks of its local seats (about 289), re-scanning 4 a tick (`SCANS_PER_TICK`).
- Life term `eco = cover^0.7 x (0.5 + 0.5 x div) x wall x mono`. A column's top block is living (1.0), natural (0.8, it matches what worldgen left), soil (0.4), bare (0) or built (a placed non-living block, left out). A Worn Path is left out like built ground; a Blighted Crop is bare. A natural cliff, desert or rock never reads grey: the natural top comes from regenerating the column into a throwaway twin world (`bloom/natural.rs`), at most one regeneration every 4 ticks, with a 2,048-region cache (v0.2.32).
- Monoculture: 24 or more crop cells with one family at 85% or more multiplies `eco` by 0.6.
- People term `P = 1 - (1-c)(1-f)(1-k)(1-b)(1-u)(1-s)`: co-presence `c`, Feast `f`, Commons `k`, built-together `b`, lived-in `u`, tended shelf `s`. A lone player adds nothing (absent, never a penalty).
- `target = 1 - (1-eco)(1-0.7P)`, so people can lift even a grey place, to at most 0.7. Creative floors the target at 0.6. A looted shelf in the region multiplies the target by 0.8 first (§16.8).
- The level eases to the target: falling with time constant 2400 s, rising with 360 s ("slow drift, fast recovery"), scaled by the world's `time_scale`.
- Stages are words, never numbers: under 0.25 "Grey and still", under 0.45 "Something's stirring", then "Waking up", and "Alive" once a trial's `at_least` has been held long enough. `ChallengeEvent::PlaceWentGrey` fires once when a region's level and `eco` are both under 0.25, after a 60 s grace, never in a trial arena or on a joined client.
- Presentation (`bloom/present.rs`): colour grade below 0.45 (desaturates, cool cast) and above 0.75 (warmer, a little richer), grass sway (none at 0.3 or below), birdsong and insects (nothing below 0.3; the interval is 60 s at 0.3, 35 s at 0.45 and 20 s at 1.0), pollen by day and fireflies by night (none below 0.45).

### 16.2 The Feast

Modules `feast.rs`, `feast_client.rs`, `hosted_server/feast.rs`. Blocks `FEAST_TABLE` 373 and `FEAST_MARKER` 374. T1 §3; T2 §9 (S1). Detail: §15.
- Recipe: three planks (any wood) over a stick, a loaf and a stick (`PPP / SBS`).
- Use a table while holding a stack: the whole stack is shared out among the guests, and the table becomes a Feast Marker whose `block_meta` byte is the guest count. A marker breaks into a table.
- Guests: other players within 48 blocks (`PLAYER_RADIUS`) and villagers or peddlers within 32 (`VILLAGER_RADIUS`, the nearest `MAX_VILLAGERS` = 12). The holder is never a guest. With none, nothing happens and nothing is used up.
- The stack must be food (`Item::food_value`) and hold at least `MIN_FOOD` = 4. A 16 x 16 column that has feasted on the current night-calendar number cannot feast again until the next one (`World::feast_days`, unsaved).
- A player guest's share drops at their feet; a villager's is used up. The marker's name is "The Feast of <two words>", drawn from the column.
- Bloom: a surge `1 - exp(-g/3)` that fades over 1200 s, and a lasting floor of `0.15 x (1 - exp(-g/3))` per marker, capped at 0.3 for a region.

### 16.3 Commons Stone and the Survival-only break rule

Modules `commons.rs`, `authorship.rs`. Block `COMMONS_STONE` 375. T1 §4; T2 §0 (T5), §2.1. Detail: §15.
- Recipe: eight cobblestone round one sapling of any species.
- Footprint: the same 33 x 33 as a Plot (marker +-16, `plot::PLOT_HALF_EXTENT`). A Commons and a Plot may not overlap, either way round ("This land is claimed."). Commons areas are found by scanning chunks whose maintained counter says they hold a stone; nothing else stores them.
- Anyone may build in a Commons. A block built there can be broken (or built over, or have a tool or bucket used on it) only by its author. The refusal is "Someone else built this." and never names the author.
- **Survival only.** Creative bypasses the rule, on the local path and on the authority (`remote_authored_allows` checks `play_mode.is_creative()`).
- A block with no recorded author (natural, placed before Tier 2, a guest's) is free. The Commons Stone itself is anyone's to take down. Blasts, pistons, fire and falling blocks are not stopped, and a block that moves lands with no author (revised by Tier 3 S2, 2026-11-17: a piston or a fall carries the author to the new cell; Tier 3 §7.5).
- Bloom: `k` = 0.1 where any Commons overlaps the region, and the co-presence rate doubles.

### 16.4 Block authorship

Module `authorship.rs` (`AuthorKey { Local(seat), Npub(String) }`, `Authorship`, `SavedAuthorship`). T2 §2; Spec 02 "Who placed a block is saved".
- The world records who placed a placed block: a per-chunk sparse map from cell to a key in a world table (`WorldSave.block_authors`, field 57). A guest (no verified key) is anonymous. At most 4096 entries a chunk and 65,535 keys.
- It lives on the machine that owns the world. It is never sent on the wire and never shown per person. Exports and imports drop it; only a handover copy carries it, with seats neutralised.
- Every placed-bit clear clears the author, and a block that becomes air loses its entry. A block that a piston or a fall moves is the one exception: it carries its author to its new cell (Tier 3 S2, T §7.5; at Tier 2 it landed anonymous). Readers: Commons protection, bloom's `b`, succession, and from Tier 3 S2 the guest rule and the Built and Tended deeds (Tier 3 §7.2, §7.5).
- `b`: `n` = distinct recorded authors of placed blocks in the region, capped at 8 (`MAX_COUNTED_AUTHORS`). `b = 0` for fewer than two, else `1 - exp(-(n-1)/2)`.

### 16.5 The use record and Worn Paths

Modules `use_record.rs`, `path_wear.rs`. Block `WORN_PATH` 376. T2 §3; Spec 02 "Layout revision 6 and the use record".
- Per region the world keeps `RegionUse { days, last_day, nights }` (`WorldSave.region_use`, field 58). A **lived day** is a world day (the night calendar's number) on which a player was present, so an idle server, `/time` or a bed cannot age a place. Presence is noted once a second (`PRESENCE_PERIOD` = 20 ticks). A sleeper in a bed counts a night for the bed's region, once per night.
- `u = 0.6 x (1 - exp(-(days + 2 x nights)/10))`, only where the region holds at least 16 placed blocks (`MIN_PLACED`), faded linearly to 0 between 14 and 28 lived days since the region was last used.
- A **footfall** is a body on the ground, on a Grass block, entering a cell it was not in at its last grounded sample (standing or hopping on the spot makes none). Sampled every tick. At `FOOTFALLS` = 24 the cell becomes a Worn Path. Partial counts are runtime only, bounded at 16,384 cells. Off in creative.
- A Worn Path is not "placed" (no author), breaks like dirt and drops dirt, never turns back to grass, and is kept out of the creative inventory. Bloom treats a road as honour, not damage.
- The [Millrace return walk](../testing/millrace-paths.md) exercises this on both banks with the bridge and old pier still broken. A visitor can see the dirt strip in the saved terrain after a restart. The strip carries no name, date, direction of travel or count. Sand, stone and timber interrupt it. A lone patch of dirt need not have come from walking.

### 16.6 Blight

Module `blight.rs`. Block `BLIGHTED_CROP` 377. T2 §8.

The local view in ordinary Survival gives a crop reading while the player
aims with a hoe selected. A mature crop shows that it can be harvested.
Wild flowers have no reading. A blighted plant suggests clearing and
mixing the next planting. A visitor sees a young plant's name and stage
without a forecast. Locally, growing plants use the same effective light
threshold of nine and irrigation check as the growth pass. Rain counts
everywhere. Otherwise a water cell up to four blocks away in each horizontal
direction, level with the plant or one cell lower, supplies the boost.
The reading changes no blocks, wear, permissions, messages or saved data.

- In the farming pass, a region (chunk column) with at least `MONO_MIN_CROPS` = 64 farmed crops, 90% or more of one kind (`MONO_SHARE_PCT`), is a monoculture. Each crop of that kind that would grow rolls a position-and-tick hash and 1 time in 40 (`BLIGHT_ONE_IN`) becomes a Blighted Crop. A child's first patch or a mixed field never blights.
- A Blighted Crop remembers its kind in `block_meta` and spreads to a same-kind horizontal neighbour 1 time in 8 (`SPREAD_ONE_IN`) per pass, whatever the region's mix. At most 512 blighted crops spread per pass.
- It never grows, breaks to nothing, takes no bone meal and is not an item. Bloom reads its column as bare. Off in creative and while a trial runs.
- It looks ash grey and stunted: half size (0.5 wide, 0.45 high), on half-grown wheat's texture (the atlas has no free layer) greyed in the plant shader (`mesh::GREY_FLAG`, Spec 03 §7.5a), so it stands out from a healthy field of any stage, by day and by torchlight.

### 16.7 Plan lineage and counts, succession

Modules `plan_builds.rs`, `plan_ui.rs`, `succession.rs`. T2 §4 and §5; Spec 02 "Plan build counts" and "Last seen and passed-on Plots".
- Per Plan design the world counts builds and builds descended from it (`WorldSave.plan_builds`, field 59), on the owning machine, with no identities. The Plan's plaque shows its lineage ("From a Plan by npub1..., after ...") and, on the owning machine, "Built 3 times in this world." It never names who built. The counts feed the "ideas" figure.
- Known gap (accepted, not fixed; S11b G3 re-check, 2026-12-03): since S11b G1 (S11-03 / R12) the counts kept under a titled original's own key move to the design's key when the last plaque of that original leaves (`plan_keep::retire_cell`), so a copy's plaque keeps the design's count. A world whose original plaque was broken before that build keeps its old count stranded under the original's key: nothing migrates it (it would need a save scan). An open copy window re-reads its count keys whenever the keep's bindings change (`plan_keep::cached_count_keys`, S11b G3b), so it follows a change of original.
- A verified joiner's Plot passes on to the village after `GONE_SECS` = 60 real days (wall clock) without the owner: the marker becomes a Commons Stone, the Plot is released and the owner's authorship inside it is cleared. A seat's Plot never passes on. Last-seen times are never shown or sent.

### 16.8 The Commons Shelf

Module `shelf.rs`. Block `COMMONS_SHELF` 378 (`ChestTier::Shelf`). T2 §6. Detail: §15.
- Recipe: three planks over a chest between two sticks (`PPP / SCS`). A 27-slot container with no owner and no lock.
- The authority keeps one `block_meta` byte: the low 7 bits are the fill (share of slots holding anything, 0..=127, `FILL_MAX`) and the top bit (`LOOTED_BIT`) says it has been looted. The shared machine phase `shelf::tick` keeps it true.
- Looted: the world day began at least a quarter full (`LOOTED_FROM` = 32) and the fill is now half of that or less. It stays looted until the fill is 64 or more (`RESTOCKED_AT`).
- Bloom: `s = 0.5 x` the fullest shelf's fill share in the region (`SHELF_WEIGHT`). A looted shelf multiplies the region's target by 0.8 (`LOOTED_TARGET_SCALE`) until restocked.

### 16.9 The Site Board and crew moods

Modules `site_board.rs`, `site_board_client.rs`, `site_board_ui.rs`, `crew_mood.rs`. Block `SITE_BOARD` 379. T2 §7. Detail: §15.
- Recipe: a column of three planks between two columns of sticks. Up to `MAX_TASKS` = 8 tasks, each one of twelve picked jobs. There is no free text anywhere (T9): a board would otherwise be a chat surface.
- Anyone may add, tick or remove a task (a seat in the stricter inventory mode reads the board and cannot edit it, Tier 3 S5). Above the jobs the board shows its Place's current asks as unticked rows and closed asks as ticked rows; they are not jobs and no click changes them (§16.13). Ticking a task done adds a short people surge to the board's region (two guests, `SURGE_GUESTS`) at most once per board per world day.
- Crew moods are presentation (revised 2026-11-17: they stay so; the Tier 3 turn, §16.13, does not read them or the `BloomField`): villagers near a camera show confetti where a Feast surge runs, a green poof where the place is Alive (0.7 or more) and a grey puff where it is Grey and still.

#### Comparing crossings

When a board has at least one unticked **Build a bridge** job, a single
**Compare crossings** section follows the job controls, including on a
full or read-only board. It holds two built-in drawings. A footbridge is
two strips of Oak Planks. A sheltered landing adds two strips of
Cobblestone, four Oak Log posts three blocks high and a four by three
oak roof over the first three rows. Length is adjustable from 3 to 12.
The list counts the pictured cells without guessing site costs.

Readers can compare, turn and inspect layers independently. No drawing
becomes an item, sends an op, copies another player's Plan, assigns a job,
spends anything or claims land. No text can be posted. The existing job
is the only shared or saved state. The comparison disappears when the
last outstanding bridge job is ticked or removed.

### 16.10 Joiners' people terms

Module `region_people.rs`. `RegionPeople` packet, protocol 100. T2 §10. A joined client has no authorship or use record, so the authority tells it per region the builder count (`b`) and a byte for `u`. Counts only, no identities, at most every 10 s per joiner.

### 16.11 The Tally and the grown-up panel

Modules `tally.rs`, `tally_ui.rs`, `bloom/terms.rs`, `console_snapshot.rs`. T1 §5; T2 §11.
- The **Tally** counts, for this session and this world, blocks mined, blocks placed, items crafted, smelts taken and vendor trades settled, plus the item stock in containers of loaded chunks. Runtime only: not saved, not sent, not per person.
- **World bloom** shows four named world terms: life (mean `eco`), ideas (designs built and builds), people together (mean `P`) and time (mean `u`).
- Both appear only in the F3 overlay when Settings, "Grown-up panel (F3)" is on (`GraphicsSettings.grownup_panel`, default off), and in `ConsoleSnapshot` on a dedicated server. Satoshi's gardener lines (`gardener_lines.rs`) speak for a Worn Path, a Blighted Crop and a passed-on Plot, once per seat per session, never about a person.

### 16.12 Not built

Seasons, patina, ruins, Plans moving between worlds and further act-two trials are not in the code. Later Tier 3 slices cover joined Crews, the blimp, upkeep and colour drawn from the authority's Life. Of the Great Works (built on `tier3-s9`, §16.13), the Lighthouse has a steady lamp-room signal while its projected beam remains deferred, "Raise it again together" is not built, and the Library's shelf is not built (its building, the Station and the Aqueduct are, §16.13). Villager behaviour, crop and mob health still do not read bloom.

### 16.13 Places and the turn (Tier 3 S1 to S5, S8a) and Open Plans (S6a, S6b-1, S6b-2)

Modules `places/`, `places_phase.rs`, `places_reads.rs`, `places_save.rs`, `places_edit.rs`, `places_wire.rs`, `places_client.rs`, `places_fed.rs`, `places_edge.rs`, `hearth_wire.rs`, `hearth_ui.rs`, `hearth_game.rs`, `hosted_server/hearth_view.rs`. Source of truth: `docs/superpowers/specs/2026-11-15-living-world-tier3-the-turn.md` (T).
- **Pace.** `WorldMeta.pace`, set when a world is made and never changed: 1 Sprint, 2 Steady (the default), 3 Saga; 0, no turn, for every older world and for Creative, flat, Workshop and trial worlds, except a trial that names one in `ScenarioTuning.world_pace` (First Hearth, Sprint, written at its fresh arena's creation by `place_trial::turn::set_trial_world_pace`; §8b.3b). No command writes it. It reaches a joiner in `WorldRules.pace` (protocol 102). T §2.
- **The Hearth.** Block 381, 8 cobblestone round 1 campfire, hand-placed. In a world with a pace, placing one restores a removed Place, becomes a village's hearth, or founds a Place over the 9 x 9 chunk columns round it (all heights), judged in that order by one authority function, `places_edit::judge`. A refusal reads "This land is claimed.", "This place has a hearth." or "This world can't hold another place."; a joiner with no verified key is told "Sign in to found a place.". Breaking the Hearth a standing Place names is for its founder (or a member of 3 lived days) while the place is Wild or Camp; others get "Only people of this place can change that.", "Not yet. New people of a place wait three days." or "This hearth belongs to the place now.". The Hearth is blast-proof, never pushed by a piston, never burnt and never moved by a Plan stamp. A broken Hearth makes its Place removed for 3 lived days, and placing a Hearth on the same column restores it. T §3.1, §7.5.
- **Villages.** Each worldgen village becomes a Place of its own kind, starting Wild, and a Hearth placed inside it becomes its hearth. T §3.2.
- **Life and the turn.** The authority scans an active Place (a living body in one of its 81 columns, outside Creative), reads its Life from the world (not from the `BloomField`), recounts its Food capacity every 1,200 ticks and steps each rung Short, Turning (four steps in words) or Plentiful. Food capacity comes from food crop kinds, animal kinds, a kitchen and a Feast. Working mills add Wood and Stone capacity, and working Bloomeries add Iron capacity. A quiet place cannot rise. A place nobody stands in holds steady. T §3.4, §3.5, §4, §5.1.
- **Freedom from hunger (`fed`).** A body standing in a live Place whose Food is Plentiful, whoever it is (the question never asks who): eating heals and feeds `ceil(1.5 x value)`, hunger drains every 1,200 ticks (600 outside) and health regenerates every 40 ticks (80 outside). Decided by the authority on every path (`boons_at`); a joined client predicts it from the Places it was told of. T §6.1.
- **When time is the only missing ingredient (v120).** On each active step, if a place is alive and has no asks, the authority checks the first material below Plentiful. When its capacity is at the material's ceiling and its need still exceeds supply, the Hearth names what is doing enough and says to give the place time. It clears as the need eases. A separate line explains when a machine still counts from stores. These two facts are transient and reach local and joined Hearth windows without adding a timer, progress value, deed or saved field. T §§4.7, 5.6 and 11.4.
- **Help at the Hearth.** Each of the current asks has one local suggestion. A quiet place can point to growing trees or crops, to the public use of a Commons Stone and to stocking at least half the slots of a Commons Shelf. Its benefits are suspended while quiet. Machine suggestions describe a working arrangement. The client never diagnoses a specific unseen store. There is no score, extra task or automatic action. The authority chooses the asks and only its quiet flag can show the quiet notice. The scrollable body keeps Done in reach. The footer uses Place on touch and the rebound Use control elsewhere.
- **What a player sees.** The Hearth window (opened with Use on a Hearth a standing Place names; it shows the stage, the five materials in words, what the place is short of, the roll, what a Welcome does where there is a guest to welcome, and, in a Town that could begin one, a line that its people could raise a Great Work: `hearth_game::could_begin_a_work`), a leaf on the hunger bar while `fed` applies, a toast "Entering <stage>" or "Leaving <stage>" at most once a minute, three Satoshi lines (first Camp, first slip, first walk out of a turned place) and a Places block in the Grown-up panel. T §11.4.
- **State and wire.** `WorldSave` field 64 `places` (Spec 02, layout revision 12); `SimSystem::Places`, run on every path every 20th tick (Spec 01 §4.1.3); packet 80 `PlaceState` and packet 82 `HearthView` (Spec 04 v102 and v105). A joiner hears of a place by a names-free 29-byte `PlaceView` (24 bytes until protocol 105, which added the Place's asks and its closed asks); the Hearth window goes only to the player who opens it.
- **The Works blocks (S3).** Block 382 `SAWMILL` (4 planks of any species, 2 sticks, 2 cobblestone and 1 iron ingot, shaped) and block 383 `STONE_MILL` (6 cobblestone, 2 iron ingots and 1 piston, shaped), each a powered consumer with a power device. A powered Sawmill checks every 600 ticks for an eligible tree and a chest below, directly or through one hopper. A powered Stone Mill on natural stone or deepslate puts cobblestone into the chest above every 100 ticks when it has room. Each holds against every blast, is never moved by a piston and does not burn (`places::protect::is_cell_keyed`). T §5.
- **A machine with enough in store.** The ordinary 24,000-tick output window still counts. After it, a loaded, powered machine with a real prior output may count at a recount while its own product blocks further production. The Stone Mill needs natural stone or deepslate and a full chest of cobblestone. The Bloomery needs a feed, enough fuel to finish the next ingot and a full chest of iron ingots. The Sawmill needs an eligible grown tree, only planks in store, at least half a chest of them and too little room for the whole next batch. Read the current grove. Gas Works are unchanged. Never advance a timer, take fuel, change a chest, stamp an output or count a machine twice for this check. T §5.6.
- **Reading a mill.** Aiming at a Stone Mill or Sawmill within reach shows one short condition above the crosshair. On the local authority this distinguishes a powered mill resting with enough stock from no power, missing natural stone or storage, a grove still growing and a batch that cannot fit. A joined seat can identify a missing chest or visibly unsuitable bed and otherwise points to the chest to check. Only an opened store shows its own space in the container window, using the visible slots. The Hearth alone reports the Place's capacity. T §5.6.
- **Standing (S2).** Every local seat, including an offline or split-screen player, has its own standing key. A remote player needs a verified sign-in for standing. The Hearth shows present guests eligible for a Welcome. A member can welcome one there. Places protect other people's authored blocks from guests and record deeds under T §7.
- **Plentiful materials (S3).** A held Wood, Stone or Iron block serves as the pattern when its class is free at the destination. The placement costs no inventory and its free provenance persists in the chunk record. The free voxel gives no break drop or rubber, and Plan builds price each destination cell. The Hearth names free classes and the HUD reports the first free placement once per seat per session. T §6.2, §11.2 to §11.4.
- **Building across a Place boundary.** Where the held material changes cost, a local Survival builder aiming at either adjoining row can see “Placing here uses no blocks” or “Placing here uses one block”. The face determines the destination. This preview covers simple full blocks placed into clear air from the main hand. It uses the ordinary cost rule and shares the mill’s in-reach hint space. It spends nothing and changes no toast. T §11.4.
- **Visiting builders.** A connected native visitor sees “Expect to use no blocks” or “Expect to use one block” along the same edge. Use only the received PlaceState and the existing joined free-placement prediction. Wait for the personal window and the first full PlaceState. Suppress the estimate for an already committed hand or a connection that cannot send edits. No membership, new request or new right. The host still refuses a stale free claim and accepts a valid paid claim as paid even if supply has since risen.
- **Quiet nights (S4).** A lively Hamlet or above blocks ordinary night spawning and hides bodies from hostile creatures. Hostile contact and hits are refused unless the body damaged a hostile within 200 ticks. A qualifying village skips raids and calls off a warned wave. A death there keeps the bag and off-hand. The chosen Hearth is tried at respawn, with the ordinary bed rule as fallback for missing dry ground, a lost Place or a second death within 200 ticks of a Hearth return. T §6.3.
- **The Bloomery and Iron (S5).** Block 384 `BLOOMERY` (6 cobblestone in the top and bottom rows of a workbench and, in the middle row, a copper ingot, a furnace and a copper ingot; cobblestone, not stone). It is a powered consumer and a Works block. Nobody fuels it by hand: it draws one fuel item at a time from an ordinary chest directly on top of it (any size, never a Commons Shelf), and puts its ingots into a chest or a Commons Shelf directly below (or below one hopper). It needs a Stone Mill within 16 blocks (each axis at most 16 and a straight-line distance of at most 16; the mill need not be powered). One iron ingot takes 400 ticks (20 seconds) of powered, fed, fuelled work with room below: 20 leaves make one ingot, ten planks six, two logs three and one coal twelve. It takes fuel, burns and counts time only while it can make an ingot. A machine counts as working for 24,000 ticks after its last ingot. Each working Bloomery adds 3 to Iron capacity and at most three count (9). In tests a played Hamlet at the Steady pace had an Iron need of 8 and took three Bloomeries to become a Village, a played Sprint Hamlet needed 4 and took two, and at Saga the need can stand above 9, so Iron cannot rise there until the need eases. In a Village, iron blocks, iron bars and track are free to place. Site Boards show the Place's current asks as unticked rows and closed asks as ticked rows until the next recount, and a board is read-only for a seat in the stricter inventory mode. Hover text: "Fuel goes in the chest above. Ingots come out below. Needs a Stone Mill within 16 blocks." (a local seat's first line reads "Bloomery — powered" or "Bloomery — unpowered", a joined seat's "Bloomery"). T §4.7, §5.4, §5.6, §6.2, §15.
- **Choosing a parent for a new Plan.** `PendingCapture::begin` remembers the matched Master in its original bag slot when the naming dialog opens. It checks the whole Plan, including its maker's mark and ancestors, at redraw and again at Confirm. A replacement with the same design hash can have a different history. If the original is missing or changed, remove the suggestion and record only the new capture's own link. A plaque copy remains ineligible. The choice lasts for this dialog alone.
- **Study a new drawing alongside a Master.** Before confirming a real capture, Compare drawings shows both building Plans at a common scale and origin. The comparison opens at the top of the capture card, with its controls and both drawings together. A new capture starts with the comparison closed. Turn both changes only the viewing angle. Layers narrows both pictures and the four counts to one height. Count a different material or orientation at a shared cell as one change. An addition or removal occupies only one side. Compare up to 1,024 cells on each side. Larger or invalid drawings keep the ordinary text. The comparison never alters the design, price, credit choice or paper. It creates no Plan or entry in a shared collection. Art and plaque copies cannot serve as a Master in this view.
- **Study two held Plans.** Inspect offers **Study** for two complete, developed Building Plans in different slots of the same local bag. Copies can appear on either side. The inspected Plan stays on the left. The first eligible partner in slot order appears on the right, with Previous and Next when there are more. Captions number the slots from one, starting with the hotbar. The drawings share the capture comparison's scale, controls and per-layer counts. Each must pass the ordinary body and block-state checks with unique cells, at most 1,024 cells and at most 1 MiB encoded. Art, latent prints and marker placeholders are ineligible. Study never resolves a marker, searches a private store or requests a Plan. Local, hosted, joined and web seats read only what they already hold.
- **Study lifetime and input.** Before the offer is drawn, bind the pair to both slots, their exact Plans including marks and ancestry, the seat and the sign-in. Recheck before each draw. Losing or replacing either item or changing the sign-in closes Inspect. A deliberate change of the right Plan starts a fresh view. The keyboard and pointer operate the first seat. Each seat can use its own controller, with X to enter or turn, Y for layers, and the D-pad for Plan and layer selection. Back, Escape or B returns to Inspect before leaving it. The window consumes gameplay input. No change to paper, authorship, sharing, claims, placement or the matched Master rule. No saved list or new source of copies. See [the study drill](../testing/plan-study.md).
- **Taking a copy of a Plan (S6a).** The world keeps a washed copy of the Plan behind every Architect Plaque (Spec 02, field 65 `plan_keep`; Tier 3 build plan S6; Spec B §2). A **local seat** (standalone, a host's own seats, split-screen, seat 0 of the web build) that is alive, not a Spectator and within reach may take a copy from a plaque's window: the **Take a copy** button (`plan_ui::show_plaque_dialog`, driver `plaque_game.rs`). Adventure may as Survival and Creative may; no Place, guest or Plot test applies. **Price:** one Blueprint Paper from the first stack of at least one in the engine's own order for a main-hand payment (the selected slot, the rest of the bag, the off-hand, the crafting grid in row-major order, then the cursor), shown under the button as "Costs 1 Blueprint Paper"; nothing in a Creative world, and nothing where Wood is free at the plaque's cell, shown as "Free here" (`places::copy_is_free`: Creative, or not `--no-lend`, pace not 0 and Wood free there through `class_free_at`; Stone or Iron being free does not make a copy free). The button is disabled with "You need Blueprint Paper" or "Make room for the Plan first" (a free slot is needed; a Plan never stacks, and the room is judged before payment). **Reach:** the targeting ray that opens the window, cast again at the press along the seat's own view (5 blocks, 7 with a Reach Claw), so the seat must still be looking at the plaque and nothing may stand in the way. **Order and refusals** (`plan_copy::take_local`, nothing changes unless every step passes): may take (silent if dead or a Spectator), reach ("That's too far away."), block ("There's nothing to use there."), the plaque's lineage row and a bound body that checks ("This Plan was not kept here."), the body shown against the body now bound and the price shown against the price now ("This changed while you were looking. Look again.", after which the next press goes ahead), room, a stack of paper ("You need Blueprint Paper"), the store write ("The Plan could not be saved on this computer.", with nothing taken, and a retry can succeed), then the paper is taken and the Plan put in the bag. A press buys what the window painted in its last frame, never a later offer: a pointer press is recorded on its down edge, A (on the seat's own controller, on the press and not while held) submits the painted button, and B closes. The mouse is seat 0's. The browser's second seat is shown "The first player takes copies in the browser." and takes none; a two-world `--no-lend` host's window says "Copies are not taken while hosting with --no-lend."; a plaque with no kept Plan, or a Mason's Mark placed by hand, shows "This Plan was not kept here." and Close. A joined seat gets a small window instead of the lineage dialog: "This plaque's history is kept on its host.". **A joined copy (S6b-1, protocol 111, Spec 04 §4.2j):** a joined seat 0 in the Mirror inventory mode gets **Take a copy** under it, with "Costs 1 Blueprint Paper" or "Free here" (its own guess from its mode and the Places it has been told of, until the host's quote arrives, which then wins until the window closes); the button reads "Taking a copy..." while a read or take is open, and is disabled with "Make room for the Plan first" with no free bag slot; it shows nothing until the personal window is ready. It is never disabled for "no paper": a press always reads, so a stale guess still gets the host's price, and with no paper the flow stops at the host's quote with "You need Blueprint Paper". A press (pointer or A on the seat's own controller) reads the plaque's Plan from the host; the copy is checked on this computer, stored just before the take is sent, and the host takes the paper and grants the Plan. A joined copy is the **canonical unmarked copy**: the host's washed body with its lineage rebuilt from its own design hash, so it carries no maker's mark and no ancestor credit, and its price is the host's. Anything that changed on the host between the read and the take answers "This changed while you were looking. Look again.". A Strict seat, and any joined seat but seat 0, keeps "Copies are taken on the host's own screen for now." and sends nothing. **What the copy is:** the washed Plan (a two-word name from its design, no author, the default licence), so a build from it counts for the same design and each ancestor; never a Master (it cannot be listed as a Master and cannot be the parent of a Save As, which is rechecked at display and at commit). **The licence** is no longer shown on the Inspect line or a chain row, chosen in the capture dialog or asked for the first time; `PlanLicense` stays in the data. **The keep's share:** a build that would take the world past 12 MiB of different designs is refused before anything is taken, with "This world is keeping as many different designs as it can. Room comes back when a design has no plaque, no build and no place on a shelf." (auto-build and a commission's Confirm); a design whose own history passed 1 MiB with "This design's history is too long to keep, so it cannot be built.". No protocol change.
- **A joiner's auto-build in someone else's world (S6b-2, protocol 114, branch `tier3-s6b2`; Spec 04 §4.2k).** A **signed-in** joined seat 0 in the Mirror inventory mode may press **Auto** on the Plan Build panel in the host's world. Before anything is sent the panel checks the seat (a Strict seat: "Auto build isn't open to this seat here. Use Guided."; a guest: "Sign in to build in someone else's world."), reach ("Move closer to where it will stand.") and that no build of its own is still on its way ("Your last build is still on its way."). It then sends the Plan's body to the host (file form: no title or names), the host judges it as a local start would (the keep's share, room, the placement rules, every footprint column **and the plaque's column** against another player's Plot, in Creative too) and quotes its price; a price that matches the panel's goes straight on, another is painted ("The price has changed. … Choose again.") and the next press takes it. **The materials are taken at the press**, from the joiner's bag as the host holds it, before the build starts ("You don't have the blocks this build needs." when they are not all there, or while a change to the bag is still on its way). At most `BUILDS_PER_KEY` (**2**) builds a key may be under way in a world ("You have two builds going here. Let one finish first."); a full author table refuses before anything is taken ("This world can't record another builder."). Accepted, the panel closes with "Building «name»…"; refused, it stays open with the reason; anything that changed since the quote reads "Something here changed. Look again.". A build started this way is the world's: it goes on, finishes and spills whether the starter stays, leaves or the world moves, and a place's crew raises it as it would a member's local build. An accepted job can be stopped from a chest (below). **The unused lock spills at the anchor** when the build completes normally (no bag is touched, so a full bag loses nothing); a spill not picked up is an ordinary dropped item and **is gone when the world closes**. A **Plot claimed after the start** does not stop the build: each of its cells that is not the starter's is skipped and its item joins the leftovers. **Capture credit:** a signed-in Mirror joiner's capture in the host's world is scanned by the host too, and where the joiner's own Plan matches that scan and carries a verified mark, the world records its maker (never overwriting one) and merges its mark row. **Marked joined copies:** a copy taken from a plaque whose Plan carries a mark row the host vouches for keeps that maker's mark and its vouched ancestors (still washed: no typed name). A **Strict** seat builds with Guided only, takes no copy and is never credited. Spec 08 §9.0.4 for the lock's order and the caps.
- **Chest controller.** The owning seat moves its slot focus with the D-pad. A transfers a whole stack via the same container click rule as the pointer. B closes. If the chest offers Stop Auto jobs, left and right start in that picker, up and down enter the slots, and Y returns to the picker. Confirm only a visible selection shown in the preceding pass.
- **Controller in the Great Work, Library, Hearth and Gate Arch windows (2026-12-14).** One helper (`window_pad.rs`) serves the Cornerstone, the Work Plaque, the Library shelf, the Hearth and the Gate Arch, for a local seat and for a joined first seat. D-pad up and down (left and right too, except on a picker) move a gold frame between the window's buttons, A presses the framed one, the right stick scrolls and B closes. On the Work Plaque's two pickers left and right change the person or the part. `GameState::offer_window_pads` offers each seat its own pad once a frame (`local_join::owning_pad`), so a seat whose pad a lower seat also names is offered none.
  - A button is known by what it does (the Work, the drawing's design, the person, the guest's token), never by its row, and by its terms (a price, the person and part chosen). **A acts only on the button framed, whole on screen, able to act and on the same terms in both the frame before the press and the frame of it.** Nothing is framed until the D-pad is used, so the press that opened the window, or pressing on, buys nothing. A direction and A in one frame only move.
  - When the framed button goes from the list the frame goes with it. Its place is remembered for the next direction, but A does nothing until then: a press cannot land on the drawing, guest or contact that slid into the place. "Take it down" therefore needs a direction and a second A on "Yes, take it down".
  - A framed button out of sight is scrolled into sight by a move, by other rows pushing it away, or by A, which then does nothing else.
  - **Back** (`GameState::place_windows_back`) is read for every seat before any seat's frame, so a riding seat can close a Work Plaque that opened by itself on raising day. It closes one window of the seat that pressed it and opens nothing. For two seats naming one pad it is the lower seat's alone.
  - These windows open at the full height of their list at once, as do the Site Board's and the Architect's Plaque's: a window that grows a little each frame slides its buttons out from under a press.
- **Stopping an ordinary Auto build (v120).** Only the recorded starter, an individual local seat or a verified Mirror joiner, can stop an unfinished job. Use an open ordinary chest within reach with permission to edit there. The menu identifies each job by its anchor. Seat zero can use the pointer. Each seat can choose with its own D-pad left or right, confirm a visible site with A, and close the chest with B. Changing the job, closing the chest or losing the offer for even one pass clears the selection. A pad must choose with the D-pad before A can confirm, including after a pointer choice. A stop and the final beat are ordered by the authority. Once the cursor reaches the end, completion wins. A Stop first checks that the whole remaining paid lock fits, in block-id order, respecting stack sizes. If any block will not fit, nothing changes. Otherwise the chest receives those blocks and the anchor, starter, crew and presettled rows retire in the same world mutation. The lock already excludes debits for standing cells on restore. Free cells and Creative provide no return. Completed cells keep their authors and free bits. No plaque, completion count, bag grant or drop is created. Commissions and Great Works keep their own rules. See `plan_stop.rs`, `hosted_server/plan_stop.rs` and Spec 04 §4.2k.
  - **Restart check.** A protected store that obstructs a paid stamp leaves the unit in the lock. A chest with room for only one of two remaining stacks receives neither. After a successful Stop, saving and reopening must preserve the exact return, the debited bag and the authorship and free bits of finished cells. A new design needs clear ground and its own payment. The builder can withdraw the returned blocks to meet that cost. See the [playtest and offline drill](../testing/stop-and-redraw.md) and `hosted_server/plan_stop_recovery_tests.rs`.
- **Crews (S7, local seats).** In a Village (or Town) a member's own Auto build is raised by the place's crew: 4 cells a machine beat instead of 2 (`places::crews::CREW_CELLS_PER_BEAT`), never scaled by players or villagers. The grant is made once at a successful local Auto start (the anchor's own column at Village or above, alive, the world in Survival with a pace, the seat a member), kept as the anchor's cell in field 64's `crews` list and kept when the place slips; while the world is in Creative or at pace 0 the build stamps 2 and keeps its row. A guest, a commission and a build started in Creative never have one; every new build at an anchor, a cancel and a completion clear the row; a restore keeps a row only beside its own Survival, non-commission anchor, once. The Plan Build panel says "The place's crew will raise it." (a member) or "People of this place get a crew here." (a guest), the start toast "Building «name» with the place's crew…", and each crew beat shows dust at the cell and a hammer mote over up to four villagers within 24 blocks of the site (presentation only; none on a dedicated server). Materials, the lock and every cell's decision are unchanged. No save, wire or protocol change. T §8; known limit T §15 (a row that survives a pre-S7 build).
- **The Gas Works and Air (S8a).** Block 388 `GAS_WORKS` (iron blocks in the four corners, glass top and bottom middle, a copper ingot, a Bloomery and a copper ingot across the middle; `crafting::GAS_WORKS_PATTERN`). A powered consumer and a Works block (device tag 18, record kind 3) that makes no item: it draws fuel by the Bloomery's chest-above rule, charges after 2,000 burn ticks, rests while its last charge is under 12,000 ticks old (no draw, no burn) and counts as working for 24,000 ticks after a charge, all on `tick_counter`. Each working Gas Works adds 3 to Air, cap 2, so **two working Gas Works meet the base Air need** and, with the other four Plentiful, make a Town. Ask 12 ("Working gas works") shows while fewer than 2 work. T §5.5, W §1 "As built (S8a)".
- **The Great Works blocks (S9-1).** Block 389 `WORK_STONE` is a Great Work's Foundation Stone, shown to players as the **Cornerstone** (the Construction Anchor already has the name "Foundation Stone"): 4 cobblestone round a Blueprint Paper, shaped (`crafting::WORK_STONE_PATTERN`). Block 390 `WORK_KEYSTONE`, the Keystone: 4 cobblestone in two rows round any dye above and a diamond, an amethyst or a copper ingot below, never a Satori (`crafting::WORK_KEYSTONE_PATTERN`, `KEYSTONE_CORES`). Both are Building cards, pickaxe blocks of hardness 2.0 that drop themselves. Block 391 `WORK_PLAQUE` and block 392 `RIBBON` are written by the authority alone and are never items (`works::never_an_item`). The wire item decoder (`inventory::item_from_ref`) refuses both ids as it refuses an unregistered one, so no joined request (a Q-drop, a frame, a Creative give) makes either an item; a stack of either that a save holds anyway is dropped wherever stored items are restored (`works::scrub`: the `world.dat` decoder every load and archive import uses, a received handover, an export, a saved slot), a dispenser drops one rather than eject it, a Plan file is admitted and written without their cells, a Builder commission never asks for one, and a capture with nothing else in it is refused as empty before any paper is spent. The Foundation Stone, a Keystone and the Work Plaque are keyed by their cell (blast-proof, never pushed, never lit); the Ribbon is not. Since protocol 121 a signed-in joiner places either as it places any block; one that is not signed in is refused before anything is taken ("Sign in to help raise it."). A refused Foundation Stone or Keystone costs a joiner nothing in either inventory mode: the server's copy is not charged, and a Mirror client is handed back the one it took. The Lighthouse's definition and stage Plans exist (`assets/works/`, linted by `works_lint`). W §3.2, §3.3, §7.
- **Choosing a Great Work (S9-3).** Use on a Cornerstone opens its window (a joined seat reads the same window from the authority and, since protocol 121, chooses there by the same rule as its verified persona, whoever else is connected). A person of a Town may choose the Lighthouse there when its site passes: 12 or more above sea level, room for its 40 layers, the whole 13 x 13 footprint inside the Place, no other Work under way in the Place and the Lighthouse never chosen there, every column of the site and its 6-column ring loaded, the footprint clear (air, a snow layer or a soft living plant) and nothing in the ring standing above `b + 1`. The window lists what each Work's site needs (`works::site::needs_line`) and shows the first refusal in plain words. A refusal for the height, the room above or the clear ground gives that Work's own measure (`SiteRefusal::line_for`). Both read the definition, so a changed number changes the words. It opens at its full height (`works_ui::work_window`: the scrolling body's floor is the height the seat leaves it, because a window's body may otherwise only use the size it had last frame), so a long list does not grow frame by frame and move its buttons under the pointer. (The two-sizes statement is not shown until the village's hands, the Raise and the gift it speaks of are built.) Choosing records the Work in field 69 with "Chose it" for the chooser, counted as the seat itself for seats 1 and up, and at seat 0 without a persona as the home credit (`Home`, bound only to a persona proven at that moment at seat 0, a live QR pairing or an answered challenge: on an owned world only when that persona is the saved owner, else to the first proven persona that acts at a local seat; the saved owner alone binds nothing and an offline cached or unproven pasted sign-in names no one). Breaking the stone in the first stage abandons the Work; later it is refused ("The work is too far along to abandon."). Each Site Board in the Place shows "Raise the Lighthouse" as a row nobody can edit. The works phase runs every 20 ticks after falling blocks, machines, player physics and the Places phase, and before the mobs. Stages, steps and the Raise come in later slices (the Build step in S9-4, below). A `--no-lend` process raises no Great Work. W §3.3, §3.5.
- **Raising a stage (S9-4).** In a Build step the Cornerstone window offers "Build the <stage>" with what it would lock. A person of the place starts the stage's Plan (a guest is told how people join it, as at the choice of a Work: building, planting, filling the shelf or sharing a Feast) at the stage's own place (no flat foundation asked; blocks already laid as designed may stand and cost nothing). The crew is granted once, at the start, as for any member's build (`places::crews::grant_after_start`): when the stage anchor's own column is in a living Village or above, the world is in Survival with a pace, the build is a Survival build that holds its own materials and the starter is a member there. A granted crew raises it four cells a machine beat and is kept if the place slips or stops being alive afterwards; it is suspended (two cells a beat, the grant kept) while the world is in Creative or at pace 0 (`places::crews::boosted`). While the crew raises it the window says "The place's builders are raising this stage."; with no crew (a Town that was not alive at the start) it is stamped two cells a beat like any build and the window says "This stage is being built.". It ends with no Architect's Plaque, no design count and no keep binding, and its leftovers are spilled at its anchor. Since protocol 121 one of the place's people on a joined Mirror seat starts a stage the same way, at the price its window showed, and the blocks leave both copies of its bag once or not at all; it cannot stop one from there, and a Strict seat lays the stage by hand. Only the seat that paid may stop it ("Stop the build"; anyone else, another split-screen seat included, reads "Only the one who started this build can stop it."), and when a signed-in persona started it, only while that persona is signed in there (someone signed out at that seat may not); a start whose starter could not be recorded is refused before anything is taken ("Couldn't build that here."): the rest comes back to that seat's bag, and what does not fit is spilled at the anchor; breaking the stone in the first stage, or a load that drops the Work, spills the whole lock at the anchor at the next machine sweep (the waiting lock is saved with the Works, so a save in between keeps it; once spilled the blocks are ordinary dropped items and, like any, are not saved). Blocks laid by hand count too: the step completes when every cell of the stage's Plan stands as designed, checked by a scan of at most 512 cells a beat that starts over when anything in the stage is changed or a part of it is unloaded. A person standing as the hand that laid 32 different cells of the stage (a cell counts for whoever laid what stands in it now, so laying one cell again and again is one cell), and the one who started its build, are recorded "Laid the <stage>" (a guest so named has lent the place a hand); the counts behind it are never shown. W §3.4 as built.
- **Keystones (S9-5).** In the Lighthouse's Keystones step (after the tower) its four sockets, 19 above the stone and 4 out on each side, take Keystones. A local seat's Keystone into an empty socket is judged before it is taken: each person sets one, and each local seat sets at most one as a person whoever it is signed in as (S9-5 fix round: a seat that signs out or signs in as someone else after setting one is not a new person); a second from the same person or seat needs a villager hand, else it is refused with nothing taken ("Someone else must set this one, or a villager's hand. A new day in a lively place can bring one."). A sign-in that changes between that judgement and the item being taken refuses the placement with nothing taken ("You signed in as someone else. Open it again."). Different seats of one machine are different people, so two people on one sofa set one each (2026-12-14; until then every seat but a signed-in seat 0 was one person); seat 0 signed out is the world owner once the owner has signed in there. A seat is the chair, not who sits in it: it is one person when it changes hands, and it reads "a home player". The place gives the Work one villager hand for each day mark it takes while alive (a mark that finds the place quiet gives none that day), at most one fewer than the keystones still to be set by hand (three for the Lighthouse, fewer for each spent). A socket that already holds something else counts for nothing ("Clear this socket."); a Keystone set before the step counts for nothing; a Keystone written over by `/we` or a Creative break during the step loses its setter, and a villager hand it spent is given back (S9-5 fix round), so a Work can always be finished. A set Keystone cannot be broken in Survival ("The keystones hold the work now."), by a local seat or a joiner. Pistons, Plan stamps, the Architect's Plaque and falling blocks never land in a socket during the step (and a sticky piston never pulls a block out of one), nor in the Work's lamp or plaque cell while it is under way. The step completes when all four are set: "Set a keystone" for each person who set one, and the unspent hands go. The window shows "Keystones set: n of 4.", the rule "Each is set by a different person, or by a villager's hand once you have set one. A new day in a lively place can bring a hand.", and "A villager's hand is ready to set one beside yours." only to a seat that has set its own; no count by person is shown. A signed-in joiner sets one by the same rule, as its verified persona and never as the home credit (protocol 121): the server judges it before either inventory mode charges it and writes the block and its setter together. W §3.4 as built (S9-5).
- **The garden (S9-6).** After the Keystones step the Lighthouse asks for a garden: 3 living kinds over 24 columns of the ring round its footprint (456 columns), grown since the step began. Only growth counts: a sapling becoming a tree (each ring column its log or leaves top) and a crop ripening (by the growth pass, bone meal, fertiliser, a dispenser or a joiner's bone meal). A placed leaf, log or ripe crop, exposed grass and water count for nothing. Whoever planted the sapling or the seed in the ring during the step is its planter (captured at planting: a sign-in after it changes nothing; a sign-in between the item being taken and the planting being recorded records no planter). Any write to a counted column's top (felling, a harvest, a block of the same kind placed again) drops it. After a reopen or a ring chunk coming back, the counted columns are re-read, at most 64 a beat: a top that no longer holds a grown form of its kind (a ripe crop, a log or a leaf) drops its column, and a missing section of a loaded column is air. A column counts by where it grew: a canopy from a trunk outside the ring counts (with no planter), and where two Works' rings overlap a column counts in each. When the set is complete, "Grew the garden" goes to each person whose plantings make at least 4 of the counted columns. The Cornerstone window shows "Garden grown: n of 24 columns, k of 3 kinds." (the Work's numbers). No count by person is shown. W §3.4 as built (S9-6 and its carry-in).
- **The Raise (S9-7).** After the lamp room stands, the Lighthouse is raised by hands on its Cornerstone: hold Use on it (sneak and Use opens its window) within 12 blocks. A hold counts for 200 ticks after it was last held, while the body is alive and near and the seat's sign-in is unchanged, and only for the step it was taken in. When the people holding (each person once: seat 0 signed out and the owner it is bound to are one person, and every other seat is a person of its own) plus the villager hands ready (one a living day, at most 3) reach 4, with at least one person holding, it is raised in one tick: a Lantern at the lamp's place, the Work Plaque by the stone, a Feast at the stone, the place's Life lifted by 150 (of 1,000), and "At the raising" for each holder who is one of the place's people. A blocked lamp or plaque place holds the raising ("Clear the lamp's place." / "Clear the plaque's place by the stone."). It is the full Lighthouse with two different people among the Keystone setters and the holders and no more than half of either step in villager hands; otherwise the lesser one. The gift: quiet nights reach 6 chunks past the place's edge (lesser: 3), while the stone stands and the place is alive; a death there keeps everything and returns at the Hearth (a local seat's since S9-7, a joiner's since S9-9). W §3.4 as built (S9-7). S9-7 carry-in: the Lantern stands on a cobblestone plinth in the lamp room (it no longer drops at the next support pass); a plain Use on the stone says "Hold Use together to raise it. Sneak and Use opens the window."; the window's clear-the-place line reads the cells as they are now; holds that can no longer count (released, expired, another step, another persona at the seat) never fill the 8-hold cap; and a raising writes both cells or nothing (a Work whose cells would fall outside the world is refused when the world is read).
- **The route home at night.** A raised Lighthouse in a living Place shows a steady signal on the glass around its Lantern (Spec 03 §4.7c). It requires the actual Cornerstone and Lantern at the Work's cells. Local play uses the standing Place of the same incarnation. A guest needs a live, alive `PlaceView` with the Lighthouse slot in a raised state and the blocks in loaded terrain. Guests can see the light without signing in. The lesser and full `beam_blocks` values cap sight at 128 and 256 blocks respectively, subject to ordinary visibility. The signal changes neither the quiet nights boundary nor the Lantern's block light. It is derived afresh after load from the existing Work and Place data. A projected beam beyond the glass remains deferred.
- **The plaque, thanks, Ribbons, garlands (S9-8, local seats).** Using the Work Plaque opens its window: the Work's name, the day it was raised, "A work of the old builders", for a lesser Work "<chooser> and the hands of the village", then a line per deed (Chose it, Laid the <stage>, Set a keystone, Grew the garden, At the raising), names as they are now (a persona's roster or place-row name, else "a traveller"; home seats "a home player"), at most 16 a line then "and others"; a washed Work reads "Raised by the people of this place.". Someone on the list may leave one thanks, final, to another persona on the list, for one stage of the Work. The receiver sees a small light on the plaque within 8 blocks while it waits; its window lists "Someone left you thanks" first, each with "Hang a ribbon": the next Use hangs a Ribbon (block 392) in an empty space it may build in (not another's Plot, not a Commons), one per thanks, hung again after it breaks; using it shows "Thanks from <name>, for the <part> of <work>." Visitors leave one garland a session (memory only, never saved, at most 8 drawn). On raising day the window opens for each local seat within 12 blocks. Field 69 stores no name. W §4.2 to §4.3 as built (S9-8).
- **Joined play (S9-9).** A joiner's Use on a Cornerstone, a Work Plaque or a Ribbon opens the authority's view of it (packet 85, `WorkView`, only to the asker, labels only, at most 8 KiB). A signed-in joiner holds the Raise as a local seat does (hold Use on the stone within 12 blocks; its client refreshes the hold every 100 ticks and it lapses 200 ticks after the last), reads the plaque, leaves one thanks, hangs its Ribbons (within its reach) and, if not on the plaque, leaves one garland; its hand-laid stage cells count for "Laid the <stage>" by its verified persona. Since protocol 121 it also places a Cornerstone and sets a Keystone, and one of the place's people chooses a Work and (in Mirror) starts a stage build, so a place's people can begin and finish a full Work on a dedicated server with its founder away. A joiner that is not signed in counts for nobody ("Sign in to help raise it.") and may leave one garland a connection. The joined client draws the Site Board's Work row, the waiting-thanks light, the Lighthouse signal, the halo's quiet nights, the raising confetti and the raising-day plaque window (within 12 blocks) from `PlaceView.works`, and its death screen reads the authority's `DiedOf.kept_at_hearth`. W §7, §8.
- **Boarding at a finished Station (S12b).** A full Station lets a lively Place run up to four extra Gate lines. A lesser one adds up to two. Anyone using its Cornerstone or Work Plaque can read **Boarding**, including a first visitor. The guide explains when the extra lines are resting, where to start and how to use the cart. It can describe a nearby green signal by distance and direction from the reader, using only lamps already shown to that player and a checked end of track. Shared or unclear signals get general instructions. The guide offers no ride, shows no destinations and changes no permissions. See [Spec B §5](../superpowers/specs/2026-11-15-between-worlds-and-safeguarding.md) and the [first visit check](../testing/station-visitor.md).
- **The Library (Work 3, the building).** Begun only in a world that stays on without its owner, on a Keep or a dedicated server (`works::site::check_always_on`): elsewhere both Cornerstone windows show it greyed with "A Library stands in a world that stays on when its owner is away. That means a Keep or a dedicated server." One already begun or raised stays and works wherever its world is opened. The site is two blocks above sea level, 17 x 13 (east to west by north to south), 20 high, with a ring of three. Reading room (Build, then two Keystones beside the south door), Roof (Build), Lantern (Build, then Raise 2). The plaque stands on the lectern before the north window. The gift is room on a shelf: 16 drawings for a lesser Library, 64 for a full one (`works::library::standing`, which answers the room and whether the place is alive separately, because a quiet place keeps its shelf). What may be left and copied: Spec W §3.7a. Full "As built": Spec W §3.7.
- **Water for neighbours (Aqueduct, Work 4).** A local Town member can choose the Aqueduct on high ground from two blocks above sea level. Leave a 21 by 7 block footprint running east–west, twelve blocks high and a two-block ring. The site check is no guarantee of level footing. Build the Footings, the Arcade with two Keystone sockets, and the Channel. Two hands raise it at the Cornerstone, with the ordinary villager rule and at least one real holder. The lamp and plaque use the existing checks. Visitors can read the finished gift at either the Cornerstone or plaque. Joined visitors still cannot pick a Work, start the build or set a Keystone.
  - A standing, raised Aqueduct in a live, current Place helps **other** Places. The lesser size reaches 12 chunks from centre to centre in each horizontal axis. The full size reaches 16. Edges and corners count. A new settlement, a village and an admitted guest need no special standing or history with the giver. Nobody needs to be visiting the giver. The ordinary occupied step, land, Life and pace rules apply at the receiver.
  - Lower Food's base need from 12 to 9 once, before land, pace, tide and rounding. No other rung changes. Multiple sources never compound. There is no direct supply, free block, hunger change or Lighthouse halo. A still, Creative or non-authoritative world cannot grant the gift. The channel is built from blocks, without fluid simulation.
  - Rebuild the spatial index with the Works. Each occupied step reads a single snapshot of source Life, current incarnation, stone and size before advancing any neighbour. A Life crossing during the step affects every recipient on the following step in either key order. A missing stone, replaced or removed Place or quiet source suspends the benefit. No extra capacity scans. Asks update on the normal recount. The Hearth shows a live answer on opening and refresh, including while the last count is still displayed. The saving authority persists the Work and reconstructs the effect on load. See Spec 02 for the downgrade guard and Spec 04 v121 for the flag.
- **Later slices.** The blimp (and "Worked the winch"), stopping a stage build from a joined seat, a Strict seat's stage build, "Raise it again together", the Lighthouse's projected beam, the Library (S18), and upkeep.

### 16.14 Millrace Crossing

A fresh, optional Survival start on normal terrain (Spec 02 §5.3.11). It uses ordinary play, save and hosting rules. The world has no objective, finish condition, special rights or scripted repair. The choice of route belongs to whoever builds there. The Grey Quarry trial remains separate.

- The first view looks down two grass steps to the river on either side of the timber bridge. In the middle and under the rails, two boards in each lane are missing between the dark lip and the pale boards under the lamps. The west edge is torn back three more blocks so the river shows through the breach from spawn. The supplies cover a narrow two-board footpath or the nine boards of a full repair. The passage beside the fire opens onto a dry route round the west bank. The usual wear rules apply. The near shelter has a fuelled campfire, a crafting table and one shared chest holding ten oak planks, six pieces of track, a stone pickaxe, two loaves and a wooden fishing rod. No seat receives a personal kit. The bothy's sign says a Hearth is how to settle, and the quarry's, by the cobble box, what makes one (the Crossing has no guide character). Short editable signs begin as game text and follow the ordinary reading rule after any change.
- On the west bank a low dark oak and leaning birch flank the grass path. Both are ordinary rooted trees subject to the usual felling, leaf support and replanting rules. Two limestone uprights and cut birch ends face each other across three cells of open water. Three slate blocks lie on the bed, the middle one displaced sideways. Players can fish from the south end or stand on the lowest west step and extend a level walk to the landing. Covering the gap obscures the view into the pool but leaves the water in place. No repair is required or rewarded. The grove and old walk are installed only at creation, within the existing site.
- Torn Sail lies down the steps south of the bothy passage. One yard still holds striped canvas and a second lies broken over the sea. A closed oak trapdoor links the two halves of the pier. The far end shelters a cast into open water with the existing rod. Use on the hatch opens a two-block drop onto the dry beach. Closing it from below restores rain cover and the high crossing, leaving headroom on the low route to the grove. A visitor can leave either arrangement for the next person. All of this uses existing movement, weather, fishing and toggle rules. The pier adds no stock or automatic repair.
- The sailmaker’s beds beside the sleepers have a short game sign and one already blighted hemp plant. This field is too small to start an outbreak. Ordinary spread can reach just one adjacent hemp stem while the stone and water border stands. Across the channel, alternating hemp and field poppies show how to break the chain. Four hemp plants and two poppies remain out of reach of that infection. Pulling the grey plants and sowing a mix with harvested seeds restores living cover in Bloom. The usual fibre, dye and stick recipes can mend the missing red panel from the pier. Nothing depends on doing so. There is no extra stock, planting rule or timed event.
- The mill starts idle. Mining the single cobblestone stopper lets the existing fluid simulation carry water past the wheel. Its current powers the light and the Stone Mill through cables. The mill stands on the original natural seam. A complete powered cycle commits one cobblestone to the chest above if there is room. The site confers no output stamp, Place, standing, lived time, rung or free placement. The normal production and stocked-store rules apply when a Place exists.
- In a new Crossing, four pale limestone blocks mark the single-block ascent from beside the output chest to the loading bay. The deeper slate cable trench stays separate. On the east bank the quarry walk drops one block from the loading bay to a level route home past the reeds. The upper step out of the pool turns north. A pair of limestone piers carries a slate roof over two lanes. At the next pair the slate is underfoot. The remaining roof shelters both lanes under the usual rain rule. Existing lights reveal the bend and the bothy light is visible from under the roof. The path is open even with the wheel idle and both crossings broken. It adds no light source, supplies, sign or automatic repair. Like the grove it is installed only on a new Crossing.
- A wooden cart starts at the near end. A continuous line across the repaired bridge reaches a fork with two missing connectors. One rail on the west sleeper runs through to the low birch landing with fishing access. One on the east sleeper runs to the acacia loading bay beside the slate-gabled mill. With neither or both, a cart arriving from the bridge parks at the fork. Trackside boxes at the three ends use ordinary depot transfer. Neither the supply box nor the mill chest connects directly to a terminus.
- Free material rules remain local to the destination. Plentiful Iron can waive a rail while a player holds a pattern. It changes neither the physical junction nor who may lift a connector. A free rail drops nothing. The site introduces no new way to obtain materials from free construction.

The CPU tests in `millrace/tests.rs` cover the one-use selection, reachable shelter and walk, fishing, path wear, the current, power and mill, paid repairs and a simulated later Place with free rails, cargo, parked junctions, chunk delivery and archive restores. `millrace/tests/sightlines.rs` checks standing room, landmark sightlines and open river at 4:3 with the default field of view. `millrace/tests/grove.rs` checks living trees, casting, a paid repair and reopening the water after a saved free stone repair. The ignored `game_harness_millrace_shots` records the unmodified arrival, then the approach, passage, grove across the water (`03a-grove`), old walk (`03b-old-steps`) and two branches from standing positions on a GPU when `AXENSTAX_VALLEY_SHOTS` names an output directory.

The [quarry walk check](../testing/millrace-walk.md) compares the loading bay and bend by day and after dark before the bridge is repaired. `millrace/tests/quarry_walk.rs` drives one Survival body from spawn to the bothy, round the grove to the spring, down to the working mill and back to the fire while both spans are broken. It also checks shelter, light and the way up from the pool. The archive test opens the roof and checks the hole survives both a return and an import.

The [shore walk](../testing/millrace-walk.md#torn-sail) follows both routes. `millrace/tests/slipway.rs` compares v4 water and ground before and after installation, checks the spawn column budget and drives the Survival body across the closed hatch and down the open one. Sightline tests cover the two spars from the grove and the bothy path. The push and archive checks include an open hatch and the sick plant’s kind. The ignored `game_harness_millrace_shore_shots` records eight views, including both lid positions and the low beds.

The [sailmaker’s beds check](../testing/millrace-walk.md#the-sailmakers-beds) in `millrace/tests/sail_beds.rs` compares pulling the sick stem with leaving it across a restart on the ordinary growth clock. It checks the walk, containment, region ecology, replanting, ripening and a paid repair that persists.

The optional [Millrace Return exercise](../test-sheets/2026-12-12-millrace-return.md) in `millrace/tests/town.rs` stages a later visit with the designer absent. It accelerates earlier progress, Life, time and stock solely in the test fixture. The last unit comes from the mill. The ordinary recount, standing, placement, save and break rules decide the result. A shared copy uses the standard export scrub.

### 0.11.0 · Harvesting scythes

Place two matching planks or two iron ingots horizontally, then put one stick under either end. Both directions work in the small crafting grid. Mixed plank species do not match. A straight vertical recipe still makes a sword. A hoe still takes two sticks.

Survival harvesting uses the existing held break input. A ripe crop takes 20 simulation ticks by hand, 12 with a wooden scythe and 6 with an iron one. The scythe confers no speed bonus on immature plants or other blocks. It uses ordinary tier durability and fist damage. Crop yield, replacement, inventory handling and work value follow the same rules as hand harvest.


### 0.11.0 pickup and sound preferences

Dropped items collide with terrain and exert no push on players. Pickups fill inventory slots in the usual order. A matching off-hand stack takes any remaining units up to its limit. An empty hand stays empty. Local, guest and server window calculations use the same overflow rule, including partial returns. Local harvests and compost collection also top up matching stacks before spilling any excess at the player’s feet.

The Rain slider scales open rain and roof patter within ambience without changing wheel, thunder or captions. Jump take-off and empty-handed air punches are silent. Landing, splashing and actual impacts retain their surface cues.
