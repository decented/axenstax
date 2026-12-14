# Living World, Tier 3: Great Works, the blimp, and who did what

Status: BUILD SPEC, 2026-11-15. Companion to `2026-11-15-living-world-tier3-the-turn.md` (read that first: Places,
stages, standing, `Boons`, the calls J1 to J23). **Great Works (§3, §4) are built on branch `tier3-s9` (Tier 3 S9,
protocol 111, field 69), awaiting merge: §8 says in short what is built and what is not; the "As built" notes in each
section give the detail. The Gas Works (§1) is built (S8a). The blimp (§2) is not built.** Tags as there: **[O]** owner-decided, **[D]** delegated,
**[P]** proposal and default.

## 0. Calls taken

- **W1 [O]. Working at height needs physics, not magic.** No free flight in a survival world.
- **W2 [O]. A blimp, shared, that people rig off.** Held by lines to masts; builders clip on and hang beneath it.
- **W3 [O]. It stays where it is parked.** It does not follow a builder.
- **W4 [O]. One winch system moves it and keeps it safe in a storm**, improving in steps: hand, powered, automatic.
- **W5 [O]. A Great Work is a large shared build that gives the place something for good.** A lesser Work one
  player can raise with villager hands; the full Work needs at least two real players (W14). The Lighthouse is
  built first.
- **W6 [O]. No count and no ranking of who did most.** Recognition is by deeds, listed like the credits of a film,
  and by thanks.
- **W7 [O]. A thanks is a keepsake.** It can be given on the day or left at the plaque at any time, and it waits.
- **W8 [O]. A keepsake stays in the world where it was earned.**
- **W9 [D]. What a Great Work costs**: the right spot, hands together, hand-made keystones, something grown.
- **W10 [P]. The blimp is a seat**, like a cart or a horse: the authority pins a hanging body each tick. Ordinary
  movement cannot do this, and the joiner speed check would fight it.
- **W11 [P]. A Great Work is data**: a JSON definition per Work, linted like trials, so a new Work is content.
- **W12 [P]. Deeds are recorded by the authority from things it already knows** (who placed which block, who was
  present at a step). Nothing is self-reported.
- **W13 [P]. No villager entity is required** for any step (J20). A solo player gets a "villager hand" allowance as
  a rule, and villagers are drawn doing it where they exist.
- **W15 [O]. The Library needs a world that stays on without its owner.** A Keep or an ordinary dedicated server
  (widened from a Keep alone, 2026-12-14). It is the first feature that fully depends on a player's own always-on
  hardware (between-worlds spec, B25).
- **W16 [P]. A Library holds what people choose to leave** (2026-12-13, the owner left the choice open with the ethos
  as the brief). This replaces "every Plan first drawn in the place is kept". Rules in §3.7a.
- **W14 [O]. A Great Work comes in two sizes** (§3.5): a lesser one a player can raise alone, and the full one
  that needs at least two real players. A lesser Work can become the full one later.

## 1. The Gas Works (rung 4, Air)

- **Block 388, `GAS_WORKS`** (385 is main 0.2.42's Cobbled Deepslate and 386/387 are S12a's Gate Arch and Signal Lamp,
  so the id planned here moved to 388 at S8a, 2026-12-03). Recipe: 4 iron blocks, 1 Bloomery, 2 copper ingots, 2 glass
  (owner, 2026-12-03: kept as one data line, `crafting::GAS_WORKS_PATTERN`; 4 iron ingots instead is a one-line switch).
  A `PowerDevice` consumer.
  When powered and fuelled (any furnace fuel) it holds gas. Capacity for the Air rung: `+3` per working Gas Works,
  cap 2 (`need = 6`): **two working Gas Works meet the base Air need.**
