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
