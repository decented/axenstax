# Inventory and HUD art study

Assessment on the Tier 3 branch at `cdf1d9cf`, 30 November 2026. The review sheet is the approval point for the art direction.

## What a player can see

| Family | Count | Source and interpretation |
| --- | ---: | --- |
| Blocks in the inventory explorer | 384 | 388 registered IDs, 0–387. The explorer skips Air, Feast Marker, Worn Path and Blighted Crop. Variant groups change the ordering. Coverage includes the Hearth, Sawmill, Stone Mill, Bloomery, Gate Arch and Signal Lamp. |
| Materials | 169 | The discriminant-ordered explorer list includes food, ingredients, intermediate goods, equipment-like materials and placeable items. Three log materials have distinct seasoning colours. Many other materials share a donor texture today. |
| Tools | 34 | Five shapes in five tiers, plus nine single-tier tools. The shield has its own plank board, iron rim and boss. |
| Armour | 21 | Four slots in leather, iron, chainmail, diamond and Satori, plus rubber boots. |
| Captured Plan | 5 visual states | Four latent exposure bands and developed cyanotype. The same colour rule serves art and building Plans. These are captured inventory items outside the explorer list. |

The explorer therefore supplies 608 entries. With the five Plan appearances the artwork needs 613 inventory representations. Distinct items that share a donor today still need separate coverage. Stack count, durability and selection remain live overlays. The existing painter serves the inventory, chest, crafting grid, hotbar, off-hand box, cursor stack, recipe card and equipment column.

## HUD inventory

The core art pass covers eight treatments: the nine-slot frame, selected-slot focus, off-hand frame, health heart, hunger drumstick, armour readout, fed leaf and notice frame. The hand lantern is also a block icon. Health and hunger each have three states. The equipment readout pairs a shield with a live number. The slot has a 48-point side and 4-point inset, giving a 40-point icon. Hearts and hunger use 20 points. On viewports under 720 points the slot shrinks to 36 points, leaving 28 for the item. Selection and overlays must survive that smaller size.

The table counts the named visual elements around the core HUD separately from its eight treatments. A combined counter or a modal with several fields counts as one surface.

| Area | Count | Elements surveyed |
| --- | ---: | --- |
| Survival and exploration | 10 | Breath bubbles, hurt vignette, held-item name, free-slot and arrow counts, free-placement note, Nostrich vow badge, minimap, rain overlay, spyglass lens, village reputation |
| Building, inspect and workshop | 9 | Player inspect, sign text, Plan hint, ghost controls, build choice, build guide, workshop block-edit hint, workshop avatar-edit hint, skin-paint panel |
| Missions and Trials | 9 | Trial clock, Trial completion, postcard slot, mission banner, objective panel, Satoshi brief, Nostrich speed, scenario status, scenario result screen |
| Session controls and diagnostics | 6 | Debug readout including bearing, touch close chip, death screen, empty split-screen prompt, reserve gauge, fund dialog |
| Adjacent in-world information | 8 | Crosshair, touch action controls, villager greetings, campfire hover, power and machine hover, Bloomery hover, operator panel, grown-up Tally |

Keep these surfaces' existing layout and input geometry. The central toast is drawn in `game_loop.rs`, outside the shared files listed in the brief. A call from that function to the new frame painter would need a narrow exception at integration. Menus would benefit from the same focus and panel colours on a later pass.

## Art direction

Give blocks weight with an orthographic three-quarter view. Use a broad upper-left key, cool right-hand shadow, narrow bevel and a quiet silhouette. Put the identifying cut, growth ring or flame on a visible face. Pick out material changes with both value and surface response. Iron has a broad steel highlight, diamond a bright teal facet, oak an exposed honey-coloured cut and Satori a warm amber core. Shape and large colour fields do the work at 40 points. Tools run from lower left to upper right. Use a dark contact edge where parts overlap. In the HUD, a thin dark keyline holds the shape over daylight and a small light edge lifts it over shade. The hotbar takes its charcoal teal and lantern brass from the game's brand colours.

## Production after approval

Keep original Blender construction and editable SVG sources under game/textures/icons-src. Render masters with a shared camera and lights. Bake the approved art into a packed RGBA PNG or lossless WebP, testing both with the actual assets. Start with 160-pixel inventory masters for a 40-point icon at UI scale 2 and double pixel density. Trim transparent bounds, extrude atlas gutters and verify mip levels for neighbour bleed. If necessary, use separate atlas pages or stop the mip chain before cells mix. Preserve repeated geometry through tint masks where measurements justify them.

Embed the generated atlas and its index in native and WASM. A separate egui texture with linear sampling and mipmaps serves paint_item_icon. Keep the original painter as the unmatched-item fallback and draw overlay counts, bars and selections last. The block array stays at 512 layers. Check coverage against the enumerated inventory, staged Plans and future registrations. Menus, held models and dropped entities are outside this artwork pass.