- It makes no item. Its output is the place's Air rung (the lift of the place's blimps is S8b's). For the one
  "working" rule of T §5.6 a charge of gas stands in for an item: each time it completes 2,000 powered and fuelled
  burn ticks (its machine record's `timer`, T §11.2), it stamps `last_output_tick` with `Some(tick_counter)`, and it
  counts for 24,000 ticks of the world tick counter after that [P]. Having no item, it needs no destination below it.

**As built (S8a, 2026-12-03).** Block 388 `genesis:gas_works` ("Gas Works"): solid, a pickaxe's (hardness 2.0), drops
itself, never flammable or gravity-bound, light 0, iron-block sides, a furnace top and a cobblestone bottom (existing
layers, no lit look, no sound). `PowerDeviceKind::GasWorks` is appended as bincode tag 18 (after the Bloomery's 17), a
consumer that is never an active source; machine record kind 3 (`places::works::GAS_WORKS_KIND`), cell-keyed like every
Works block (blast-immune, not pushable, never fuel). The recipe card sits in Stations.
- **Fuel.** The Bloomery's rule, shared code (`places::mill::burn_a_beat`): nobody fuels it by hand; it takes one unit
  of the *first fuel slot* of the chest block directly above it (any tier but a Commons Shelf, and only a chest that
  has its storage, i.e. was opened or filled once) each time its burning unit runs out, at the furnace's values (coal
  4,800 burn ticks, a log 600, planks 240, leaves 20), and keeps only that unit's remaining burn time in its saved
  device. A hopper or a Sawmill standing on the chest feeds it as they feed a Bloomery's.
- **Rest while full** (owner call 1, default taken). At each machine beat (`MACHINE_BEAT` = 4 ticks, so at most 4 burn
  ticks a beat) it first asks whether its last charge is under 12,000 ticks old on `tick_counter`
  (`GAS_WORKS_REST`, `places::mill::gas_works_resting`): if so it draws nothing and burns nothing. A stamp ahead of the
  counter is not resting. So a powered, fuelled Gas Works charges 1,996 ticks after its first four-burn beat, rests,
  resumes at age 12,000 and charges again at age 13,996: always well inside the 24,000-tick working window, using one
  coal per 2.4 charges (about one coal per 28 minutes).
- **Unpowered or out of fuel** it holds its chest, its burn time and its timer; a timer past 2,000 keeps its remainder.
- **Clock.** Stamps, rests and the working window read `tick_counter` only, never the day clock: `/time set`,
  `/time speed` and the night skip do not move a charge.
- **Break and replace.** A real break (seat or operator, even `GAS_WORKS -> AIR -> GAS_WORKS` in one tick) drops the
  device and the record, so the burn and the charge are lost and it stops counting; a same-kind overwrite (placement,
  operator write, a Plan's settle, the restore) keeps both (`works::follow_block`). The fuel chest above spills nothing.
- **Restore.** `works::restore(world, tick_counter)` (counter from the save's valid clock, else 0) clamps a Gas Works's
  timer to at most 1,999, clamps the burn of a Gas Works or Bloomery device to one coal's 4,800, and clears a Gas Works
  stamp greater than the restored counter (logged). Clearing a stamp also makes the recount of the Place standing over
  it due (its `counted_tick` becomes `None`, as an edit of a Works block does): the capacity that Place cached at its
  last recount may have counted that charge, and is not carried into the restored world (fix round of the S8a diff
  review, 1; `a_cleared_future_stamp_supplies_no_air_after_a_reopen`). Every restore path runs this one function
  (`places_save::restore`): the native open, the autosave, a server's open, the web archive and a handover. The mills'
  and Bloomery's future stamps are not cleared (T §15). After a restore a cable-fed Gas Works may charge later than it
  would have: the bound is T §15's.
- **Hover.** A local seat reads "Gas Works — powered" or "Gas Works — unpowered"; a joined seat (no power sweep)
  reads "Gas Works" alone; under it, "Fuel goes in the chest above. It keeps the place's air."
- **Numbers.** Layout revision 16 (footer 84, still 68 `WorldSave` fields), protocol 110. No new packet, field or
  `ItemAction`.

## 2. The blimp

### 2.1 Parts
| Part | Id | What it is |
|---|---|---|
| `MAST` | block 387 | A post at least 6 blocks tall (the block must have 5 of itself or fence posts beneath it). Recipe: 3 logs, 2 iron ingots. Holds one winch. |
| `WINCH` | `PowerDeviceKind::Winch`, on the Mast block | Three kinds, set by what is crafted onto the Mast: Hand (a Hand Crank), Powered (cable-fed), Storm (Powered plus a Weather Vane: 1 copper ingot, 1 iron ingot). |
| Blimp | `EntityKind::Blimp = 40` | One per rig. Crafted item "Blimp Envelope" (12 wool or cloth, 4 leads, 1 iron ingot), used on a Mast to float it. |
| Line | no entity | Drawn client-side from each Mast top to the blimp, and from the blimp to each hanging player. |

Textures reuse existing layers (fence post, iron, wool). The blimp is a model, not a block.

### 2.2 The rig
- A **rig** is one blimp and the 3 to 6 Masts it is moored to. A Mast joins a rig when a player uses a Lead on the
  Mast while the rig's blimp is within 48 blocks; a Mast belongs to one rig.
- All Masts of a rig must be in one Place, and the place must have `Boons.air` (Town, alive). Otherwise the blimp
  will not float ("The gas works is idle.").
- **Reach**: the blimp's anchor point may be anywhere inside the convex hull of the Mast tops (in x and z), at a
  height from 4 blocks above the lowest Mast top to 40 blocks above it, and never above y 250.
- At most 4 rigs per Place.

### 2.3 Moving it (W3, W4)
- The blimp has a `target` (x, y, z) and moves towards it in a straight line at the rig's winch speed. It is
  **parked** when it reaches the target and stays there.
- A member of the place sets the target from any Mast of the rig: a small map of the hull with the blimp and a
  height slider. Guests cannot.
- Winch speed is that of the slowest winch in the rig:

| Winch | Speed | Needs |
|---|---|---|
| Hand | 0.05 blocks/tick while a player holds the crank at any Mast; with nobody at a crank, 0.02 ("a villager hand", W13) | nothing |
| Powered | 0.2 blocks/tick | every Mast energised |
| Storm | as Powered, plus §2.5 | every Mast energised |

### 2.4 Hanging and building (W2, W10)
- A member within 4 blocks below the blimp's underside, or standing on a Mast top, uses the blimp to **clip on**. Up
  to 6 bodies per blimp.
- A clipped body is a **seat** in the existing riding model (`ServerPlayer.riding`, `riding.rs`): the authority
  pins it each tick at `blimp anchor + offset`, where `offset` is the player's own line: length 2 to 24 blocks
  (jump = shorten, sneak = lengthen, 0.15 blocks/tick) and a horizontal swing of up to 3 blocks from directly below
  (move keys, 0.1 blocks/tick). The line never passes through a solid block: the offset stops at the last free
  cell.
- A clipped body places and breaks blocks with its normal reach. It takes no fall damage while clipped. Unclipping
  (the use key again) drops it; a fall from there is an ordinary fall.
- **Rigging**: a member may hang up to 4 of these from a parked blimp with a Lead: a **Platform** (a 3 x 3 slab
  floor that hangs 6 blocks below and counts as solid ground while the blimp is parked), a **Hoist** (a chest that
  rides between the ground and the blimp on a line: 27 slots, the cart-cargo model), a **Lantern** (light level 14
  under the blimp). They are blimp state, not blocks, and fall away as items if the blimp comes down.
- **The blimp can be moved while people hang from it**: they ride along, at no more than 0.05 blocks/tick whatever
  the winch. So one person works the winch and shifts the others to the next part of the build, raises and lowers
  the Hoist, and re-parks; "who is at the winch" is a real job (W3: it still never follows anyone by itself).
- **To verify before building**: that a body held in a riding seat may place and break blocks. The seat model was
  built for carts and steeds; if edits are refused while seated, the blimp needs its own seat kind that allows
  them.

### 2.5 Storms (W4)
"Storming" is `tick_counter < weather.storm_until`.
- **Storm winch**: when a storm begins the blimp is hauled to its lowest reach above the nearest Mast and held;
  clipped bodies are set down first. When the storm ends it returns to its last target.
- **Hand or Powered winch, hauled down by a player before the storm**: safe. Any member may press "Haul down" at a
  Mast at any time.
- **Left up in a storm**: after 200 ticks of storm the blimp is **adrift**: clipped bodies are set down on the
  ground below, rigging falls as items, and the blimp slides at 0.1 blocks/tick to the downwind edge of its reach
  (the wind direction is the existing 8-point value) and settles on the ground there, **tangled**. Nothing is
  destroyed. A member re-floats it by using it with a Lead in hand (the Lead is not used up), which takes 100 ticks.
- If the place loses `Boons.air` (it slipped, or went quiet), every blimp in it comes down gently where it is and
  waits; it floats again by itself when `air` returns.

### 2.6 State and wire
- Save: `WorldSave` field 66, `blimps: Option<Vec<SavedBlimp>>` (`place: PlaceKey`, `masts: Vec<(i32,i32,i32)>`,
  `pos`, `target`, `state: Parked | Moving | Down | Adrift | Tangled`, `rigging: Vec<Rigging>`, hoist cargo).
  Clipped bodies are not saved; a loaded blimp has nobody on it.
- `SimSystem::Blimps` (authority, every tick; `sim_lend` count, owner Server), after `Power`, before player seats
  are followed.
- Wire: `EntityKind::Blimp = 40` in `entity_broadcast` (position, state in `state`, rigging bits in `flags2`);
  `ItemAction::Blimp { rig, op }` appended (`ClipOn`, `Unclip`, `SetTarget(x,y,z)`, `HaulDown`, `Refloat`,
  `Rig(kind)`, `Unrig(index)`); the seat rides the existing `own_riding`. One `PROTOCOL_VERSION` bump.
- Joined client: draws lines and the hull map from the entity and the Mast blocks it has been pushed.

## 3. Great Works

### 3.1 What one is
A Great Work is a large build that belongs to a Place, is raised in stages by the people of the place, and when
finished gives the place a lasting **gift**. One player alone can finish the lesser Work; the full Work needs at
least two real players (§3.5). One Work may be under way in a Place at a time. Each Work is raised once in a
Place (a lesser Work can be raised again together, §3.5), and a finished Work stays for good (J12).

### 3.2 The definition (W11)
One JSON file per Work under `assets/works/`, loaded and linted at build time (`works_lint`, modelled on
`trials_lint`: unknown fields fail, every step kind is known, every text passes the money-word lint, every block
named exists). Shape:

```
{ "id": 1, "name": "The Lighthouse",
  "needs_stage": "Town",
  "site": { "kind": "HighGround", "min_height_above_sea": 12, "clear_radius": 6 },
  "footprint": [13, 13], "height": 40,
  "stages": [
    { "name": "Footing",   "plan": "lighthouse_footing", "offset": [-6, 0, -6],  "steps": [ {"kind":"Build"} ] },
    { "name": "Tower",     "plan": "lighthouse_tower",   "offset": [-6, 8, -6],
      "steps": [ {"kind":"Build"},
                 {"kind":"Keystones","count":4,"sockets":[[0,19,-4],[4,19,0],[0,19,4],[-4,19,0]]} ] },
    { "name": "Garden",    "steps": [ {"kind":"Grown","kinds":3,"cells":24} ] },
    { "name": "Lamp room", "plan": "lighthouse_lamp",    "offset": [-6, 32, -6],
      "steps": [ {"kind":"Build"}, {"kind":"Raise","hands":4} ] }
  ],
  "lamp": [0, 34, 0], "plaque": [0, 1, 4],
  "gift_lesser": { "kind": "QuietNights", "extra_chunks": 3, "beam_blocks": 128 },
  "gift_full":   { "kind": "QuietNights", "extra_chunks": 6, "beam_blocks": 256 } }
```

`id` is append-only (u8). Stage plans are bundled Plans in the `plan_registry::BundledPlan` form, in a list of their
own (`works::def::STAGE_PLAN_SOURCES`, never in the village registry), each within the built 32 x 32 x 32 limit, and
stacked at the stage's `offset`. Every cell in a definition (`offset`, `sockets`, `lamp`, `plaque`) is relative to
the Foundation Stone: x and z across the footprint, y up from the stone's own layer.

**As built (S9-1, 2026-12-03).** `works/def.rs` parses the definitions (`WorkDef`; the gift is `gift_lesser` and
`gift_full`, the kind `QuietNights`, as the plan's correction to "SafeNights" and "extra_columns"). The Lighthouse's
three stage Plans (13 x 13 x 8, 13 x 13 x 24, 13 x 13 x 8) are made by a committed generator test
(`works::lighthouse_gen`, `#[ignore] regenerate_lighthouse_plans`) and pinned by
`the_lighthouse_plans_match_their_generator`; cobblestone walls, glass windows, a south door, and a 3 x 3 x 3 hall
round the stone left AIR. The four sockets, the lamp and the plaque are AIR in every stage Plan and are not Build
cells. `works_lint` (`test_integration/works_lint.rs`) fails: an unknown field (a round trip through `WorkDef` must
keep every key), an unknown step kind, a block that is unknown or never an item, hands above 8 (`MAX_HANDS`),
sockets above 8 (`MAX_SOCKETS`) or fewer sockets than Keystones, a missing gift size, a stage Plan over 32
(`MAX_STAGE_SIDE`) or not bundled, a socket outside its stage's volume, not AIR in its Plan or marked twice, a lamp or plaque cell
filled by a stage Plan, a money word or "safe" in a name, and `Stamp::now` or `current_owner_pubkey` in code under
`works/`. Each check has a test that hands it a bad fixture. **S9-7 carry-in:** the lint also fails a lamp or plaque
cell without the support its block needs (`BlockRegistry::attachment`, meta 0 as the raising writes it) in the
finished stage Plans (a solid Plan block, or the stone): the first Lamp Room left the Lantern at layer 34 over air at
layer 33, so the next support pass dropped it as an item. The lamp room now has a cobblestone plinth under the lamp
cell (Plan layer 1, the centre). `works::def::reach` is the box of every cell a Work writes or reads as its own (the
stone, each stage Plan and its anchor one below, the sockets, the lamp, the plaque, the site square with the garden
ring), and `def::fits_world` asks it to lie inside the world's height and within `i32` columns.

### 3.3 Starting one
- A member of a Town-stage place uses a **Foundation Stone** (block 389, shown to players as the **Cornerstone**,
  because "Foundation Stone" is the Construction Anchor's name; as built: 4 cobblestone round 1 Blueprint Paper,
  shaped, cobblestone standing for the stone bricks the game does not have) on the ground. The window lists the Works; picking one checks the `site` rule against the spot and shows why if it fails
  (the first that fails, with the Work's own measure, e.g. "It needs higher ground. The Cornerstone must be at least 12
  blocks above the sea.").
- The Work also appears as a row on every Site Board in the place ("Raise the Lighthouse", job id appended to
  `Job`), ticked by the authority when the Work completes, not by hand.
- Cancelling: a member may break the Foundation Stone while the Work is in its first stage; later it refuses
  ("The work is too far along to abandon.").
- **As built (Tier 3 S9-3).** Placing the Cornerstone chooses nothing; Use on it opens its window. A
  joined seat's Use opens the authority's view of the same window (packet 85, §8); since protocol 121 a signed-in
  joiner who is one of the place's people chooses a Work there too ("From a joined seat", below). Before a Work is chosen the window lists each Work with its stages and a
  "Choose" button, enabled when the site passes, else disabled with the line that says why (the two-sizes
  statement of §3.5 is not shown since the S9-4 fix round: the village's hands, the Raise and the further gift it
  promises are not built, and the window says nothing the game does not do; it comes back with them); after, it shows the chosen Work, the day it was chosen, its stages with the one under way
  marked, and, in a Build step, "Build the <stage>" (S9-4, §3.4 as built). The site rule (`works/site.rs`), for a stone at cell `s`
  with base `b = s.y`, a 13 x 13 footprint centred on `s` and a ring of the columns at Chebyshev distance 1 to 6
  outside it (456 columns), checked in this order, the first failure shown:
  - high ground: `b >= SEA_LEVEL + 12` (else "It needs higher ground. The Cornerstone must be at least 12 blocks above the sea.");
  - room above: `b + 40 <= WORLD_HEIGHT - 1` (else "It needs room above. It stands 40 blocks tall and would pass the top of the world here.");
  - the place: the stone's column is in a standing Place ("A Great Work is begun in a place."), the seat is one of
    its people ("Only people of this place can choose a Great Work. To join them, help here in different ways: build, plant, fill
    the shelf or share a Feast."), the Place is a Town ("A Great Work is begun
    when the place is a Town."), the whole footprint is inside it ("The whole site must stand inside the place."), no
    Work of this Place (this incarnation) is under way ("This place is already raising a Great Work.") and this Work
    was never chosen in it ("This place has raised this Work already.");
  - loaded: every chunk column under the footprint and the ring holds blocks (else "Walk closer so the whole site is
    in view.");
  - clear ground: every footprint cell in `b ..= b + 39` except `s` is air, a snow layer or a living plant that is
    neither solid nor a fluid (never water), and every ring column's topmost solid block is at `y <= b + 1` (else "It
    needs clear ground: 13 by 13 blocks with nothing on them, and 6 more all round with nothing over 2 blocks high.").
  The measures are the definition's (`SiteRefusal::line_for`), and the window lists them for every Work before a choice
  (`site::needs_line`).
  The check and the insert are one call on one borrow (`works::pick::pick`), with the field-69 reservation: a full
  table refuses "This world has no room to record another Work." The pick is made inside the seat's sign-in check
  (§3.5's participant rule): a sign-in that changed since the window opened refuses "You signed in as someone else.
  Open it again.", and a stone whose Work changed since then refuses "This stone has changed. Open it again." A
  window's site lines are a snapshot taken at the opening (the ground check reads every cell of the 25 x 25 x 40
  site, too much for every frame): a site that becomes good while the window is open (a column streams in, another
  seat clears a block) stays shown as refused until the window is opened again, and one that goes bad is caught by
  the pick's full re-check, which shows the refusal in the window. A
  window closes when its seat's sign-in changes, the world changes or is left, the seat dies, the stone goes or a
  Work's row at it goes, or the stone is out of reach. Cancelling: a break of the stone while the Work is in stage 0
  with no step finished removes the row (`set_block`'s hook, so every path that clears the stone takes it); after
  that a local seat's break is refused with the line above and a joiner's edit is refused `Protected`. A path that
  is never refused (`/we`) still clears the stone and the Work goes with it; a stone gone by a path that does not
  go through `set_block` (a received or restored chunk) is swept by the works phase, which drops a row only on
  evidence: the stone's own section resident (live, or in the evicted store, which reads through) and holding no
  stone; a wholly absent column, or one where only another section is resident, keeps the row (fix round). The Site Board row is drawn
  from field 69 (`site_board_client::work_rows`): a disabled checkbox under the board's jobs, ticked once the Work
  is raised, never a task, so no op reaches it; a joined client keeps no Works and draws none until S9-9. The
  works phase (`SimSystem::Works`, index 30, lent owner Server) runs every 20 ticks wherever a world has a pace and
  is not Creative: on the authority after the Places phase and before the mobs, standalone after the
  falling-blocks and machines block and before bloom; so on every path falling blocks, machines, player physics and
  the Places phase run before it and the mobs after it. A lending server takes the host clock's machine-beat phase
  when it adopts that clock (`sim_clock::beat_counter_for`, as every clock restore does), so a first lend at a clock
  off the 4-tick beat still runs falling blocks and machines on every works beat (fix round). **The death sweep
  (fix round, OWNER NOTE candidate):** dedicated and standalone sweep deaths after Works and the mobs in the same
  tick; a lending host sweeps at its client's death boundary, which comes before its lend window, so on a works beat
  that tick's sweep runs before Works. In the cycle of ticks both paths still alternate Works, mobs, sweep, Works:
  a death landed by the previous window's mobs is swept before the next Works on both. The exact difference is a
  death landed in the lending host's own client body earlier in the same tick (its seats' physics: a fall, a
  drowning), which a lending host sweeps before that tick's Works and standalone after it. It is harmless: the dead
  flag (`combat.dead`) is set where the damage lands, not by the sweep, so a phase that counts bodies by
  `is_present_and_alive` (as every later step must) sees the same bodies on both paths; the sweep's other work
  (despawning dead mobs, drops, graves, raid counts) is nothing a Work reads. Moving the lent sweep after the window
  would undo D4 slice 4's before-projectile boundary. In S9-3 it only sweeps rows whose stone is gone. In a
  `--no-lend` process Works are asleep (`works::save::role`): no phase, no pick, no row in play even in a
  standalone session whose Plan keep keeps (fix round), and the window says only "Great Works can't be raised
  while this world is hosted this way."; field 69 saves back what it loaded.

- **From a joined seat (protocol 121, `hosted_server/works_stone.rs`, `works_edit.rs`).** A signed-in joiner places a
  Cornerstone as it places any block, and one of the place's people chooses a Work at it, on a lending host and on a
  dedicated server alike. The joiner acts as its verified npub and nothing else: never as the home credit, and its pick
  binds no `home_as` (`pick::Actor::joiner`). No founder, owner or host need be connected, and none is asked.
  - The window lists every Work with "Choose" or the first line above that fails. The server reads the sites once at an
    opening and at most once in 20 ticks a seat, whatever stones it opens. The pick is judged whole again: an old
    opening or a Work the window did not offer is refused `LookAgain`, and a site that changed behind the window turns
    its row into the line that says why.
  - A keyless joiner reads "Sign in to help raise it." on every Work, and its Cornerstone placement is refused with the
    same line.
  - A seat in a play mode that cannot edit the world chooses nothing (`NotHere`).

### 3.4 The four kinds of step (W9)
| Step | What it asks | How the authority knows |
|---|---|---|
| `Build` | the stage's Plan stands, cell for cell | the construction anchor completing (crews raise it at §8 pace of the first spec; hand placement also counts: the stage is done when every cell matches) |
| `Keystones` | `count` Keystone blocks set in the marked sockets, **each by a different player** | block authorship: a socket filled by an author who already filled one in this Work is refused ("Someone else must set this one, or a villager's hand. A new day in a lively place can bring one."). The Keystone (block 390) is crafted by hand at a crafting table: as built, 4 cobblestone (for the stone bricks the game does not have) in two rows round any dye above and a diamond, an amethyst or a copper ingot below (never a Satori) |
| `Grown` | at least `kinds` different living kinds over at least `cells` columns inside the footprint's garden ring, **grown since the stage began** | the place's eco scan (`bloom::kinds`), counting only cells whose top is living and not player-placed in its grown form (a planted sapling counts once it is a tree; a placed leaf block does not) |
| `Raise` | `hands` different players present within 12 blocks of the raising point, all holding the use key on it inside the same 200-tick window | the authority collects `ItemAction::WorkRaise` per player; when the count is met the stage completes for everyone |

**As built (Tier 3 S9-4): the Build step.** A stage with a Plan (the footing, the tower, the lamp room) is raised in
one Build step, which completes when the stage's Plan stands cell for cell, however its cells got there (`works/build.rs`).
- **The stage build.** In a Build step with no stage build under way, the Cornerstone window offers "Build the
  <stage>" with the line of what it would lock (`plan_ui::ghost_price_line`). A local seat that is one of the place's
  people starts it (else "Only people of this place can start a stage."; a `--no-lend` process: the asleep line). The
  stage's bundled Plan is started at the stage's own anchor (the stone plus the stage's offset, one below, since a
  stamp writes one above its anchor; rotation 0) through `plan::start_quoted_build_for` under
  `PlacementRule::Work`: no flat-foundation check, and a cell that already holds its planned block (`plan::settles_as`)
  may stand; every other check is the ordinary one (chunks loaded, no build already at the anchor, nothing else in the
  volume, no body inside), and the quote the window showed is compared before anything is taken ("The price has
  changed. Look again.", the window opened again on the new quote). In the same call, under the seat's sign-in check,
  the anchor's starter is the seat's standing key and the crew is granted as for any member's build
  (`places::crews::grant_after_start`: four cells a machine beat in a living Village or above; with no crew, as in a
  Town that is not alive, the build stamps two cells a beat like any build), and the row records `stage_anchor` and
  `stage_starter`, the participant (`keys::acting`, which binds an unbound home credit to a proven persona that may
  hold it). The machine sweep stamps it as any anchor, and a save resumes it through the same sweep.
- **From a joined seat (protocol 121).** One of the place's people joined in the Mirror inventory mode has "Build the
  <stage>" in its own Cornerstone window, priced by the server, with the line "Once it starts, it can't be stopped from
  here." The press names the window's one-use offer (`BuildStage { offer }`). The server compares the stage and the price
  the offer was made at with the price now, then takes the blocks from its copy of that joiner's window and starts the
  build in one call, by the same `start_stage_build`; or nothing is taken. The client takes the same blocks at the press
  (`plan_build_client`, the record a joined Plan build keeps), settles them by the numbered `LockMaterials` event and
  puts them back on a refusal. A build with a settlement still open, an unready window or a full save queue answers "not
  now". A signed-in joiner who is not one of the place's people, and every Strict seat, reads "Lay this stage by hand,
  block by block.": a Strict window has no lock for a build's materials yet (a joined Plan build is refused there too).
  There is no joined Stop: the crew finishes, and the leftovers spill at the anchor.
- **What a settled cell costs.** For a Great Work's stage anchor (`works::build::is_work_anchor`: some row's
  `stage_anchor`, or one a sleeping world carries) a cell that already stands as designed costs nothing, at all three
  points together: the quote (`places::paid_cells_for` under the Work rule skips it), the live stamp
  (`settle_by_standing_bit` consumes nothing, whatever the block's free bit) and the restore (`presettle_on_restore`
  records it with no debit). A unit locked for a cell someone lays by hand after the start stays in the lock and comes
  back with the leftovers. Ordinary Plan builds keep their rule (a settled paid cell takes its unit).
- **The end of a stage build.** `plan::complete_build`'s first line asks `works::build::finish_stage_anchor`: a Work
  anchor ends with no Architect's Plaque, no design count (`plan_builds`) and no keep binding; its anchor, presettled
  cells, crew and anchor starter go, `stage_anchor` is cleared, and its leftovers spill at the anchor. The starter
  stays in field 69 until the step completes. While it is under way the window says "The place's builders are raising
  this stage." when the place's crew raises it (`places::crews::boosted`), else "This stage is being built.".
  **Stop** ("Stop the build") belongs to the one who paid (S9-4 fix round, review major 2): it is shown, and
  accepted, only for the seat whose standing key is the anchor's recorded starter (`Authorship::starter`, saved
  beside the anchor: `AuthorKey::Local(seat)` for a local seat, so two seats are two
  payers) and whose participant is the recorded `stage_starter` (so another person later at that seat is not the
  payer); anyone else reads "Only the one who started this build can stop it.". When a proven persona started the
  build (seat 0 with a live QR pairing or an answered challenge; the row's `stage_starter_proven`, S9-4 fix round 2,
  recheck major), Stop asks that the seat's persona proven **now** is that persona: a signed-out occupant of seat 0 is
  refused even when the home credit is bound to the starter's persona, at the window and at the commit, and a save
  keeps it so. A build the home credit started keeps the seat rule above, and a sofa seat (1 and up) stops what its
  own seat paid for, also in a save from before it was a person of its own (the row then names `Home`). A paid start whose anchor starter cannot be
  recorded (the authorship key table is full, `Authorship::can_record`) is refused before anything is taken, with the
  generic line "Couldn't build that here.", so no build stands that nobody may Stop. A fork, an export, an archive
  import and a handover's copy drop the starter (`works::save::wash`, `neutralise`): in that copy nobody may Stop the
  build, it runs on, and its leftovers spill at the anchor at its end like any other. It refunds the lock into that seat's
  own bag (`plan::cancel_build`) and spills what does not fit at the anchor. A joined seat's start is recorded under its
  verified npub ("From a joined seat", above). Laid credit keeps the participant rule. Every other end spills the whole lock at the anchor and puts nothing in anyone's bag: the
  stone broken in the first stage, and a restore that drops the Work (`works::build::cancel_and_spill`). The lock is
  queued in field 69 itself (`SavedWorks.spills`, `Works::queue_spill`) and spilled by the next machine sweep on
  every path (`drain_spills`), which takes it out of the field: a save in between keeps it, a reopened world spills
  it at its first sweep, and it is spilled once in each copy (S9-4 fix round, review blocker). Once spilled, the
  leftovers are **ordinary dropped items** and follow the same rules as any dropped item (S9-4 fix round 2): they lie
  at the anchor to be picked up, and, as every item on the ground, they are not saved (no save path holds an item
  entity; Spec 02), so a save and reopen before they are collected loses them as it loses any dropped item. A waiting
  spill is never more than a stage lock can hold: at most `MAX_SPILL_COUNT` (32,768, a stage Plan's most cells,
  32 x 32 x 32, pinned against the bundled stage Plans) blocks of a kind and in all, and a field holds at most
  `MAX_WORKS` (1,024) spills; a field past either is refused by the reader and starts empty with one warning, so a
  malformed save cannot make the first sweep spawn millions of stacks. The set_block funnel
  that cancels has no item world to spill into, so the queue stays. A `--no-lend` process carries a field's waiting
  spills back unchanged and spills nothing; the next awake process does. A row whose
  `stage_anchor` has no construction anchor at a restore points at nothing again. In a `--no-lend` process the
  machine sweep skips a Work anchor, so neither world copy stamps one (a sleeping world reads its carried field's
  stage anchors once, at the restore).
- **The scan.** The works phase reads at most 512 Build cells a beat, world-wide, round robin over the Works in a
  Build step with no live stage anchor (one under way is the crew's; its pass waits). Build cells are every cell of
  the stage Plan; a socket, the lamp and the plaque cell never are (they are air in every stage Plan, and filtered
  too). A pass completes the step only when it found every Build cell settled, the stage's epoch is the one it began
  with, and every chunk of the stage volume is live at the completing beat. The epoch is bumped by any real write
  inside the volume (`World::set_block`, whoever writes: a hand, a piston, a blast, a stamp, `/we`) and by any chunk
  of a column the volume touches arriving or leaving (`insert_chunk`, `insert_chunk_with_free`, `remove_chunk`,
  `evict_column`, `restore_column`). The index is by chunk column (`World::works_cells`), so both hooks are one
  lookup and an empty index asks nothing; it is runtime only and rebuilt at every pick, step, removal and restore
  (every restore path ends in `works::save::reconcile`).
- **Laid.** An accepted hand placement of a block that settles as the planned block of a Build cell of the current
  stage puts that cell into its placer's participant's `laid` entry (the local arm, `after_local_placement`, with the
  persona a seat-0 commit hands, so an offline cached or unproven sign-in is the home credit, and every other local
  seat lays as itself; a joiner's accepted
  edit, by its verified npub, never binding the home credit; a keyless joiner counts for nobody). The record is of
  **distinct cells that still hold what that person laid** (S9-4 fix round, review major 3): any later write to a
  Build cell (`World::set_block` → `cell_written`: a break, a blast, a piston, a stamp, another's placement) takes the
  cell out of whatever entry held it, and a placement then puts it in its own placer's. So laying one cell again and
  again is one cell, and a cell A laid that B breaks and lays again is B's. A cell is in one entry at most; an entry
  stops at 32 cells (a person past 32 whose cells are then taken out by others must lay more); a new person's entry
  is a refusable append, its room asked for as full from the first cell. When the step completes, "Laid the
  <stage>" (deed 1) goes to each participant with 32 cells and to the stage's starter, once each; `laid` and the starter are cleared and the step
  advances (the next step of the stage, or the next stage's first). A guest of the place named by such a deed has
  lent the place a hand (`standing::note_lent_a_hand`, T §7.2's `DEED_LENT_A_HAND`, judged at the day mark like any
  deed). `laid` is a working figure: never shown, never sent, dropped at every boundary. Every awake restore checks
  the credit against the plan when it rebuilds the index (`works::build::prune_laid`, in `works::save::reconcile`): a
  credited Build cell that no longer holds the block the stage Plan wants there is
  dropped (a cell in a chunk that is not loaded keeps it). So a write a sleeping (`--no-lend`) world carried unseen
  does not keep its credit (S9-4 fix round 2, recheck major). **Known limit of the `--no-lend` bridge** (deleted one
  release after D1): a credited cell replaced there by the same block type keeps its credit.

**As built (Tier 3 S9-5): Keystones and sockets** (`works/sockets.rs`). The record is the truth, not the block. A
socket is one of the cells the Work's one Keystones step marks (works_lint refuses a second Keystones step); its
index there is what field 69 records (`sockets: (index, Setter)`, `Setter::{Person(key), Hand, Washed}`; a row holds
each index once and none past the Work's OWN sockets, `check_row`: since the S9-5 fix round an index is held to the
definition's socket count (four for the Lighthouse), not only the global eight, so a field cannot complete the step on
sockets the Work lacks; the decode, the restore and every table write refuse it). Its state is read from the row and
the cell:
- **Closed** before the step: an ordinary cell, a Keystone placed there is an ordinary block and counts for nothing.
- **Open** in the step, the cell holding air or water and no setter. **Occupied**: anything else there and no setter
  (a block pushed in before the step, a Keystone set before the step, a `/we` Keystone): it counts for nothing, and
  the Cornerstone window says "A socket holds something else. Clear this socket."
- **Set**: a setter recorded and a Keystone in the cell. **Removed**: a Keystone written over in the step by any path
  (`/we`, a Creative break, a received change) loses its setter (`keystone_left`, from `World::set_block`, which
  allocates nothing: it walks the definition's offsets in place); since the S9-5 fix round a villager hand the
  setter spent is **given back** (`hands_used_keystones` one fewer, never below zero), so the step's cap rises again
  and a solo Work whose Hand Keystone was taken out can always finish; the same at the restore (below). **Frozen**
  after the step: the setters stay as history whatever happens to the blocks.
- **Judge, then commit.** A local seat's Keystone placement into an Open socket is judged before the item is taken,
  inside the seat's sign-in check (`judge_local`: the seat's key; an unbound home credit binds to a proven persona
  first, `keys::acting`): a participant who has set none, at a seat that has set none, sets it as `Person`; else,
  with a villager hand ready, as `Hand`; else it is refused ("Someone else must set this one, or a villager's hand. A new day in a lively place can bring one.") with nothing taken,
  written or recorded. Last thing before the item is taken the arm asks `placement_refusal`, which re-checks the
  seat's sign-in against the judged one (S9-5 fix round, review blocker): a sign-in published since the judge (a
  native sign-in worker can publish at any moment) refuses the whole placement with the existing line "You signed in
  as someone else. Open it again.", nothing taken, written or recorded. Once it passes, the item is taken, the block
  written, and the judged setter is recorded exactly under the judged binding (`commit_setter` reads no sign-in
  again, so the debit, the voxel and the setter are one outcome): nothing is judged again, and a stale row, a set
  socket or no Keystone in the cell records nothing (logged). A `--no-lend` process refuses a Keystone into a
  sleeping Work's socket with the asleep line. A joined seat's Keystone is judged
  by the same rule ("A joined seat's Keystone", below).
- **A joined seat's Keystone (protocol 121, `sockets::judge_joined`, `hosted_server/works_edit.rs`).** It is an ordinary
  placement, judged on the server as the joiner's verified npub before Mirror settles it or Strict stages it, and again
  right before the block is written; the setter is recorded right after, in the one shared world half of an edit, so
  the block and its setter land together or not at all. One each: a second Keystone from the same persona needs a ready
  villager hand, else "Someone else must set this one, or a villager's hand. A new day in a lively place can bring one." A set socket is refused, and a socket holding another block reads
  "Clear this socket." No seat record is kept for a joiner (`socket_seats` is this machine's seats only). A keyless
  joiner is refused before it takes anything ("Sign in to help raise it.").
  **Custody.** A refusal of a Cornerstone or a Keystone, for any reason, costs nothing: the server's copy was never
  charged, a Strict client's window comes back with the receipt, and a Mirror client, which took the block when it
  placed it, is handed it back by the rule a refused bed follows (only a paid placement the server's copy can cover, so
  a claim of a block not held is granted nothing). The reason comes as a `RefusedUse` notice of kind 255.
- **One Person setter per seat (S9-5 fix round).** Beside the participant rule, a local seat that has set a Person
  Keystone in the step sets no second one as a Person under ANY identity (a proven persona, another persona signed in
  after it, or the home credit signed out): it may still use a ready villager hand. The seat is kept beside its socket
  (`socket_seats: (index, seat)`, field 69, at most one entry per Person socket, seat below 8): never shown or sent,
  dropped at every boundary (wash, handover), cleared when the step completes, and it goes with its setter (a Removed
  Person Keystone frees its seat). Different local seats are different people, signed in or not: two
  people on one sofa set two Person Keystones (the participant rule, §3.5). Seat 0 signed out is the home credit, and
  on a world whose owner has bound it (the owner signed in, proven, at seat 0) it IS the owner's persona, so a Keystone
  set there credits the owner; one set at a sofa seat credits that seat, "a home player".
- **Breaks.** A Survival break of a Keystone in a Set or Frozen socket is refused ("The keystones hold the work
  now."), for a local seat and on the server for a joiner. A Set Keystone holds during the step too (so a player
  cannot take back and re-spend a Keystone by hand); `/we` and a Creative break still remove it, and a hand it spent
  comes back.
- **Every other writer.** A piston (a push whose head or any moved block would land in one; a sticky pull neither into
  one nor, since the S9-5 fix round, out of one: a pull whose stuck block sits in a guarded cell clears the head and
  pulls nothing; a head already standing in one may still be cleared; a push needs no source check of its own, since
  every cell it empties is filled behind it), the Plan
  stamp loop (direct and resumed: skipped at no cost, its item returned), the Architect's Plaque search and a falling
  block's landing never write a socket of a Work in its Keystones step, nor a Work's lamp or plaque cell while it is
  under way (`socket_refuses`, a runtime set rebuilt with the Build index). `/we` is never refused. A source lint
  (`test_integration/socket_lint.rs`) keeps every socket-table writer and every mover on the list.
- **The restore.** Every awake restore drops the setter of a socket in the step whose resident cell holds no
  Keystone (a cell not loaded is no evidence), and gives back a hand it spent: a Hand Keystone broken in a `--no-lend`
  session (where a carried Work has no break protection) costs the Work nothing at the next awake open.
- **Villager hands.** A Work in its Keystones or Raise step gains one hand on each day mark of its Place that comes
  while the Place is alive, up to `count - 1 - used` at Keystones and `hands - 1` at a Raise; a step's hands count
  from the day mark it began. As built (S9-5 fix round, review minor): the first works beat after a mark takes the
  day (`last_hand_day`, kept across a save) and gives the hand only if the Place is alive at that beat; the works
  phase runs right after the Places phase that took the mark and measured Life, so this is the Life at the mark. A
  day whose mark found the Place quiet gives no hand, however it does later that day. A hand is spent only beside
  the participant's own keystone (or at a seat that has set its own). The step completes on the works beat when
  every socket (each index below the Work's count) is Set: "Set a keystone" (deed 2) for each person who set one,
  never for a hand; the unspent hands go; a guest so named has lent the place a hand. Hands and setters are working
  figures. The window (S9-5 fix round, review minor) shows "Keystones set: n of 4." (a number about the Work), then
  the rule "Each is set by a different person, or by a villager's hand once you have set one. A new day in a lively place can
  bring a hand.", "A socket holds
  something else. Clear this socket." when one does, and "A villager's hand is ready: you can set the next Keystone yourself now." only
  when a hand is ready AND the viewing seat has set its own Keystone (its participant or its seat), so the hand is
  one it can use. (Wording: owner-note candidates.)

**As built (Tier 3 S9-6): the Grown step (the garden).** `works/garden.rs`.
- **The ring.** The columns round the footprint out to the site's clear radius (for the Lighthouse, 25 x 25 less the
  13 x 13 footprint: 456 columns, `ring_len`), each with a ring index (`ring_index`, `ring_column`; rows by z,
  columns by x, the footprint skipped). The step asks `kinds` kinds over `cells` columns (the Lighthouse: 3 over 24).
- **Growth events, never a scan.** Counted are (a) a sapling becoming a tree (`growth::advance_saplings`:
  `sapling_grows` takes the sapling's planting BEFORE the cell is cleared, `tree_grew` after the tree loop records
  each ring column whose topmost block is one of this growth's log or leaf cells, with that block's living kind;
  since the S9-6 carry-in by the column that grew, wherever the trunk stands: a canopy that tops a ring column counts
  even when the sapling stood outside the ring, with no planter when no Work recorded the sapling), and
  (b) a crop reaching its last stage (`grow_crop`, the one call of every crop writer: the growth pass, bone meal and
  fertiliser by hand, a dispenser's bone meal and a joiner's crop accelerator on the authority), recorded with the
  crop family's kind and the crop cell as its top. Each counts only in a ring column of a Work in its Grown step and
  at or after `step_started_tick`; where two Works' rings overlap (two adjacent Towns), in each Work whose ring holds
  the column, and a planting there is recorded in each (S9-6 carry-in). Nothing else is growth: grass or water exposed, spread, a placed leaf, log or ripe
  crop. A column is recorded once (`grown`: ring index, kind, top y, planter; at most 456, a refusable append).
  `test_integration/garden_lint.rs` pins each known growth write site to its hook, and fails an unlisted function
  that names `next_stage(`, `bonemeal_advance(` or `place_tree(`. It finds writers by those call spellings only: a
  new growth writer spelled otherwise, or a hook left in the wrong branch of a listed function, passes the lint, and
  the behaviour tests are what cover the listed sites (S9-6 carry-in, review minor).
- **The planter is captured at planting.** An accepted planting (a sapling, or a crop seed or reed: a crop with a
  stage still to grow) in the ring of a Work in its Grown step records `(cell, participant)` in `planted` (at most
  512, a refusable append; past it the planting is not recorded and its growth counts with no planter). A local seat
  (the placement arm, the sowing arm, the papyrus arm) takes its stamp before the item is taken (`judge_planting`)
  and the commit after the write records under that stamp (`commit_planting_local`, `keys::acting`): a planting is
  never refused, so a sign-in published in between records nothing, and the planting's growth counts with no
  planter. A joiner's planting (`apply_edit_world`) records its verified persona, a keyless joiner's nobody. Growth
  never resolves a seat: it takes the entry. A planting before the step or outside the ring records nothing.
- **The set stays current.** The `World::set_block` funnel (`cell_written`, outside the change test) drops a counted
  column on ANY write to its top cell (felling, decay, harvest, a hand-placed block of the same kind, the same block
  written again), and a planting on any write to its cell but a later stage of the same crop. Each entry has a
  runtime verified bit: a restore marks every entry unverified, a ring chunk arriving or leaving marks its columns'
  entries unverified, and each works beat re-reads at most 64 unverified entries world-wide (a queue, round robin): a
  top that no longer holds its kind, in a grown form (a ripe crop, or a log or leaf: `is_grown_form`; an immature crop
  of the same family is not), at its y drops the column; a top whose chunk column is not present waits; a missing
  section of a present column is air, so its column is dropped (a save omits an empty section: S9-6 carry-in, review
  major, which had re-queued it for ever and held the step). The step completes at the beat when no entry of the Work
  is unverified, every chunk column of the ring is present, and the kept kind tally reaches `kinds` and `cells`. So no single beat needs a full recheck: 456
  entries are verified within 8 beats of the last invalidation.
- **The end.** "Grew the garden" (deed 3) for each planter's participant with at least 4 columns in the set; a
  guest so named has lent the place a hand; `grown` and `planted` clear and the step advances. Both also clear at
  every step change (`build::advance`), so nothing recorded before the step counts in it.
- **The restore** (`garden::reconcile`): a planting whose resident cell holds no sapling and no crop is dropped (a
  cell not resident is no evidence); every counted column is unverified (`invalidate_all`, after the reindex).
- **Row check.** A planting once, in a ring column; a grown column once, below the ring's length. `planted` and
  `grown` stay working figures: never shown, never sent, dropped at every boundary. The ring check's arithmetic is
  widened (`ring_index` in `i64`, `ring_column` checked), so an extreme saved column is a refusal at decode, never an
  overflow (S9-6 carry-in). The window shows the Grown step's line (S9-6 carry-in, `works_ui::garden_line`): "Garden
  grown: n of 24 columns, k of 3 kinds." (the Work's set, each number at most its need; nothing about a person;
  wording an owner-note candidate).

**As built (Tier 3 S9-7): the Raise step.** `works/raise.rs`.
- **The hold.** In a Raise step a local seat holding Use on the Foundation Stone (the press or the held button,
  cursor captured, not sneaking, alive, no panel open) takes or refreshes a hold every tick it holds
  (`GameState::refresh_raise_holds`, before the works phase on every path; `raise::hold_local` inside the seat's
  sign-in commit under one `Stamp::at` read, the participant from `keys::acting`, which binds an unbound home credit
  for a proven persona). Sneak + Use still opens the window. Any other seat releases its own holds. Holds are runtime
  only (`World::works_holds`): never saved, never sent, never shown as a number about a person. The ItemAction the
  first draft named is not built: a joined seat holds nothing until S9-9.
- **Stale holds never fill the cap** (S9-7 carry-in): before the cap is counted, a seat's hold takes away this Work's
  holds that can never count again (released, past the lease, of another step, or taken at the same seat under another
  stamp), so eight personas holding in turn at one seat never lock out a ninth.
- **When a hold counts** (at a works beat, `raise::beat`, after `sockets::beat` so a hand accrued in the same beat
  counts): its last refresh at most 200 ticks before the beat (`HOLD_LEASE`: 200 counts, 201 does not); not released;
  its seat's body alive at the works phase with feet within 12.0 blocks of the stone's centre (squared, at most 144;
  the authority reads its local, not server-simulated, players, a dedicated server has none); its seat's `Stamp::at`
  still the one it was taken under; and it belongs to the step current now (stage, step and the tick it began: every
  step change ends every hold). At most 8 holds a Work, one per participant, the participant recomputed at the beat
  (so the home credit and its bound persona hold once, and each sofa seat holds for itself, once however often it
  lets go and holds again).
- **The step completes** when distinct counted participants plus `hands_ready` reach `hands`, with at least one real
  holder. `hands_used_raise` records the hands used (`hands - holders`, at most those ready).
- **Two sizes** (`raise::size_of`): full when distinct participants among the Keystone `Person` setters and the counted
  holders are at least 2, `hands_used_keystones * 2 <= count` and `hands_used_raise * 2 <= hands`; else lesser. A
  `Washed` setter fills its socket and is no one. Keys are compared, never names.
- **Raising day, one commit** (`raise::raise`): the lamp cell and the plaque cell must hold air or a snow layer, else
  nothing happens, the holds stay and the window shows "Clear the lamp's place." or "Clear the plaque's place by the
  stone."; then the lamp (the Lantern, block 380) and the Work Plaque through `World::set_block` (pushed as block
  changes on the authority, remeshed standalone, in the same tick), `finished_day` (the Place's day mark), `size`,
  `raisings`, "At the raising" (deed 5) for each counted holder whose seat is one of the place's people
  (`AuthorKey::Local(seat)`; a guest's hold counts toward the hands but has no deed), the people surge
  (`Place::lift_life(RAISE_SURGE)`, 150 of 1,000, clamped, the easing remainder cleared, then carried by the ordinary
  easing; saved with field 64 and digested), the Feast effect once (`World::note_feast(stone, SURGE_GUESTS)`), the
  indexes and the halos rebuilt (`build::reindex`), `rev` bumped. The Site Board's Work row ticks (it is derived from
  the finished row). **All or nothing** (S9-7 carry-in): each cell must also be writable (inside the world's height,
  in a column the world holds) and the row's change is accepted by the table before either block is written; the lamp
  is written standing (meta 0). A row whose Work reaches outside the world is refused by `state::check_row` ("a Work
  that reaches outside the world", through `def::fits_world`), so the decode, the restore and every table write refuse
  it.
- **Restore mid-Raise.** Every restore (`works::save::reconcile`) drops every hold; step and `hands_ready` come back.
- **Window.** "Hands on the Cornerstone: n of 4." (holders now plus villager hands ready, at most `hands`), "Villager
  hands ready: k." when any, "Hold Use on the Cornerstone together, within 12 blocks of it. Sneak and Use opens this
  window.", and the line of a cell that blocks the raising now (S9-7 carry-in: read from the cells each time the
  window draws, so a cleared cell clears the line before the next attempt). A plain Use on the stone in its Raise step
  shows "Hold Use together to raise it. Sneak and Use opens the window." (`raise::RAISE_USE_TOAST`). Wording:
  owner-note candidates.
- **Not built in S9-7:** the beam (a client-side presentation pass from the lamp cell, 256 / 128 blocks), joined holds
  (S9-9), "Raise it again together" (deferred with call 7), the halo of a Work carried asleep in a `--no-lend`
  process (its rows are not installed there, so its gift does not hold in that process).

### 3.5 Two sizes: alone, and together (W13, W14, owner 2026-11-15)
Every Work can be raised in two sizes. Nobody is locked out of a Great Work, and raising one with another person
still gives what cannot be had alone. (The first draft required two real players for every Work; the owner
replaced that with two sizes.)

- **The lesser Work (one player is enough).** For `Keystones` and `Raise`, each world day the place stays alive
  adds one "villager hand", up to the number the step still lacks. A hand fills a keystone socket that the player
  has crafted and placed a Keystone beside, and counts as one body at a Raise. The player must still set at least
  one keystone and be at the Raise themselves. Any Work completed with fewer than two real players stands as the
  **lesser** Work.
- **The full Work (at least two real players).** A full Work has at least two real players and no step filled by
  more than half villager hands. Every other keystone is set by a different real player, and every other hand at
  the Raise is a real, different player. With the Lighthouse (4 keystones, a Raise of 4) a full Work on a small
  server uses villager hands for at most half of each step (2 and 2), and the rest must be real, different
  players; a step filled entirely by real players is always full. A Work with two real players but more than half
  of a step in villager hands stands as the lesser Work.
- **A lesser Work can become the full one later.** Nothing is torn down. When a second real player is of the
  place, the Foundation Stone offers "Raise it again together": the villager-set keystones are reset one by one by
  real players, and a new Raise is held. The plaque keeps the first raising's line.
- **What differs.** The gift (§3.7) is smaller for a lesser Work; the plaque of a lesser Work names its maker and
  "the hands of the village", where a full Work's plaque lists every person's deeds (§4.2). The Foundation Stone
  window states both before the Work is begun, in plain words, with no pressure to wait.
- A definition gives both gift sizes (`gift_lesser`, `gift_full`); `works_lint` fails a Work that lacks either.
- `hands` in a definition may not exceed 8.
- **The participant rule (as built, Tier 3 S9-3, `works/keys.rs`).** A local seat acts as `Npub` of its proven
  persona (seat 0 signed in, proven), as `Home` (seat 0 without one) or as `Seat(n)` (every other local seat, see
  "A sofa seat is a person" below); a joiner acts as `Npub` of its verified
  persona. `participant(work, key)` resolves `Home` to `home_as` when it is bound, so on an owned world seat 0
  signed in as the owner and seat 0 signed out are one participant once `home_as` is bound to the owner; `Someone` (a
  carried home credit or sofa seat) is nobody. `home_as` and every name in a deed come only from a persona **proven** at that moment:
  seat 0's persona as `persona_bound::proven_persona` reads it (a live QR pairing or an answered challenge) inside
  the pick's commit (`persona_bound::commit_at`, under the publication's lock and the stamp's generation). An
  offline cached identity, an unproven pasted pairing and seat 0 signed out count as no
  persona: seat 0 then plays as `Home`. A pick sets `home_as` to the picking persona when it is proven and the world
  has no saved owner or that persona **is** the saved owner (`WorldMeta.owner_pubkey`, `works::keys::home_for`);
  otherwise it leaves `home_as` unbound, so "Chose it" is `Home` (which names no one) or the proven persona itself.
  The saved owner is never bound on its own (owner-path fix: a world's first save claims whatever key is published,
  an offline cached one included, so the saved owner proves nobody); a different proven persona on an owned world is
  a second person and does not take the owner's home credit. In S9-3 the pick is the only production write that
  binds `home_as`; `acting` is the entry later local actions take (S9-4 on: Build steps, Keystones, the garden, the
  Raise) and has no production caller yet. From then an unbound `home_as` is bound by the first proven persona
  acting at a **local** seat (`acting`, never a joiner) that `home_for` allows (on an owned world, only the owner),
  once: every `Home` in the row's deeds, thanks, `laid`, `planted` and `grown` becomes
  that npub (`rewrite_home`), a deed both held collapses to one, and two tallies merge capped. The "Chose it" deed
  is recorded once, for the participant. The persona is read with its sign-in generation in one read
  (`persona_bound::Stamp::at`) and the commit re-checks that binding (`persona_bound::commit_at`), so a sign-in
  between the window's check and the write refuses the pick.
- **A sofa seat is a person (as built, 2026-12-14).** Two people on one sofa are two people for everything a Work
  counts: Keystones, the Raise, Laid, choosing, the garden, thanks and Ribbons. Until then every local seat but a
  signed-in seat 0 was the one home credit, so two people side by side could only ever raise a lesser Work, and the
  second read "Someone else must set this one.".
  - **The key.** `WorkKey::Seat(n)`, n 1 to 7 (`keys::local`). Seat 0 is unchanged: it is the home credit and binds to
    the owner's persona as above, so the owner signed out and then in, or joined from another machine with the same
    persona, is still counted once. A `Seat` never binds to a persona.
  - **It is the chair, not who sits in it.** It stays one participant when it changes hands, in a later step or a
    later session: a second player at a seat that has set its Keystone, or given its thanks, has done so too. So
    nobody is counted twice by swapping controllers at one seat. One person who plays at two seats counts as two, and
    one person with a second controller can raise a full Work in their own world; that is accepted (it is their world,
    and nothing is convertible). A player who leaves moves every later seat down one, as everywhere in split screen.
  - **No name, no number.** It is "a home player", as the unbound home credit is, on every screen and to a joiner. The
    picker for a thanks tells two of them apart only as "a home player (1)" and "(2)", the order on the list, the
    people with names first.
  - **Older saves.** A finished deed stays credited as it was. A Keystones step under way names the seat that set each
    Person Keystone (`socket_seats`), so a sofa seat's goes back to that seat when the world opens
    (`keys::seat_the_setters`), and the owner may then set one.
  - **It never leaves the machine.** A fork, an export and an import drop it with every other person. A handover makes
    it `Someone`, as the home credit; as several people are then one nobody, only their first thanks and its Ribbon go
    along (`SavedWork::one_thanks_each`), and the receiver refuses a copy that still names a seat.
  - **Not covered.** A visiting machine's second seat has no verified persona and still counts for nobody (§7).

### 3.6 Raising day
When a `Raise` step completes: the Lamp (or the Work's final piece) is placed by the authority, every body present
gets the existing Feast effect once (a Feast surge at the spot through `World::note_feast`, the same size whatever the
number present), the place's Life gains a people surge of one fixed size, and each player present who is of the
place is recorded "at the raising".

As built (S9-7): see "As built (Tier 3 S9-7): the Raise step" in §3.4. "Present" is a counted holder at the completing
beat; "of the place" is the holder's seat among the place's people. The surge is a direct lift of `Place.life` on the
authority (`RAISE_SURGE` = 150 of 1,000), not a bloom-only effect.

### 3.7 Gifts
A gift is a rule that holds while the Work stands and the place is alive.

| Work | Gift | Rule |
|---|---|---|
| The Lighthouse (id 1), built first | Quiet nights reach further | full: the `safe` freedom covers the columns within 6 more chunks of the place's edge (21 x 21 in all) and the lamp is visible from 256 blocks (a beam drawn client-side). Lesser: 3 more chunks (15 x 15) and 128 blocks. A death in the halo keeps everything and returns the body at this place's Hearth (T §6.3) |
| The Station (id 2) | The place becomes a junction | a world can hold one working Gate arch without it; a finished Station lets its place hold up to 4 more (lesser Work: 2 more). Specified in `2026-11-15-between-worlds-and-safeguarding.md` §5.1 |
| The Library (id 3) | Drawings people leave for anyone | a shelf of Plans their makers chose to leave. Anyone admitted may take a copy, build it and adapt it, after the plaques and the maker have gone. Rules in §3.7a. **Offered only in a world that stays on without its owner**, on a Keep or a dedicated server (W15): a library has to be there when its owner is not. In any other world the Cornerstone's window shows it greyed with "A Library stands in a world that stays on when its owner is away. That means a Keep or a dedicated server." |
| The Aqueduct (id 4) | Helps the next place | each neighbouring Place within 16 chunks has its Food `need` reduced by a quarter |

#### 3.7a The Library's shelf (W16; built, "As built" at the end of §3.7 and here)

A plaque already lets anyone copy the Plan behind a building. It cannot outlast the building, and its copy cannot
become the parent of a new drawing. The Library adds those two things. It takes nothing automatically.

1. **Leaving is the maker's choice.** Only a Plan's maker can leave it, one drawing at a time, at the Library. The
   window says before the press: "Anyone who comes here can copy this, build it and change it." That press is the
   permission, so no record of who drew what first is needed. Keeping a drawing private, saving it to a file or
   selling a Master stay as they are.
2. **One meaning.** No licence is shown or chosen. A drawing left here may be copied, built and adapted. Someone who
   wants it built but not adapted leaves it at its plaque.
3. **A copy can be a parent.** A Library copy may be named as the parent of a new capture. The new drawing belongs
   to whoever made it. They may leave it here in turn, keep it or use it elsewhere. Its history says which drawing it
   came after. A plaque copy keeps its present limits.
4. **No names and no numbers.** The shelf shows the drawing and its two-word name. It never shows who left it, how
   often it was copied or an order of popularity. There is no thanks button and no prompt to contribute.
5. **The maker can take it down.** New copies stop. Copies already taken, buildings and later drawings stay with the
   people who have them, and the window says so before the press. The world's owner can also remove a drawing, because
   it is their computer. Nobody else can, founders included.
6. **Ideas travel and materials do not.** A copy carried to another world uses that world's blocks, prices and rules.
   No world looks up or lists another world's shelf.
7. **Knowledge outlasts a bad season.** While the place is alive a copy is free. While it is quiet a copy costs the
   usual 1 Blueprint Paper, and nothing can be added. Drawings never disappear because a place went quiet. If the
   Library is broken the shelf waits in the save for the next Library in that place.
8. **Size.** A lesser Library holds 16 drawings and a full one 64, inside the world's existing share for kept Plans.
   The bound protects the save file. Raising the lesser Work to a full one keeps the shelf. One visitor's drawings may
   fill half of a shelf (8 or 32), so there is always room for somebody else's. The player on the computer that keeps
   the world is not held to that. Every shelf in a world together may hold half of its share for kept Plans, so plaques
   and buildings always have room.
9. **What is kept.** The washed body, the maker's mark and the parent hashes, in the same save as the press. A drawing
   is on the shelf only after that save commits. A save that commits and fails at a later step has still left it (or
   taken it down), and the maker is told so. An export keeps the drawings and drops every mark that names a maker.

**How the host knows the maker.** Every captured Plan has a key pair of its own, and only the persona who captured it
keeps the secret (B §3.2). To leave a drawing the maker's game signs the host's fresh challenge with that secret, as
"Show this is mine" does (`plan_claim`), under a message domain of its own so neither signature passes as the other.
The host checks the signature, the persona it verified at the join, the design and the mark before it keeps anything.
A copy does not carry the secret, so its holder cannot leave it. A Plan captured while signed out has no kept secret
and cannot be left. Taking a drawing down asks for the same proof, or the persona recorded with the drawing.

The limit: a key proves who captured this Plan, not who thought of the building. Anyone can measure a building they can
reach and draw it themselves. Never describe the shelf as proof of an idea's origin.

Each Work has its own definition file and an "As built" note here. The Lighthouse's wider safety is a halo answered by `places::safe_at` (T §3.3),
the seam S1 builds (with an empty halo list; S9 fills it), which returns the source Place, so no call site changes
when it lands: a safe footprint
wins over any halo, and where halos overlap the Place with the lowest key is the source (T §3.3).

As built (S9-7): `works::raise::rebuild_halos` (from `build::reindex`, so at every pick, step, removal, raising,
restore and wash) gives each raised Work of a standing Place, in that Place's incarnation, a halo of the footprint
plus `extra_chunks` from its gift (full 6: 21 x 21 chunk columns; lesser 3: 15 x 15). `Places::set_halos` keeps the
list sorted by source and an index by 16 x 16-chunk-column bucket (a 21-column halo is entered in up to nine buckets);
`safe_at` reads the one bucket of the queried column, and a halo answers only for its source's own incarnation, so a
later Place at the same key gets nothing. `raise::live_gift(world, place, id)` (for S12b) is the size while the stone
stands and the Place is that incarnation and alive. A local seat's death in a halo keeps everything and returns at the
Hearth (its client's `death_place`). Since S9-9 the authority's rule for a joiner is the same (`hearth_return::death_place`
for every body; `death_place_footprint` is gone), and the joiner is told the outcome (`DiedOf.kept_at_hearth`, §8).

**As built (S12b, 2026-12-08): the Station (id 2).** `assets/works/station.json`, three stages on a 13 x 13 footprint, 22
layers: **Hall** (a square cobblestone hall round the stone, walls at distance 5, a three-wide door in each side, glass
windows, a roof; Build), **Clock tower** (a 5 x 5 tower on the roof, glass east and west; Build, then **Keystones 2**, the
sockets north and south at Work layer 11), **Clock room** (a floor, the lamp's plinth, a glass room, a roof and a finial;
Build, then **Raise 2**). The lamp (the hand Lantern) is set at `[0, 18, 0]`, the plaque at `[0, 1, 4]` inside the hall. The
stage Plans are made by `works::station_gen` (`#[ignore] regenerate_station_plans`) and pinned by
`the_station_plans_match_their_generator`. Site: the Town rule of §3.3 with `min_height_above_sea` 2 (its line gives that
measure) and the same clear ring. Gift: kind **`Junction`**, `extra_arches` 4 (full) and 2 (lesser); the
`GiftDef` numbers a kind does not use default to 0, and only a `QuietNights` gift builds a halo (`raise::extra_chunks`,
`places_client::halo_reach`), so the Station gives its place no wider quiet nights. The rule itself is B §5 "As built
(S12b)". No save or wire change: a raised Station is a field-69 row like the Lighthouse's.

**As built (the authority's side, 2026-12-13).** `works/library_shelf.rs` holds the rules, `library_shelf/proof.rs`
the maker's proof and `library_shelf/save.rs` the save. The window and the wire follow below.

- **Where it lives.** A shelf is a row per drawing inside the Plan keep. The washed bodies are the keep's own, so a
  body stays while a plaque or a shelf names it and its 12 MiB share covers both. The rows are `WorldSave` field 71
  (Spec 02).
- **The proof.** Domain `AxeNStax/plan-shelf/v1`, over the act (leave or take down), a one-use nonce, the mark, the
  design hash, the world session, the Place and its incarnation, and the persona. A wrong answer uses the nonce up.
  A persona has one challenge open at a time. The place, the Library and the shelf are judged again at the answer.
- **The save.** `proof::leave` holds the drawing back, the caller saves in the same tick, then `settle` puts it on
  the shelf or `withdraw` removes it. `put_back` undoes a take-down whose save failed. Both go by what is on disk
  (`save_failure::SaveFailure`): a save has failed only if the next open would not find it. A directory sync or a
  joiner's record that fails after the commit is logged, and the next save finishes it.
- **The limits** (2026-12-14, `library_shelf/limits.rs`). Each is asked when a drawing is left, both before the
  challenge and at the answer. None is asked of a save, an import or a handover, so a world past one keeps every
  drawing it has.
  - *Half a shelf for one visitor.* Counted by the persona recorded with each drawing. A local seat passes
    (`Leaver::Here`); whoever joins does not, a paired operator included. The window says so before the press, without
    a number: "The rest of this shelf is kept for other people's drawings. Take one of yours down to leave another."
  - *Half of the keep's share for all shelves.* 6 MiB of the 12. Every body a shelf names counts, once, **whether or not
    a plaque names it too**. Counting only the bodies no plaque names would let the total pass half later, when the
    plaques come down. A body already on another shelf adds nothing.
  - *One block at a spot.* A drawing with two blocks at one position, or more blocks than its box has positions, is
    refused by the shelf alone. `plan_wash::is_sound` still allows it, because two shipped Plans are like that. No
    capture is.
  - *Marks.* A drawing from elsewhere brings a row to `plan_marks`. A new row is refused once the two Plan tables, which
    share one 2 MiB cap, are past three quarters of it, so a capture made in the world still gets its mark. Taking a
    drawing down leaves its row, because copies people hold are vouched for by it.
- **Known limits.** A person with several personas has a half with each. A row in `plan_marks` is never freed, so a
  world past three quarters takes drawings captured in it, and ones it has met, and no others.
- **The parent right.** A Library copy carries `PlanLicense::LibraryCopy` in the licence field no window shows.
  `PlanData::may_be_parent` is a Master or a Library copy. Everything else still asks for a Master, so a Library
  copy is never sold as one and never left on a shelf. A building made from it is washed as any other, so that
  building's plaque copy is no parent. Saving the copy to a file drops the right too.
- **Order.** By the two-word name, then by design. The order of arrival is not kept.
- **Taking down** works while the place is quiet and while no Library stands. After an export, import or fork no
  maker is recorded, so only the owner can do it.
- **An ended Place.** A shelf goes only when the world forgets its Place (a removed Hearth's kept days ran out).
- **The limit still holds.** Whoever draws the same building again has a Plan and a key of their own. The same
  design is on one shelf only once, but the shelf cannot say who thought of it.

**As built (the window and the wire, 2026-12-13; protocol 121, Spec 04 §4.2l).** A raised Library's Work Plaque shows
**Look at the drawings** under its guide. The button opens the shelf.

- **What it shows.** Each drawing's two-word name and the one it was drawn after; the price of a copy ("Free here" or
  1 Blueprint Paper); how many drawings the shelf has room for. A quiet place says so above the list. It names nobody
  and counts no copies. `library_shelf/view.rs` builds it for a local seat and for packet 85 alike.
- **A copy** takes a plaque copy's path: the same read, offer, payment, refused-marks check and grant, with the shelf's
  drawing for its body. The host judges the whole of it again at the take. The licence is not sent: the client asked a
  shelf, so it marks what arrives as a Library copy. It may then be the parent of a capture.
- **Leaving** lists only the Masters in the bag that this persona drew on this computer, with rule 1's words above the
  buttons, and nothing while the place is quiet, the shelf is full or their half of it is. The body goes up, the host sends its challenge, and
  the maker's game signs only if the act, design, mark and persona are the ones it chose. The host saves the world before
  it says "Your drawing is on the shelf." A save that changes nothing leaves no row, no body and no mark.
- **Taking down** asks twice, with rule 5's words before the second press. A failed save puts the drawing back.
- **The owner.** At a local seat the world's first player is its owner and can take any drawing down. **A server that
  stays on does not know its owner in play today.** A Keep is started without being told whose it is. A dedicated server
  knows its paired operator, but grants them anything only over a join bound to its channel, and it takes WebSocket joins,
  which have no such binding (Spec 08 §9.0.5). So there only the maker takes a drawing down in play, and the owner opens
  the world on their own computer. Nothing on the wire says who the owner is.
- **Who can do what.** Everyone admitted can look. A guest copies and is told "Sign in to leave a drawing of your own." A
  Strict seat looks, with one line saying why there is nothing to press. On a visit the second split-screen seat is told
  "On a visit, the first player looks at Great Works." (unreachable today: a shared world takes one player per computer) The browser's own worlds look and copy; it keeps no marks, so it
  leaves nothing.
- **Where the host's own client saves the world** (a Library raised on a Keep or a dedicated server and then opened at home with
  visitors), a visitor cannot leave a drawing: "Visitors leave drawings here while this world runs on a Keep or a dedicated
  server." A drawing taken down
  there by its maker is saved with everything else at the next save.
- **Known limit.** The Plan comparison window still asks for a Master, so it does not compare a building with a Library
  copy.
- **Not built.** Taking down by proof as a second persona is a rule of the authority's with no button and no message. The
  shelf says nothing about who thought of a design, and must never be described as if it did.

**As built (S18, the building, 2026-12-13): the Library (id 3).** The Work and the room on its shelf. The drawings and
the shelf's window are §3.7a's.
- **The hall.** `assets/works/library.json`: 17 x 13 (the long side east to west) and 20 layers, three stages. **Reading
  room** (stone walls on a cobblestone course, dark oak posts, tall windows, the door three wide in the south side,
  bookcases along the north wall and the ends; Build, then **Keystones 2**, at eye level each side of the door with a low
  bookcase behind to aim at). **Roof** (dark oak, stepping up to a ridge, open inside; Build). **Lantern** (a glass lantern
  over the middle of the hall; Build, then **Raise 2**). The books are Red, Green and Blue Wallpaper, 24 in all; no new
  block. There is no floor: the ground inside stays as the builders made it, level with the door, so nobody has to jump to
  go in. The Cornerstone stands in the middle of the hall and the lamp at `[0, 14, 0]`.
- **Where the shelf is read.** The plaque is set at `[0, 1, -3]`, on a lectern in front of the north window, the first
  thing seen from the door. `works::library_gen` makes the Plans (`#[ignore] regenerate_library_plans`), and its tests walk
  a visitor in.
- **Site.** `min_height_above_sea` 2, `clear_radius` 3 and `site.needs_always_on`. The lint allows `needs_always_on` on the Library
  alone, because the refusal names it.
- **In a world that stays on.** A server that owns its world and has no local seat marks it (`Works::always_on`, set in
  `HostedServer::start_inner` by `stays_on_without_its_owner`): a Keep's (`--keep-world`) and a dedicated one. These are
  also the servers that save their own world, so a visitor can leave a drawing on either. A lending host, `--solo-hosted`,
  a `--no-lend` host and the browser never mark it. The mark is never saved or sent. `site::check` asks first, so
  `works::pick`, the local window and the joined one (packet 85's `choices`) all answer "A Library stands in a world that
  stays on when its owner is away. That means a Keep or a dedicated server." A guest is told that too, not to sign in,
  which would not help.
- **The same world opened elsewhere.** Only beginning a Library asks this. One under way goes on and one raised stands,
  with its shelf, wherever the world is opened; nothing is removed. If it loses its Cornerstone in an ordinary game,
  another cannot be begun until the world is back on a server that stays on.
- **The shelf's room.** Gift kind **`Shelf`**, `drawings` 16 (lesser) and 64 (full). `works::library::standing(world,
  place)` gives `Shelf { capacity, alive }` for the Library that stands, and `None` when none does. A quiet place changes
  only `alive` (rule 7). `None` is never a reason to drop a kept drawing: the Library may be broken, or its Cornerstone's
  chunk not loaded.
- **Not built.** Raising a lesser Work again as a full one (§3.5) is not built for any Work, so a lesser Library stays at
  16 for now.
- **Save and wire.** Field 69 and slot 2 of `PlaceView.works` carry it with no change of shape. Format 91 (the shelves' field) and protocol
  121, both unreleased, stand for ids 3 and 4 together (Spec 02, Spec 04).

## 4. Who did what (W6, W12)

### 4.1 Deeds
For each Work the authority keeps a **deed list**: `(DeedKind, part: u8, AuthorKey)`, appended when the thing
happens, deduplicated.

| Deed on the plaque | Recorded when |
|---|---|
| Devised by | the Plan's maker, if this is a player-devised Work (later; bundled Works show "A work of the old builders") |
| Chose it | the member who picked it at the Foundation Stone |
| Laid the <stage> | each player who is the recorded author of at least 32 blocks of that stage's Plan (hand-placed), or who started that stage's crew build |
| Set a keystone | each player who set one |
| Grew the garden | each player who planted at least 4 of the cells that counted (as built S9-6: deed kind 3, the planter captured at planting, at least 4 counted columns at the step's end) |
| Worked the winch | each player who set a blimp target or held a crank while a stage of this Work was under way within the rig's reach, at least 10 times |
| Reworked the design | (later, with player-devised Works) the maker of a Plan in the lineage |
| At the raising | each member present at a Raise (as built S9-7: deed kind 5, each counted holder at the completing beat whose seat is one of the place's people) |

No deed carries a number. A player appears once per line. The order within a line is the order the deeds happened.

### 4.2 The plaque
A finished Work places a **Work Plaque** (block 391, allocated in S9-1; reuses the Architect Plaque layer). Its window shows the
Work's name, the day it was finished, and the deed list as lines of names, like the credits of a film. It is sent
only to a player who opens it, as a private, request-scoped view on the pattern of the Hearth view (T §11.3), never
as one of the block views streamed to everyone holding a chunk. As built (S9-9): packet tag **85**, `WorkView`, both
ways (83 and 84 went to S12a's `GateState` and `GateEntered`); §8. Names are by current
roster name, sanitised as the Hearth's are, capped at 16 names a line and the line "and others" beyond. Players
without a verified key appear as "a traveller".

This shows named people. It is a record of what was done at one build in one world, not a score; §5 records it
against the hard lines.

### 4.3 Thanks (W7, W8)
- Anyone on the deed list may leave **one thanks per Work**, for **one other person on the list**, for **one part**
  (chosen from the Work's stages and deed kinds: "for the lamp room", "for the winch"). Never to oneself. No free
  text. It cannot be changed or withdrawn once left.
- **On raising day** the plaque window opens for everyone present with the thanks page first. **Later**, any time,
  at the plaque. So nobody has to be there on the day.
- A thanks **waits** at the plaque. When its receiver is within 8 blocks of the plaque, only they see a small light
  on it; using the plaque shows "Someone left you thanks" and the list: giver's name, the part, the day.
- **The keepsake**: for each thanks received, the receiver may place one **Ribbon** (block 392, allocated in S9-1; reuses a banner
  layer) anywhere they may build. The Ribbon's block entity holds the thanks (`work id`, `part`, `from` name as it
  was that day, `day`); its window shows "Thanks from <name>, for the <part> of <work>." A Ribbon drops nothing
  when broken and can be re-placed from the plaque. It is a thing of this world and is never an item, so it cannot
  be carried anywhere (W8), and world export drops it (it names a person). As built (S9-1 fix round): the wire item decoder refuses both ids, as it refuses an unregistered id, so no joined request (a drop, a frame, a Creative give) makes either an item; a stack of either that a save, an archive import or a received handover holds anyway (made by an older build) is dropped as it is read, an export writes none, a dispenser ejects none, a Plan file is admitted and written without their cells, and a Builder commission never asks for one.
- **Visitors' thanks**: anyone admitted who is not on the deed list may thank **the Work** once: the plaque gains a
  garland (up to 8 garlands drawn; no number shown, and nothing is recorded but a count capped at 255).
- Villagers do not give keepsakes.

**As built (S9-8, local seats; 2026-12-06).** `works::plaque` and `works::names`; the window is `works_plaque_game` /
`works_plaque_ui`. Joined seats got "Great Works are raised on the host's own screen for now." until S9-9; since S9-9
they read the plaque, thank, hang Ribbons and leave garlands through packet 85 and `ItemAction::Work` (§8).
- **No stored names.** Field 69 keeps `Thanks { from, to, part, day }` and Ribbon rows `(cell, giver)`: keys only
  (`field_69_holds_no_name`). Every name is drawn at display by one resolver, `works::names::label`: an npub is its
  live roster name, else its Place member or pending row's `last_name`, else "a traveller"; the unbound home credit
  and a sofa seat are each "a home player"; a carried one "someone who was here". A seat's own label ("Player 2") is never used. A Ribbon's
  window therefore shows the giver's name as it is now, not as it was on the day (the design text above said "as it
  was that day"; changed so no name is stored).
- **The plaque** (`view_body`, the one body both routes will use): the Work's name, "Raised on day N." and a size
  line; "A work of the old builders"; a lesser Work adds "<chooser> and the hands of the village"; then one line per
  deed kind ("Laid the <stage>" one per stage), names in deed order, a person once a line, at most 16 names and then
  "and others". A washed Work (no deeds) reads "Raised by the people of this place." and names nobody.
- **Thanks** (`thank`): only a participant on the deed list, once per Work, to another **person** on the
  list, a home player among them (never itself, never `Someone`), for one **part**: a stage of the Work ("the
  footing", "the tower", "the garden", "the lamp room"; the design's deed-kind parts such as "the winch" are not
  offered). Final. Committed inside the seat's sign-in check against the row and the `rev` the window is showing (refused
  "The plaque changed. Open it again." or "You signed in as someone else. Open it again."), and only if it fits field
  69's cap ("This plaque has no room for more."). **Fixed (0.6.0):** the press was judged against the `rev` of the
  opening. Raising day opens a window for every seat in reach at once, so the first seat's thanks made every other open
  window stale: the next seat's "Give thanks" was refused, and its "Hang a ribbon" armed a Ribbon that was dropped at the
  next tick without a word. The window is drawn from the live row each frame, so its presses are judged against that.
- **The light**: a local seat whose feet are within 8.0 blocks of the plaque, with a thanks to its person whose
  Ribbon is not hung, sees a small sparkle on it (draw time, read from one sign-in read).
- **Ribbons**: "Hang a ribbon" on a waiting thanks arms the seat ("Use an empty space to hang the ribbon."); its next
  Use hangs it at the face it aims at (`place_ribbon`, the one writer): an empty (AIR) loaded cell in the world, not in
  another's Plot in Survival, not in a Commons; the row is recorded first and the block written after. One per thanks;
  a Ribbon broken by any path drops its row (the `World::set_block` funnel), so it can be hung again from the plaque.
  The arm drops on that Use, a back press, death, a world change and any new opening of the plaque. Using a Ribbon
  shows "Thanks from <name>, for the <part> of <work>." (a toast), or "A ribbon." with no record. The restore drops a
  Ribbon row whose loaded cell holds no Ribbon.
- **Garlands** (owner call 3): a visitor (not on the deed list) may leave one per session ("Leave a garland"); a
  runtime set per Work (`World::works_garlands`, at most 255 givers), never saved, checkpointed, sent or digested,
  cleared at world close; at most 8 drawn, never shown as a number.
- **Raising day**: each local seat alive within 12 blocks of the stone when the Work is raised gets the plaque window
  (thanks page first).

### 4.4 State
**As built (S9-2, 2026-12-04).** The field is **69**, `works: Option<SavedWorksBlob>` (fields 67 and 68 went to Plan
marks and Gates first), layout revision 17, footer 86 (Spec 02). It is one blob, the bincode of
`SavedWorks { works: Vec<SavedWork>, spills: Vec<SavedSpill> }` (`works::state`; `spills` added in the S9-4 fix
round: a stage build's lock waiting to spill at its anchor, `SavedSpill { anchor, lock: Vec<(BlockId, u32)> }`, no
person), capped at 1 MiB with a per-Work reservation, so no write
sequence makes a field the next load drops. A row holds `id`, `place`, the Place's `incarnation`, `stone`, `stage`,
`step`, `step_started_tick`, `started_day`, `finished_day`, `size`, `home_as`, `stage_anchor`, `stage_starter`,
`stage_starter_proven` (S9-4 fix round 2: the starter was a proven persona, so only that persona may Stop), the
hands, `sockets` (`Setter::Person(WorkKey)`, `Hand`, `Washed`), `socket_seats` (S9-5 fix round: `(socket index,
local seat)` beside each Person socket set at a local seat, at most eight entries, a seat below 8; this machine's
own, never shown or sent, dropped by the wash and the handover's copy), the working figures `laid` (per person the cells laid, at most 32, since the S9-4
fix round), `planted`, `grown` (never shown, never sent, not a score), `deeds`, `thanks` (no `from_name`), `ribbons` and `raisings`. Persons are `WorkKey`s
(`Npub`, `Home`, `Someone`, `Seat`), never an `AuthorKey` or a name. A fork, an export and an archive import wash the field
(setters become `Washed`; deeds, thanks, Ribbons, `home_as`, the starter and the figures go; an export writes Ribbon
blocks as AIR); a handover's copy keeps npubs and makes `Home` and `Seat` into `Someone`. Not built in S9-2: the plaque view (a
washed Work is meant to read "Raised by the people of this place.", S9-8) and garlands, which have no saved field at
all (owner call 3: a runtime set for the session, S9-8). Opening a washed world restores its rows and shows nothing
of them yet. The design text below is kept as written.

`WorldSave` field 67 (as designed), `works: Option<SavedWorks>`:

```
SavedWork { id: u8, place: PlaceKey, stone: (i32,i32,i32), stage: u8, step: u8, started_day: u32, finished_day: Option<u32>,
            sockets_filled: Vec<(u8, AuthorKey)>, hands_used: u8,
            deeds: Vec<(u8 kind, u8 part, AuthorKey)>,
            thanks: Vec<Thanks { from: AuthorKey, to: AuthorKey, part: u8, day: u32, from_name: String }>,
            garlands: u8 }
```

The structure (`id`, `place`, `stage`, `finished_day`, `garlands`) is kept by world export; `sockets_filled`,
`deeds` and `thanks` name players and are dropped, after which the plaque reads "Raised by the people of this
place." Requests: `ItemAction::Work { stone, op }` appended (`Pick(id)`, `Raise`, `Thank { to_index, part }`,
`ThankWork`, `PlaceRibbon { thanks_index, cell }`). `SimSystem::Works` on the 20-tick cadence.

## 5. Red-line check

- **1 and 2**: nothing here touches discovery or networking.
- **3**: deed lists and thanks live in the world save on the operator's machine, are shown only inside that world
  to people the host admitted, are dropped on export, and never go to a relay or to AxeNStax.
- **4**: thanks are picked from fixed parts, with no free text, so the plaque is not a message board (the Tier 2
  T9 rule). There is no feed, follower or like count; a garland count is capped and never shown as a number.
- **Hard lines** (first spec, §12): a deed list names people, which the Tier 2 line "never shown per person" did
  not allow. The revised line is: *no number about a person, anywhere; a record of named deeds at one Work is
  allowed, shown only at that Work*. What the game keeps to judge a deed is the first spec's J25 sentence word for
  word: the game keeps, on the host's machine only, the working figures it needs to judge a deed (a day's net gift,
  which kinds are earned, the cells seen this run); they are never shown to anyone, never sent to any client,
  dropped on export and when a row expires, and are not a score. Spec 05 §16, `docs/player-guide/who-built-it.md`
  and the safety page sentence
  "a world does remember which signed-in player placed each block" are edited when the slice ships, to say that a
  finished Work shows who helped.
- **As built (S9-10).** Edited on `tier3-s9`, to ship with the merge: `docs/player-guide/who-built-it.md` (a section on
  the plaque), `docs/player-guide/great-works.md` (new), and on the marketing site the safety page (after that
  sentence: a finished Great Work's plaque names who helped, by deed, never with a number, and a ribbon hung for a
  thanks names its giver; those names are seen by anyone in that world who opens the plaque or uses the ribbon, stay
  in that world, are left out when the world is exported, and are never sent to us; corrected by the S9 merge
  review, which found the first wording said only the plaque's opener sees a name) and the privacy page's block-author
  row (the plaque is the one place a name is shown beside what was built), each pinned by a site test. The plaque
  keeps no name (§4.3 as built): field 69 holds keys, and names are drawn when it is opened.

## 6. Tests

Pure: `the_blimp_cannot_be_sent_outside_the_masts`, `a_rig_moves_at_its_slowest_winch`, `a_blimp_left_up_in_a_storm_ends_tangled_and_nothing_is_lost`,
`a_storm_winch_hauls_down_and_returns`, `a_line_never_passes_through_a_block`, `a_second_keystone_by_the_same_player_is_refused`,
`a_placed_leaf_block_is_not_a_grown_thing`, `villager_hands_never_reach_the_whole_step`,
`a_work_raised_alone_is_the_lesser_work`, `a_full_work_needs_two_real_players`,
`a_thanks_cannot_name_its_giver`, `one_thanks_per_person_per_work`, `no_deed_carries_a_number` (exhaustive destructure),
`works_lint_fails_an_unknown_field_and_a_money_word`.

Integration: `two_joiners_and_a_host_raise_the_lighthouse_from_stone_to_lamp`, `a_guest_cannot_clip_on_or_move_the_blimp`,
`a_clipped_joiner_is_pinned_by_the_authority_and_passes_the_speed_check`, `the_blimp_comes_down_when_the_place_goes_quiet_and_floats_again`,
`a_thanks_left_today_is_found_by_its_receiver_next_week`, `an_exported_world_keeps_the_lighthouse_and_drops_the_names`,
`the_lighthouse_makes_the_country_round_safe_at_night`, `a_dedicated_server_with_no_villagers_can_finish_a_work`.

## 7. Known limits

- A hanging builder cannot move the blimp themselves; somebody at a Mast has to.
- Lines are drawn straight; there is no sag or collision for the mooring lines (only for a hanging player's line).
- Works are bundled content at this tier. Player-devised Works (a Plan promoted to a Work) are a later slice and
  are where "Devised by" and "Reworked the design" start to carry names.
- The solo allowance needs the place to stay alive over days; a Sprint world still needs real days of play.
- Deed thresholds (32 blocks, 4 plantings, 10 winch moves) are first guesses to be tuned in play.
- **The host's-screen limit of S9 (owner call 10) ended with protocol 121.** A signed-in joiner places a Cornerstone and
  sets a Keystone; one of the place's people also chooses a Work and, in Mirror, starts a stage build (§3.3, §3.4 "From
  a joined seat"). What remains:
  - A Strict seat lays a stage by hand. It starts no stage build.
  - A stage build started from a joined seat cannot be stopped from one.
  - A joiner that is not one of the place's people chooses nothing and starts nothing. It may still place a Cornerstone,
    set a Keystone, lay, hold, thank and leave a garland, as a guest at a local seat may.
  - A keyless joiner places neither block and is named nowhere.
  - The held item of an edit is still believed within the bounds every joined placement has.
- **A Work Plaque and a Ribbon are the authority's alone.** A joined edit that places one is refused
  (`EditRefusal::Protected`), and neither is ever an item (no drop, `/give`, Creative palette, pick-block, Plan capture
  or stamp, or `/we` copy).
- **Two accepted `--no-lend` gaps (S9-5 recheck, carried as limits of the bridge).** A `/we` replacement Keystone
  written over a Set socket of a carried (sleeping) Work keeps the old setter: the awake restore finds a Keystone in
  the cell and has no way to tell it is another. And a day mark the place takes while Works sleep is judged at the
  next awake works beat by the place's Life then, not at the mark (a quiet mark can give a hand). Both go with the
  bridge. A third (S9-6 carry-in): a garden planting swapped for a crop of another family while Works sleep keeps
  the first planter's record (the awake restore accepts any sapling or crop in the cell), so when the replacement
  ripens the first planter is credited. (A ripe crop swapped for an immature one of its family there IS caught: the
  recheck asks for a grown form.)
- **A raised Work gives nothing in a `--no-lend` process (S9-10b, found reading the code).** Owner call 2 said a
  finished Work's gift still holds there. As built, a `--no-lend` process carries field 69 without installing its
  rows (`works::save` restore, `KeepRole::Asleep`), so no halo is built and quiet nights do not reach past the place.
  It goes with the bridge.
- **With the founder away (protocol 121).** A dedicated server has no local seat and needs none. Its people choose a
  Work, raise its stages, set its Keystones and hold its Raise, though whoever founded the place never joins again. A
  newcomer who earned standing there by ordinary deeds has the same say as anyone else. A full Work still asks for
  different people (the Lighthouse's four Keystones are four people's, or fewer with villager hands, which come by the
  same day mark as anywhere). `works_founders_away_tests` follows one from the Cornerstone to the Raise in both
  inventory modes. The four people are verified personas on the test rig; a session with four people is still to come.
- **A handed-on Work goes on.** One carried to a dedicated server by a handover or a console upload is finished there by
  whoever may join. It waits for as long as nobody comes
  (`a_work_carried_to_a_dedicated_server_waits_at_its_keystones_step`).
- **A keyless joiner counts for nobody**: no deed, no hold, no thanks, no Ribbon ("Sign in to help raise it."). It
  may leave one garland per connection (its slot and attach generation).
- **Reach.** A joined Plaque view stands within 12 blocks of the plaque (the Raise's reach) for every opening, or
  with the joiner's feet within 12 blocks of its Work's stone (S9 merge review: the raising-day window opens for
  anyone within 12 blocks of the stone, so it stands on the side opposite the plaque too, as a local seat's
  raising-day window does; the server allows one block of slack), so a joiner's thanks and garland work from 12 blocks; a joined Ribbon hangs within container reach of the joiner; the
  stone and Ribbon views keep container reach.
- **What a player sees from the S9-10a carry-in.** A hold from beyond 12 blocks of the stone (local or joined) is
  refused and takes nothing (a joiner is told "That's too far away.", `OutOfReach`). A plaque whose joined body
  would pass 8 KiB keeps the last of the longer list (thanks received, or people to thank) for a later opening. A
  joined plaque op the plaque has moved past (`LookAgain`) shows "The plaque changed. Open it again." A keyless
  joiner's own garland is flagged to it (`FLAG_YOU_GARLANDED`, by its slot and attach generation).
- **What a player sees from the S9 merge review.** A joiner who leaves takes its Raise hold with it at once, so
  eight who held and left never keep a ninth from holding. A plaque cut to 8 KiB turns a page at each opening (the
  cut list, labels and slots together, rotated by what fitted), so reopening it reaches the thanks and the people
  left out; a refresh under the same opening keeps its page. A refused joined plaque op says "The plaque changed.
  Open it again." even when the plaque has gone by the time the refusal arrives (the toast follows the op sent).
  Leaving the world closes a joined Work window with the connection.
- **After S9, the route home.** The Lantern lights the outward glass at night, with the §3.7 `beam_blocks`
  values as sight limits, subject to loaded terrain, actual glass, fog and the viewer's draw distance.
  See Spec 03 §4.7c and Spec 05 §16.13. Projecting a beam beyond the lamp room remains deferred.
- **Not drawn.** Garlands are a
  line in the plaque window only, never drawn in the world, and `PlaceView.works`' garland and hand-ready flags have
  no drawing yet, for joiners or local seats.
- **Not built in S9.** "Raise it again together" (§3.5; the wire's `RaiseAgain` is answered `NotAgain`, "This Work
  has been raised. It is not raised again."); "Worked the winch" (S8b); the Station, the Library and the Aqueduct;
  player-devised Works.
- **What the joined tests run on.** Most run a dedicated server with a joined client in both inventory modes. A lending
  host and a real client are tested for the Cornerstone, the choice and a Keystone
  (`a_lending_hosts_world_takes_a_joiners_stone_choice_and_keystone`); its joined Raise is tested at the `World` level
  (`a_host_and_a_joiner_raise_a_lesser_lighthouse`).

## 8. As built (S9), in short

Built on branch `tier3-s9` (S9-1 to S9-9, December 2026), awaiting merge. The detail is in the "As built" notes of
§3.2 to §4.4 and §7; the plan is `s9-plan-final.md` in the internal repo.

- **Numbers on the branch** (final only at merge, when the later slice renumbers): blocks 389 (the Foundation Stone,
  shown as the Cornerstone), 390 (`WORK_KEYSTONE`), 391 (the Work Plaque), 392 (the Ribbon); protocol 111 (one bump
  for S9: the blocks in S9-1, extended in place by S9-9); `WorldSave` field 69 `works`, layout revision 17, footer
  86; `SimSystem::Works` at index 30 (`COUNT` 31); packet 85 `WorkView`; `ItemAction::Work` at index 17 here (18
  after S6b's `PlanCopy` at 17, at the merge); `ItemNote` 34 to 41; host-internal `EditRefusal::WorkLater` (replaced in protocol
  121 by `SignIn`, `WorksAsleep` and `Socket`).
- **Modules.** `works/` (`def`, `site`, `pick`, `keys`, `holder`, `build`, `sockets`, `garden`, `raise`, `plaque`,
  `names`, `table`, `state`, `save`, `scrub`, `phase`, `lighthouse_gen`), `works_ui.rs`, `works_game.rs`,
  `works_plaque_ui.rs`, `works_plaque_game.rs`, `works_wire.rs`, `works_join_game.rs`,
  `hosted_server/works_view.rs`. Lints: `works_lint`, `socket_lint`, `garden_lint`. Authoring guide:
  `docs/authoring/works.md`.
- **The Work.** The Lighthouse (id 1): pick at the Cornerstone (§3.3), the footing and tower Build steps (§3.4),
  four Keystones, the garden, the lamp room and the Raise; two sizes (§3.5); raising day (§3.6); the gift, quiet
  nights 6 chunks past the place's edge (lesser 3) while the stone stands and the place is alive, a death there kept
  and returned at the Hearth (§3.7); deeds, the plaque, thanks, Ribbons and garlands (§4); field 69 and its washes
  (§4.4). "Lent a hand" (T §7.2) is set when a step credits a guest.
- **The joined wire (S9-9).** `PlaceView.works: [Option<WorkView>; 4]` (by Work id − 1: the stone, a state code,
  per-viewer flags; no name, key, count or progress); packet 85 (`WorkRequest` with a fresh `opening` at each
  open, `WorkReply` with labels only, at most 8 KiB, only to the asker, refreshed at most once per 20 ticks per
  seat; of the windows a seat opens in one tick the first 4 are read and the rest are answered with no body,
  `works_wire::OPENS_PER_TICK`, because a stone's window prices a whole stage); `ItemAction::Work { stone, opening, op }` with `RaiseHold`, `RaiseLetGo`, `Thank`, `ThankWork`,
  `HangRibbon` served, `Pick` and `BuildStage` served since protocol 121 (`NotYet` until then, and still on a sleeping
  host), and `RaiseAgain` refused (`NotAgain`); a joined hold is
  bound to the connection's visit and lapses 200 ticks after its last refresh (the client refreshes every 100);
  `DiedOf.kept_at_hearth`, the authority's word on a joiner's death; packet 80's interest also takes the source
  Place of a halo over a held column. Spec 04's v113 entry has the wire detail (v111 on `tier3-s9`, renumbered at the merge; Spec 04's v111 entry is S6b-1's PlanBody). The client's packet-85 arm is native
  only (the web build has no join).
- **S9-10a carry-in**: holds only within 12 blocks (`OutOfReach` for a joiner), the plaque body fitted to 8 KiB
  (the rest of the longer list waits for a later opening), the joined `LookAgain` toast, the keyless garland flag: §7.
- **S9 merge review**: a leave releases its holds, the raising-day reach from the stone, the plaque's page turns at
  each opening, the toast by the op sent, the privacy and safety copy names the Ribbon: §7 and §5.
- **What a joiner does and does not do**: §7.
- **Each local seat is a person** (2026-12-14, after S9): §3.5 "A sofa seat is a person".
- **Not built**: §7 ("Not drawn", "Not built in S9").

