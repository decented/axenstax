# Axe'n'Stax Roadmap

*21 December 2026 · 0.10.0 · Protocol 121 · Save format 91*

The milestones describe the destination. The [current build](#where-we-are) lists what players can use. Build 0.10.0 uses protocol 121, like 0.6.0 to 0.6.2, 0.7.0 to 0.7.2, 0.8.0 and 0.9.0. Update every player, host and server together: 0.5.5 and older cannot join, and 0.5.5 cannot open a world that 0.6.0 has saved. Keep a private backup before upgrading. See [published downloads](https://github.com/decented/axenstax/releases/latest).

## The AAA destination

**A world you can come back to years later, where the best part begins when you have enough.** Survival gives every plank a cost. A living town can lift that cost. Now a player gets to choose where the bridge goes, whose journey it shortens and whether the old ferry is worth keeping.

Imagine coming home by rail at dusk. The wheel you made on your first wet night still turns. You recognise it by the knock in the paddles before the trees clear. The muddy shortcut to the Hearth has worn into a path. Somebody has turned your temporary crossing into a covered bridge, leaving one crooked span of the original as a fishing spot. Across the ridge, the same bridge design stands on different piers in a valley that still needs every plank. You have time to sit there and fish.

That is the proposed finish line for the game. The scene is a design target. The source inventory below distinguishes what exists today.

### What must survive every expansion

- **The change happens in the place.** The first lean night still matters. People can bring one material after another within reach by improving local capacity. The next valley has its own needs. A world made without a Turn keeps its rules.
- **Having enough gives time back.** A mill can remove a chore. Players choose what to do with that time. No replacement grind, compulsory donations, streaks, daily attendance or decay of built things to force a return. An empty place holds steady.
- **People decide what is worth doing.** A deterministic crew can lay a design. It cannot decide to drain a marsh, close a footpath or commit a neighbour's stores. A visitor benefits from local plenty on arrival. Local standing still governs particular changes. A welcome may help someone belong. A founder cannot veto the ordinary route through deeds.
- **Ideas travel further than things.** A copied design leaves the original intact. The paper, where required, carries the drawing. The receiving place provides the materials. Preserve permitted lineage and the option to share without a name. Free placements yield nothing when broken. A railway journey never turns a rich world's stores into another world's supplies.
- **There is always something worth caring for.** A particular hillside, a living grove, a first crossing and an evening with a friend stay special. Show the consequences in the place. Never grade a person for helping. A solo player can finish the story.

## The route to that game

These are proposed milestones in dependency order, with no release dates. Start the playtests on existing worlds while reliability work proceeds. A proposal only becomes a build decision when accepted into the relevant spec. The ready-to-build queue remains in `docs/foundations/README.md`.

### 1. Trust the world

**Current evidence.** [The review register](reviews/README.md) describes the save, recovery and import changes. The next test is a return journey after a host restart with a paid stack and a marked Plan. Compare both inventories, the build site, the return chest and the home world after leaving, failing to connect and trying again. A single lost or duplicated item keeps this milestone open.

**First proof** — make a world, change it together, stop halfway through a build and come back. Use the [0.6.0 missions](missions/latest.md) for the Millrace, Great Work and Library journeys. Repeat the supported paths alone, in split-screen, with a lending host and on a dedicated server. Use the web taster for local save, restore and transfer only.

- Make web Save and Quit wait for storage. Reserve import names without overwriting another world. Keep the recovery copy after every refused native save. Show why a save failed and what the player can still do.
- Make one recoverable save cover the blocks, chests, player records and Plans that belong together. Check lost power, failed deletion, a full disk, browser quota, an oversized save and a fallback to an older autosave. Give large worlds a way to see trouble coming and recover without guessing what to remove.
- Prove custody of paid items and marked Plans through reconnects before extending server inventory enforcement. Keep the old authority paths available for comparison until the owners accept parity.

**Pass when** repeated interruption at every write boundary reopens one complete state, with no unexplained lost or duplicated items. A refused save leaves the rider at home. A supported return still works after restarting away, even from the second of two imports with the same name. A closed destination gives a clear way back. Rehearse restoring the operator's private backup on a clean machine separately from sharing a scrubbed export.

### 2. Make one valley unforgettable

**Vertical slice** — start on a wooded bank facing a grey quarry. A broken crossing makes the long route home obvious. The first player can shelter, eat and lay a crude span on the first evening. The mill changes what they can afford to build. A friend can arrive late and improve the route. The player can leave the ferry in use, widen the bridge or make the long route worth walking. No quest arrow picks the right answer.

| Moment | What the player should notice | What to prove |
|---|---|---|
| First rain | A dry overhang, the sound of shelter and a clear way back to the fire | A new player reaches shelter and places a useful block within ten minutes without coaching. |
| First surplus | The same meal lasts longer at home. Later the stack in hand stops shrinking as the bridge grows. | Walk across the boundary and back. A guest can tell where the benefit ends. A paid block and a free block still behave differently on reload. |
| First setback | A stripped slope goes quiet. A full store looks different from a stopped mill. | Compare a stocked, ready mill with an unpowered one. If throwing things away is the best way to keep the town alive, revisit the rule. |
| First return | An old path, an altered roof and a familiar sound identify this particular place | A returning player recognises a change, shows it to someone else and chooses the next thing to do. |

Build an art and sound reference for this one walk. Use a strong silhouette for each landmark, distinct materials at hand distance and a consistent palette from rain to lantern light. Let the wheel, birds and music leave room for silence. Make the same information readable at low detail, without sound and without relying on red versus green. Check building, picking up, stepping onto the cart and dismounting for timing, weight and camera comfort.

**Pass when** the first ten voluntary testers outside the household have had a chance to leave and return. As a proposed threshold, look for eight finding shelter unaided, seven demonstrating a freedom that belongs to the place and six choosing to return for a project of their own. Use a prepared late save to test the second act separately from a fresh start. Check the whole unaccelerated journey too. Keep only anonymous group totals from in-person observation. No play tracking, recordings, age collection or in-game feedback. If the memorable bit is still filling a chest, improve this valley before making ten more.

### 3. Make plenty interesting

**The town test** — play beyond the last material milestone. The players have enough stone for either a high road above the reeds or a sheltered landing below. Both are affordable. Who uses the route, which habitat survives and what the place feels like are the hard choices.

- Give the Hearth distinct explanations for missing capacity, enough capacity that needs time, and a quiet landscape. Preserve a slow Saga without asking players to build a fourth machine that cannot count.
- Try a proposal on the Site Board using a pictured Plan and a purpose. Let people preview the footprint, adapt it or walk away before committing materials. Keep existing ownership and household limits. A machine never chooses a goal, signs for someone or assigns work.
- Let a builder change their mind. Test the new Stop control when the first pier blocks the landing. Keep the finished work, recover the unused paid materials exactly once and let the builder redraw the route after a restart.
- Watch the Library in use. Makers choose what to leave there, and a Library copy can be the parent of a new drawing. A variation records which drawing it came after without showing a name or a count. See whether a visitor takes one home and changes it unprompted.
- Give each Great Work a use after the ribbon comes down. Check the route home at night with a Lighthouse, the first visitor using a Station, and a Library drawing changing shape in another valley.

Run four checks on the same town. Leave the stores full to see whether supply lasts. Send the designer away to see whether knowledge survives. Arrive as an admitted guest who never met the founders to see whether help reaches a newcomer. Close the main route to see whether a different way of living is viable. Record what changes in the place. Never turn these observations into a score for a player.

**Pass when** the same starting save produces two visibly different settlements. With the original designer absent and the world running, a newcomer can use a shared facility, find its purpose and contribute under the ordinary rules. A person who declines still has a good evening. The solo route works without extra accounts or simulated applause.

### 4. Give the world a history

**The long game** — follow one river through a quarry, an upland grove and a settlement on the coast. Start with these three places. Each needs a recognisable skyline, local sound, a different obstacle and at least two ways to thrive. Give explorers a ruin whose layout tells them what once went wrong. Leave space for mystery after restoration.

- Explore seasons, varied crops, wildlife and downstream effects. Test that a mixed farm can survive a setback and that normal mining still feels worthwhile. Give players a visible route to recovery.
- Let use mark a place through worn steps, repaired spans, gardens and recurring gatherings. Preserve old work through long absences. Use local, optional history of the place, with no individual activity timeline.
- Try the same idea in a friend's world by carrying a permitted design and rebuilding from local resources. Keep the worlds independent. Verify that a closed line changes neither world and that either can continue alone.

**Pass when** an old save survives an upgrade, an absence and a rehearsal of host succession. Someone who missed the original build can read its history from the land and adapt it. A second valley can reuse the idea while keeping its own character, records and authority.

### 5. Bring the whole game up to the standard of that valley

Treat these as **proposed acceptance budgets**, not measured results or published requirements. Name the hardware, graphics preset, seed, save, player count and build in each run. Agree the reference machines before comparing builds.

| Discipline | Proposed release evidence |
|---|---|
| Frame pacing | Repeat a ten-minute walk, build and cart ride in rain and at night, three runs after warm-up. Target 95th percentile frame time at most 16.7 ms at 1080p on the reference desktop and 33.3 ms at 720p on the entry machine. Record cold start, 99th percentile and every stall above 100 ms separately. Include the hosted simulation. |
| Simulation and scale | Hold 20 ticks per second with 99th percentile full tick below 50 ms in a busy town. Start with five players, then ten on supported hosts. Run an eight-hour soak with joins, departures, streaming and autosaves. Track peak memory, save size, queue growth and the first missed budget locally. Scale through independent self-hosted worlds. |
| Feel and access | Match stick rotation at 30, 60 and 120 fps. Finish the critical path with keyboard and mouse and with a controller on desktop. Test split-screen, remapping, large type, reduced motion, captions and non-colour cues. Test phone landscape, touch targets, interruptions and resume separately. |
| Craft and breadth | Review the same landmarks at dusk, by day and in bad weather at each quality level. Check animation contacts, sound direction, material readability and transitions between biomes. Every new region must support an original project, a surprise and a way back. Retire repetitive tasks before adding more. |
| Release and ownership | Pass `./check.sh`, then the device, upgrade, recovery and real-network exercises for each advertised platform. Check the anonymous web path and its 5 MiB compressed target separately. Verify each signed artefact and its update notice. No unresolved loss of a save, inaccessible essential action or unsupported safety promise. |

**Pass when** ordinary play on the lowest supported settings still tells the same story as the best footage. Publish which configurations passed, what remains experimental and how to keep a world when moving machines. A completed town should be a good place both to start a new adventure and to end an evening.

---

## Where we've come from

- **2026-03-03: full custom engine.** The project chose to own the whole stack rather than inherit another engine's limits (ADR-001).
- **Spring 2026: from engine to game.** Test harness and Signet sign-in foundations (April), the sites split into independent apps (April 30), then waves of gameplay, creatures, building tools and the Workshop.
- **June 2026: identity and compliance set the shape.** Signed multiplayer identity at join (2026-06-16, protocol v49). The web build became an anonymous local taster (2026-06-24), and the rule that AxeNStax ships software and never operates the service became the project's red lines.
- **September 2026: playing with friends.** World chat (2026-09-05), online play by contact and the wind, copper and electricity wave (2026-09-07), then a full code audit (2026-09-27) and a pre-public audit (2026-09-28).
- **2026-10-01 to 04: public.** Signet contacts sync, the player's own relay list, and the repository going public as a fresh single-commit snapshot with its security settings on. The privacy page was signed off with the controller published as *decented*, and the project's own relay stopped being a default in the native app or its tools (phone tests still pending, below).
- **2026-10-06 to 31: real multiplayer.** By default the host lends its one world to its server (D1), joiners stopped running a private mob world (D2), and the server took over joiners' metabolism and inventory records (C2, C3). The clock, weather, mobs, deaths and machines moved into one shared simulation (D4). Single-player lending was built behind an opt-in flag (D3), and world handover landed.
- **2026-10-22 to 25: Fray, new terrain, Keeps.** Host Game moved to Fray (protocol v92), terrain generator v3 and graphics settings shipped (2026-10-24), and `--keep-world` let a home Keep run one persistent world (2026-10-25).
- **2026-11-02 to 03: hardening and Keep authority.** In-game feedback removed, access rules tightened, privacy copy corrected, and Keep authority slices 1, 2a and 2b landed. The checkpoint now binds every `world.dat` field and uses a tree of stored records, keeping its image under the cap as the world grows.
- **2026-11-07 to 09: the Living World.** Tier 1 (v0.2.30) made a place's life visible as colour, sound and animals, with the Feast, Commons ground, the Grey Quarry trial and a grown-up Tally. Tier 2 (v0.2.31) added who-built-it block credit, Commons protection, Worn Paths, the Commons Shelf, the Site Board, blight, Plan credit counts and Plot succession. v0.2.32 retuned birdsong, storms and the bloom field after the first playtest.
- **November to December 2026** — the Turn, production, crews, Great Works, Open Plans and native household controls reached the source tree. A first railway line in 0.4.0 grew into the connected worlds work in 0.5.0. Version 0.5.1 adjusts the Signet window and paste field for a phone held sideways.

---

## Where we are

Axe'n'Stax is an open-source voxel sandbox with a custom Rust engine, client and server. Players and operators hold their worlds. AxeNStax supplies the software.

- **Web** at play.axenstax.com is an anonymous local taster. Worlds live in the browser and can be transferred to desktop. No login, multiplayer, cloud save or feedback channel.
- **Native** includes offline play, split-screen, Signet, LAN, direct play by contact, player-hosted railway journeys and a separate dedicated server. Linux has an AppImage update path. Treat Windows, macOS and Android distribution as separate release checks. Android has touch and phone sign-in work in source. Gamepad support exists and still needs a feel pass.
- **Compatibility** matters for a long-lived world. Use matched versions for multiplayer, keep a private backup before upgrades and check reopening on the target version before retiring the previous copy.

### What changed in 0.10.0

Follow the limestone steps back from the quarry in a new Millrace Crossing. Listen for a passing mount, a working machine or a nearby animal. The game checks more of the world before accepting an older autosave after damage. See the [release notes](reviews/2026-12-21-release-0.10.0.md).

### What changed in 0.9.0

Footsteps follow the ground under you. Listen for nearby animals and water, or follow a new score from the lobby into the Trials. Set music, ambience and effects separately and keep captions on even when muted. See the [release notes](reviews/2026-12-20-release-0.9.0.md).

### What changed in 0.8.0

The rebuilt Trials island and gallery offer 51 challenges and races. Found a Camp, power a lamp above the trees or race your ghost. The new courses reset previous race times and ghosts. See the [release notes](reviews/2026-12-20-release-0.8.0.md).

### What changed in 0.7.2

Joining a server by its owner's key shows a Connecting window with Cancel instead of holding the screen. A failed save says why and what to try, and a world near its size limit names what takes the space. Very large worlds use far less memory. See the [release notes](reviews/2026-12-18-release-0.7.2.md).

### What changed in 0.7.1

A security release: the fixes from two independent reviews of the game, its servers and its websites. Riding on through a friend's arch now asks first. See the [release notes](reviews/2026-12-17-release-0.7.1.md).

### What changed in 0.7.0

The world has a new look: warmer light, softer skies and a fresh picture on every block, crop, item, animal and machine. Track lies on sleepers, and flowers are plain plants. **Classic look** in the graphics settings brings the old pictures back. See the [release notes](reviews/2026-12-16-release-0.7.0.md).

### What changed in 0.6.2

Automatic saves are written in the background, on a player's computer and on a dedicated server. A controller reaches the map, the list of every item, Challenges and commands. See the [release notes](reviews/2026-12-15-release-0.6.2.md).

### What changed in 0.6.1

A parrot on a shoulder no longer pushes its owner along, and there is a way to get it down. Building alone, the game says who sets the second Keystone. See the [release notes](reviews/2026-12-14-release-0.6.1.md).

### What changed in 0.6.0

Plenty belongs to a place and gives people time back. This version gives them more to do with it: something to raise for a neighbour, and somewhere to leave an idea. The proof is a return visit where the players can use what others made and still see a reason to make something different. The [Millrace review](reviews/2026-12-12-valley.md) and the [release notes](reviews/2026-12-14-release-0.6.0.md) say what was checked.

- **Crossing the river.** [Millrace Crossing](player-guide/millrace-crossing.md) is an optional Survival start with a mill, a cart, a broken span, shelter and a fishing landing within walking distance. Players decide what, if anything, to mend. [Try the walk](testing/millrace-walk.md).
- **Sharing abundance.** A Town can raise the [Aqueduct](player-guide/great-works.md#the-aqueduct) to ease the Food needs of other settlements. Ask a first visitor what changed at their Hearth. A second source does not multiply the effect.
- **Passing on a design.** A Town in a world that runs on a dedicated server or a Keep can raise a [Library](player-guide/great-works.md#the-library). Makers choose what to leave there and can take it down. Its drawings stay after the last plaque has gone. A copy can be the parent of a new drawing, which belongs to whoever drew it. The design travels and the receiving world provides the materials. There is no public way to set up a Keep yet. [Study](testing/plan-study.md) lets a holder compare two complete drawings in their own bag.
- **Raising it together.** Each split-screen player is a person of their own in a Great Work, so two people on one sofa can raise a full one. A controller works the Cornerstone, Work Plaque, Library, Hearth and Gate Arch windows. On a server or a Keep, the people of a place can begin and finish a Great Work while its founder is away.
- **Seeing time pass.** Sunlit deciduous crowns follow the age of the world. The sun keeps an east to west arc. Check the [seasonal views](testing/canopy.md) against player-built hedges and old worlds without placement history.
- **Easier to read, hear and reach.** Large guide text, reduced motion, sound captions for nearby wheels, rain and thunder, and left-handed touch controls are in Settings.
- **Keeping the work.** A first save, an import and a copied world reach the disk before anything relies on them. A world whose only save is automatic shows in the list. One process at a time can have a world open. The operator console puts a published world in while the server is stopped and can export one between saves. Saves wait on the disk less often: the [timings](reviews/2026-12-13-performance.md) give the machine and the limits.
- **Moving up.** Protocol 121 tells a guest when water reaches their settlement. Save format 91 protects the new Works and the Library's drawings from a reader that only knows the earlier ones. [Back up before opening](testing/millrace-upgrade.md).

### What changed in 0.5.5

- A recovered native autosave remembers which previously saved sections the player mined out. The next manual save can clear the old blocks while saving the contents of the bag.
- A verified visitor's departure now waits for the next world save to publish their bag. A successful return before then uses the current bag. A handover waits until the host saves.
- A phone or 4:3 tablet can reach the ninth slot without crouching, and the movement stick stays clear of the other hand. A short Jump press reaches the next simulation tick.
- Trial steps and Plan rotation have touch controls. A player can search for a recipe, reach the last row in a chest and type a book page with the Android keyboard.
- First Light shows each dig and the next task. On touch, aim at the campfire and use Place to add food even when hungry. The fire shows progress and asks for an empty hand when the meal is ready. Quarry Run keeps its postcard visible while returning to Trials or starting another run.
- Commands off closes the touch route to commands. Back returns through the inventory one layer at a time. The [phone and tablet sheet](test-sheets/2026-12-12-mobile.md) follows the journey from a new world to a return visit.

### What changed in 0.5.4

- A ready mill or Bloomery can still contribute when it has enough of its own output in store. The Hearth explains when all available capacity is in place and only time can help.
- A builder can stop an ordinary Auto build at a chest. Placed work stays, and only unused paid materials come back. Plans can keep block orientation. Try the Railway Station Plan on a new line.
- A Book and Quill and signs follow the household rules for writing and reading. An imported file cannot present its own sign as trusted game text. See [Books and Signs](player-guide/books-and-signs.md).
- Desktop saves keep recovery data for interrupted writes. The browser waits for storage before leaving and gives restored copies distinct names. Controller timing, split-screen footsteps and phone menus also changed.

### Living World in source

A Hearth can found a place nine chunk columns across in each direction. New eligible Survival worlds take a fixed pace of Sprint, Steady or Saga. Earlier worlds, worlds created Creative or flat, the Workshop and Trials have no Turn. A living place changes in stages, while occupied. The Hearth describes its needs in words. A quiet place can lose benefits and recover.

| Stage | What changes |
|---|---|
| Wild | Food depends on variety in crops and animals, kitchens and Feasts. Land, pace and lived time affect what is needed. |
| Camp | Food goes further, hunger slows and healing speeds up. When Wood follows, eligible wooden blocks cost nothing to place here. |
| Hamlet | Stone joins Food and Wood. Living Hamlets offer quieter nights under the local protection rules. |
| Village | Iron follows from Bloomeries. Crews can speed eligible Plan builds for people of the place. |
| Town | Gas Works help Air turn. The Lighthouse takes quiet nights further. The Station runs more lines. The Aqueduct helps other places with Food. |

Sawmills and Stone Mills support Wood and Stone. Free placement requires the right block and yields nothing on breaking. A plaque copy normally uses one Blueprint Paper, waived in Creative or where Wood is free at the plaque. Copies are distinct from Masters. Native Plan files can carry a maker's signed name with permission.

In native hosted play a Gate Arch and Signal Lamp can link friends' worlds by cart. The destination must be running. The way home can survive a restart for an eligible owner. Riding onwards as a joiner has different return rules. A host with permission can issue a 30-day letter for one world. There is no railway to a dedicated server, Keep or `--no-lend` host. No live host proof is claimed.

Native household controls use signed records for approvals, limits and specific grants. See `docs/operators/household-controls.md` for scope and limits. They make no general safety guarantee.

## Other systems in source

### Engine and rendering
- Custom Rust engine on wgpu: native desktop and WebAssembly/WebGPU (Chromium) from one codebase.
- Greedy meshing, texture-array atlas, day/night cycle, weather, water and lava flow, lighting, particles, snow layers, per-species mob tint, see-through glass and leaves, optional mipmaps.
- Graphics settings: a device-aware first-run preset, a pixel budget, and an auto-quality governor that adjusts quality to hold the frame rate (it never shortens a joined client's view distance).
- Resolution-agnostic texture packs: disk packs with a manifest, a picker, and hot-swap without a restart.
- Headless test harness that boots the full client without a display; a single regression gate (`check.sh`) covering lint, tests, the WASM build and a bundle-size warning.

### World and gameplay
- Survival and creative modes, difficulty selector, and a one-way World Integrity Ledger (pure survival / ever creative / cheats used).
- Tool progression, smelting, crafting (2x2 and 3x3) with a recipe book, repair, armour, hunger and health, death drops and respawn.
- World generation with biomes, caves, ravines, mineshafts, villages, brigand hideouts and coal, iron, diamond, copper, magnesium and nitre ores (no tin, gold or amethyst source yet, so Bronze is unreachable in survival).
- New worlds use terrain generator v4, frozen at revision 3. It keeps the continents, mountains and rivers of v3, adds dry caves and tree groves, and protects the sea floor during carving. Existing worlds keep their recorded generator, including in unexplored land.
- Farming, fishing, composting, weather, water-driven and wind-driven machines.
- Electricity: wires, switches, batteries, lamps, wind turbine, water wheel.
- Proof of Play: a real HMAC-SHA256 hash decides where Satori veins are. It runs only when a Diamond or better pickaxe breaks natural deepslate deep underground, and plain mining runs no hash. It is educational, and nothing in the game converts to sats.
- The Living World: bloom shows how alive each place is, as colour, sound and animals, never as a number (Tier 1, v0.2.30). The Feast, Commons ground, the Grey Quarry trial and a grown-up Tally panel (F3, off until you enable it in Settings) came with it. Tier 2 (v0.2.31) added who-built-it block credit (kept in the world's save, left out of exports), Commons protection in Survival, Worn Paths, the Commons Shelf, the Site Board, blight for huge one-crop fields, Plan credit counts and Plot succession.
- Trials: timed races and explorer challenges, with an authoring guide and a lint that fails loudly on mistakes.
- A guided onboarding companion (Satoshi) that is fun-first and optional.
- Slash commands (`/time`, `/gamemode`, `/tp`, `/give`, `/we`, `/place` and more) and in-game chat.

### Creatures
- A broad mob roster: hostile, passive, tameable pets, steeds, bees and hives, and a racing animal (Nostrich).
- Animal genetics and breeding, animal products (eggs, milk, shearing), taming and pet beds.
- Server-side mob AI, spawning and entity physics, with deltas broadcast to joiners.

### Building and creative tools
- Block shapes: stairs, slabs, vertical slabs, doors (including double), panes, walls, fence gates, signs, item frames.
- Building variants: slabs, stairs, doors, trapdoors, fence gates and walls in every wood and stone.
- Middle-click pick block: the block under the crosshair lands in your hand, in creative, survival and on a joined server.
- Schematics and blueprints with a build guide, a Drafting Stamp, and world-edit tools.
- The Workshop: reskin and reshape blocks and mobs in game (paint, carve, symmetry, per-block wardrobe) and a Rig Studio for animated assets.
- Skin editor with Minecraft skin import and export, classic and slim arms, and painter tools.
- Exhibits (images on walls and standing frames) and a kiosk mode.
- Rails with auto-connecting bends, 45-degree ascending and descending ramps, and flat floor cables; Rail Freight phase 1, plus parts of phases 2 and 3: cart hull tiers (wood, iron, diamond), bulk vendors restocking from an adjacent depot chest, and a transit-only robbery record (`hostile_acts`).
- Cameras: opt-in third-person view (F5).
- Take-your-worlds-to-native: the web lobby exports one profile file, and the desktop app imports it (name clashes keep both).

### Multiplayer and identity
- Native "Host Game" and its joins run on Fray (a room code resolved on the player's own relays, plus a LAN beacon heard on that network only), with the Signet join challenge unchanged. Split-screen on one machine, and a headless dedicated server (Docker image and an Operator Console with allowlist, blocklist and require-sign-in).
- A `--keep-world` mode: the engine runs one persistent world for a home Keep (a separate program) over stdin and stdout. Joining a Keep by room code or an `axenstax://keep` link (first-time confirm) saves it to My Keeps, which the Join Game card lists, three newest first with a More Keeps button. Keep authority slices 1, 2a and 2b are in: determinism, a world clock that survives a restart, a joiner's return to where they left, and checkpoint and restore at the API. Restore is not yet wired into `--keep-world`.
- By default the host lends its one world and ECS to its embedded server every tick (D1), so there is no second copy of the world; joiners are diffed from the host's real world.
- Joiners see, hurt and act on the server's mobs (D2a, D2b: attack and kill credit, feed, tame, shear, milk, Leads and pet commands). Riding works through server-accepted mounts (D2c-1), and shared steed packs have an implemented path (D2c-2) that still waits for an owner session.
- Late joiners are sent the world itself: the server pushes the columns players have touched, and a joiner regenerates untouched columns from the seed (B2a, B2b).
- The server runs every joiner's hunger, eating and sleep (C2a), and keeps its own copy of each joiner's inventory, saved per npub on the operator's machine (C3). The accepted part of C3d (typed actions with receipts and recovery) is in; its Strict enforcement mode is internally selectable only and parked, so the default Mirror mode still believes some of what a joiner claims.
- World handover: a host who needs to leave can hand the running world to another player in the session ("Hand this world to ..."), and everyone reconnects there; the original host keeps their own copy.
- Known limits, from `CLAUDE.md`'s known-debt list: a joiner's possession is only partly enforced (a placement check that is log-only, and the held item it claims for attacks, interactions and mined tools is believed, as is some of what it pays with, up to a bound); every server mode now runs species AI, breeding, Leads and animal products (D4 slice 3), so a dedicated server serves a joiner's feed, tame, Lead and pet command, but it spawns no village population; villager quests for joiners are not accepted (the D2c-3 foundation and later checkpoints are in source, while live delivery and verification are pending); a `--no-lend` host (one release only) keeps a second copy of the world.
- One shared machine phase (`sim_machines`, D4 slice 5) runs hives, growth, dispensers, pistons, furnaces, composters, kegs, drying racks and villager workstation maintenance in every server mode; on a lending host the authority borrows the host's real world for it. Hoppers and projectiles have their own phases, and a tick's changes are split across size-bounded StateUpdates. Chest auto-collection and the NPC Builder commission lifecycle are still client-only. A lent world's clock, weather, mob simulation and death handling are the server's too (D4 slices 2 to 4).
- Online play by contact (native): join a friend's home-hosted world by their Signet persona npub or a bearer invite. Nostr relays carry connection setup only; the connection is then direct. Admission depends on contacts, invitations, letters and applicable permissions. Relays never carry game traffic.
- Server authority over remote players (movement, reach and block edits are validated; the server keeps its own copy of a joiner's inventory); join handshake with Signet-signed identity and the Fray join binding.
- World chat (native), tiered by contact relationship, with a ceiling that can only be tightened.
- Signet sign-in by QR (mySignet pairing) and Signet contacts sync: Kin, Kith and blocks feed the address book, and a block removes a player from a running host.
- Optional, self-published Nostr announce for an operator's own server. Nothing is ever announced automatically.
- Death-drop items, and the server's mobs, carts and projectiles drawn on joiners from a changed-only entity diff.

### Sites and distribution
- Six public sites: game, docs, marketing, wiki (player guide), learn (lessons) and project home.
- Linux AppImage with an in-place updater (checks the site and a Nostr release feed), and a version indicator in the lobby.
- Cross-platform packaging pipeline and a third-party licence pipeline.
- Player documentation: wiki, learn journey, tutorials, operator guides.

### Safety, privacy and compliance hardening
- Web build has no login, cookies, analytics or feedback channel; the site apps do not log IP addresses.
- The game has no in-game feedback channel (web removed 2026-10-01, native removed 2026-11-01): `/bug`, `/idea`, `/mailbox`, the tester unlock and the Suggestion Box trial are gone.
- Access rules tightened: a Signet block or a removed contact takes a player out of a hosted world, an empty allowlist admits nobody, `require_signin` must be exactly `true` or `false`, and delisting or blocking on a dedicated server removes players within about 5 seconds. A server with a WebSocket listener needs a public address to start, and `docker stop` now reaches the final save.
- First-save staging, damage quarantine and a native size guard for world.dat. Later native saves keep the previous files until the new save commits. The updater checks the package for the current platform and distinguishes a signed release from a website notice.
- Money and earning words are guarded by tests: the full list on the README and the in-game text, and the earning words on the player guide, the learn journey, the operator docs, this roadmap and the site page templates (the claim site excepted). The retired work-meter may be named only to say it is retired. Proof of Play never appears as an earning mechanic.
- Public repository housekeeping: licence, security policy, contributing guide and a credits file are in place.

---

## Verification and owner decisions

Keep the release checklist separate from the design milestones. Record the exact build and result for each exercise. Earlier sheets are regression references.

**Live tests**

- `docs/missions/latest.md` for the 0.6.0 journey: the Crossing, a Great Work raised by two people on one sofa, and a Library on a dedicated server.
- The railway on 0.6.0. Try both directions between two hosts, restart away, try an unavailable destination, and check a Station, a letter and a named Plan. Use `docs/testing/scripted-rider.md` for repeatability. An unconfirmed arrival needs investigation.
- The 2026-11-02 hardening and Keep sheet (`docs/test-sheets/2026-11-02-hardening.md`): Host Game removals, dedicated-server access rules, `docker stop`, a world's clock and a joiner's return across a restart, and lava in newly loaded land.
- Two-machine LAN play with a real remote signer: native to native, and native to dedicated server. (The web build has no sign-in, so there is no browser-plus-phone leg.)
- Online play by contact across two real houses (UPnP/STUN punch, invite, persona attestation).
- Death drops, late-joiner chunk push and tool pickup, walked over by a second player, and a joiner hurting and riding the server's mobs.
- Signet contacts sync on a phone: pairing, Kin/Kith appearing, a block kicking a connected player, disconnect. This now also tests the relay change: pairing runs over the first of "Your relays" (a public relay by default), not the project's own relay.
- Native QR sign-in on a phone with mySignet. This now also tests the relay change: the QR advertises the first three of "Your relays" (public by default), and editing the list from the sign-in screen rebuilds the QR.
- Playtest of the unverified trials, and the electricity switch test across two machines.
- First-launch data-directory migration, the updater, and the current framing (Host Game on Fray) on real hardware.

**Release and privacy**

- Verify site deployment separately from the maintainer's signed release. Check `/download/latest.json` against the actual packages per platform and the signed kind-30063 event on the player's relays. Include migration and operator notes.
- Confirm how someone can raise a privacy question and which retention statements the operators can verify. Repeat household approval, revocation, offline web and Plan sharing tests before expanding their scope.

**Decisions and sessions**

- Walk the edge of a newly generated column in an upgraded world and compare it with its pre-upgrade backup. Repeat on a second machine.
- The default flip for single-player lending its world (D3, below) waits on a session with the tester.
- The owner session for shared steed packs (D2c-2).
- Three behaviours from the Keep slices need an owner view: a rejoin re-arms the 15-second spawn shield at the exact spot, a joiner more than about 128 blocks from a lending host lands at spawn, and natural lava rims now flow within minutes.

---

## Bugs and gaps

The [December review register](reviews/README.md) pairs each finding with its change, tests and remaining work. The [playtest sheet](test-sheets/2026-12-12-protocol-120.md) covers outstanding device and multiplayer checks.

- Browser Save and Quit waits for storage. Browser and native imports reserve a fresh name. A refused save keeps the native recovery copy. A later native save can roll back the affected files together, including a mined-out section. Rehearse recovery on real storage before release.
- A mill that has produced before can still count when it has power, the right inputs and a store full of its own output. The Hearth can explain when time is the missing ingredient. Test whether a group can leave a stocked mill alone for an evening and still benefit from it.
- The player who started an automatic build can stop it from a permitted chest. The chest must have room for every unused paid block. Finished work stands. A job that finishes normally still drops its leftovers at the site. Watch a newcomer change the route of a bridge and check what happens at the last placement.
- The guides distinguish local play from remote guests. The local performance display includes hitches and hosted tick timing. Check the camera, split-screen footsteps, guardian copy status and update notices on the intended devices.

## Engineering dependencies

The following work supports the milestones. Decisions about existing compatibility paths remain with the maintainer. The December code review and its regression cases are in `docs/reviews/2026-12-12-code-review.md`.

- **Save and recovery first.** Test interruption and rollback on the supported filesystems. The host now commits departing visitors' records with the world. Rehearse a return between real hosts after an interrupted transfer, including a failed save before departure. A native world record above 64 MiB currently refuses to save. The guard prevents a new unreadable file but cannot shrink a large world.
- **Timing and structure.** Compare the HUD measurements with an independent trace of long frames and the complete hosted tick. Keep save outcomes and input timing under regression tests. Keep changes to the save format separate from renderer migrations.
- **Planned dependency migrations** include bincode 1 → 3 with legacy-save and wire checks, and wgpu/naga 29 → 30 with visual checks on real native and WebGPU devices.
- **Route single-player through the server.** A host already lends its world to its embedded server (D1), so a hosting game no longer runs two simulations. Single-player still runs its own by default: D3 (single-player lends too, behind `--solo-hosted`) is built, and flipping the default waits on a session with the tester. D4 slices 2 to 5 (clock and weather, mob simulation, the death sweep, machines) have moved into the server tick; chest auto-collection and the NPC Builder commission lifecycle are what remain client-only. The `--no-lend` escape hatch and its second world copy go one release after D1 ships.
- **Server-owned joiner inventory, enforcement.** The server keeps a copy of each joiner's inventory, but the default Mirror mode still believes bounded claims. Strict enforcement is partly built and parked: it is selectable only internally and no operator flag is exposed.
- **`ServerPlayer` / `PlayerSlot` duplication.** The save path uses raw server-player fields while the client uses slots. They will drift; unify when saving becomes server-authoritative.
- **Comms ceiling raising.** The local policy file can only lower a player's chat ceiling. Raising it waits on a real capability boundary (a Charter comms clause or a Signet guardian attestation).
- **Anti-X-ray chunk obfuscation.** Built and unit-tested but not applied to the chunk push (`chunk_push::build_chunk_packets`): it only hides anything once the seed stops shipping to joiners, which regenerate natural ore from it. An owner decision. The architectural reward-layer defence is live; this part is not.
- **Take-your-worlds-to-native conflict policy.** Import currently keeps both when a name clashes; the final merge policy is an owner decision.
- **Sub-block detail for authored builds** (high-resolution statues and faces): needs a choice between a micro-model reference, sub-voxels or a detail-block palette.
- **Villager quests for joiners** (D2c-3). The common-progression foundation and later checkpoints are in source; live quest delivery for joiners is not accepted and verification is pending.
- **Keep authority, slice 3.** The checkpoint now binds all of `world.dat` and the world's growing state through stored records. Persona-free record keys, seed-derived checkpoint state and secret-free config come before wiring staged batches, reader restore and restart membership; a native test runner exercises them before any Keep uses them. Fray's storage and migration rulings are recorded in `docs/integrations/fray/2026-10-31-keep-authority-handoff.md`. They require seed-derived hidden gameplay state, persona-free storage keys and full erasure before a Keep hosts members. Erasure's effect on owned things still needs an owner decision. Native `--keep-world` stays unchanged through this slice. The WASM component, cross-platform world-generation checks, memory and storage limits, and the real durable commit remain later hosting gates.
- **Beacon: keep or cut.** The public-distribution path (event kind 30820, `open_stash.rs`) is built, and whether to keep it is an owner decision.

---

## Later

Unscheduled options. Bring one forward only when it helps a milestone above and its dependencies are ready.

- **Farming tiers** — an eight-tier farming economy beyond the first tiers shipped.
- **Trade** — optional local markets, vendors and auctions for the early survival game. Preserve the non-custodial model. Keep common facilities and the route to local plenty open without trading.
- **Rail logistics, remaining** — wall-mounted cables and phase 4 (Aether security). Keep the earlier robbery reputation and bounty ideas parked for review against the rules on identity, rating people and convertibility. 45-degree ramps, cart tiers, depot-fed commercial vendors and the transit robbery record are already built.
- **Electricity phases 3–4** — quantitative energy economy, electric furnace and motor.
- **Aether (wireless signalling) element** — design written, not built.
- **Multi-world hub** — one self-hosted address for several worlds with per-world access. This is separate from the direct railway between friends’ computers.
- **Backup host** — a player the host names keeps a live copy of the world, so the session survives the host crashing or dropping off, not only a planned handover. Builds on world handover (now shipped); still a player's own machine, never one AxeNStax runs.
- **Creator gallery phases 3–4** — studio sidecar, and gated or consigned exhibits.
- **Voice and proximity audio** — parked. Any future design needs a real permission boundary and the direct game transport.
- **Household controls** — verify the existing native controls across devices and improve explanations of their limits. Further grants depend on a real capability boundary.
- **Companion screen** — a handheld as second screen and controller.
- **Networked spectator tiers** — full, limited and view-only.
- **Cloud save** — non-custodial, ciphertext-only, native and bring-your-own-key.
- **Self-hosting tooling** — backups, per-world configuration and a richer operator console, building on the dedicated server and Operator Console that exist today.
- **Cinematic camera replay** — the Director camera (F6, six modes, path recording) is built and in the desktop app. In-game playback of recordings has no screen yet, and the whole is not verified end to end.
- **Broader distribution** across Windows, macOS and Android after platform-specific verification.
- **Console and small-box hardware targets** (Raspberry Pi 5, mini PCs) and a GPU-tier auto-detect.
- **Texture-pack distribution** and WASM plugins for sandboxed server-side mods.
- **A Bitcoin-enabled server layer** — design only; nothing in the game can be turned into sats, and any such layer would be an operator's own optional layer on their own server, off by default.
- **Historical-pivot and Genesis storylines** — the founding-myth arc (worthiness, not riches).
- **VR** — a reminder to explore headset play some day. Nothing planned, no date.

---

## Out of scope — red lines

The project does **not** and will **not**:

- Operate a public directory that lists player-run servers, worlds or groups. Discovery is LAN-local, direct-address, or an operator's own opt-in Nostr announce.
- Operate game servers, or relays that carry a group's game traffic, presence or in-game chat. Worlds are self-hosted; multiplayer runs directly between players.
- Collect children's data centrally, or collect age as raw data. The web taster stays anonymous and local, and the game has no feedback channel.
- Position or market itself as a social network, social media or a chat platform. It is a building game; playing with friends means building together.
- Turn play into money. Proof of Play is educational proof-of-work and nothing in the game converts to sats. Any Bitcoin layer is an optional operator layer on that operator's own server, off by default. The work-meter was retired on 2026-11-08 and will not be built.
- Build a how-to for turning safety off. Sensitive features sit behind a real capability boundary, not a disclaimer.

The original Phases 6–7 (paid hosting fleet, matchmaking, platform services, celebrity-scale events) are **retired**: they would make AxeNStax the operator of the service, which these lines exist to prevent.