The brief gives a 5.26 MiB brotli baseline and 5 MiB advisory target. Aim for an increase of at most 1 MiB. Compare clean same-profile builds of the base and wired branch for both brotli web bytes and native executable bytes. A contact-sheet PNG is review evidence and never enters the game bundle.

## Approval sheet

The sheet pairs 25 subjects at both pixel densities on both backgrounds. The four extra half-full and empty examples complete the two vital-state sets. Each hotbar has the same off-hand lantern, nine items, selected iron pickaxe, quantities and durability. The baseline uses the Tier 3 painters and procedural textures with nearest filtering. The proposal uses the same slot layout, count badges and durability code in an isolated preview. Outputs are desktop headless GPU renders.

Eleven models have editable Blender construction and reverse-angle checks. Fourteen vector subjects have editable SVG exports, plus four partial/depleted variants. The original source scripts are in `game/textures/icons-src/study/`. The private review directory `AxeNStax-internal/work/hud-art/` holds the sheet, sources exported from those scripts and the raw comparison captures. Gameplay integration, atlas and package measurements follow art approval.

## Implemented after approval

The approved inventory and HUD artwork covers 613 inventory appearances and eight HUD marks. The owner extended the review to all 32-texel handhelds. Each of the 613 appearances has four review views, covering first and third person with the item in each hand. The pickaxe presents its long point along the swing. The bow string sits behind the grip, the drafting stamp hangs die-down and the shield presents its boss to the world. Held seedlings and wall fittings have their own grip positions. The paired Survival captures use the same inventory and daylight on both revisions.

- [Survival HUD, hotbar, inventory, crafting and chest](art/hud-inventory/hud-and-inventory-comparison.png)
- [First- and third-person axe in each hand](art/hud-inventory/handheld-axe-comparison.png)
- [Iron pickaxe before and after in each hand](art/hud-inventory/handheld-pickaxe-comparison.png)
- [Four views of all 14 tool families](art/hud-inventory/handheld-tool-orientations.png)
- [Torch, iron sword, stone and oak sapling in first person](art/hud-inventory/handheld-items-comparison.png)

The production sources, atlas format, fallback and instructions for adding art are in [Spec 03 §5.10](../spec/03-rendering.md#510-inventory-icons).

## Playtest evidence from 28 November 2026

The tester reported game and guide version 0.3.1, playing solo with keyboard and mouse. The report predates the 30 November artwork handoff at `88897a43` and gives no commit identifier. Inventory icons, armour appearance and the third-person torch grip still need an artwork re-check.

- The grave was visible and its contents could be recovered. Equipped armour stayed on the player, including with the inventory closed, and reclaiming the grave did not duplicate it. A helmet and then a grass block each survived death on the mouse cursor. Both observations match the [death inventory rule](../../game/engine/src/death.rs). The tester expected both items in the grave and found the guide unclear on those cases.
- The attempted spyglass checks passed, including off-hand use, cancelling via the wheel and custom hotbar keys, and the third-person pose with an unzoomed view. Placing while zoomed, opening the inventory, pressing Escape, swapping hands and releasing and pressing again after interruption still need checking. The tester separately recalled the wheel changing zoom on an earlier run.
- The Hearth opened and updated its requirements in the new world. The original world's pace is unknown. The distant placement refusal remains open because the tester estimated distance from the map. In a paced Survival world on clear land, record both Hearth block coordinates and try the same Z at X offsets of 128 and 144 blocks. The first pair of 9 × 9 footprints overlaps by one column and the second pair clears it. Check the exit message separately, allowing a minute since the previous edge message. See the [placement cases](../../game/engine/src/places/tests_hearth.rs) and [edge message timing](../../game/engine/src/places_edge.rs).

Missions 0 and 1 were partial. Missions 2–9 were unattempted and missions 10–11 were skipped for solo play.

Follow-up on the handoff revision: 49 automated checks and four GPU game-harness tests passed. The GPU tests covered the grave mesh, Hearth placement refusals and restoration, Place edge messages, and spyglass inputs including hand swap, inventory, pause and attempted block placement while zoomed. The original distant Hearth refusal still needs coordinates from the affected world. A diagonal offset of 128 blocks on each axis would put the Hearths about 181 blocks apart with one chunk column of overlap.

A subsequent [single-player placement test](../../game/engine/src/test_game_harness/tests/places.rs) reproduced both expected refusals through right-click in a Sprint Survival world, at offsets (+128, 0) and (+128, +128). Each refusal kept the Hearth in hand and left the target empty. At (+144, 0) the click placed the second Hearth, consumed one item and registered the new Place. The original Hearth still stood. The distant refusal on clear land was not reproduced.

A second check used the supplied Sprint Survival export in the desktop game. The copy held a Hearth-founded Place and a village Place. The game refused the second Hearth 128 blocks east, accepted it 144 blocks east and opened its Wild window. It also showed “Leaving Wild”. On open grass about 191 blocks northwest of the first Hearth, placement was refused because the proposed Place would overlap the village. The exact spot from the session is unknown. Commands were enabled on the disposable copy to move between sites and supply test Hearths. The export was left intact.
