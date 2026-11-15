# Living World, Tier 3: the turn (from scarcity to plenty, place by place)

Status: BUILD SPEC, 2026-11-15. Written from the owner's design conversation of 2026-11-15. Not built. Every
rule is tagged in §0 as owner-decided, delegated or proposed; a proposal is the spec's default until the owner
changes it, and nobody should stop to ask before building it.

Sources: the as-built Living World (Tier 1 `2026-11-08-living-world-tier1.md`, Tier 2
`2026-11-09-living-world-tier2.md`, Spec 05 §14 to §16); a code survey of the engine at `4eeaaee0` (bloom, survival,
machines, Plans, villagers, identity). Companion specs, same date: **Works and the blimp**
(`2026-11-15-living-world-tier3-works-and-blimp.md`) and **Between worlds and safeguarding**
(`2026-11-15-between-worlds-and-safeguarding.md`). Build order and tasks: `docs/superpowers/plans/2026-11-15-tier3-build-plan.md`.

The idea in one paragraph. A world starts scarce, as survival games do. The players' own fields and machines make
one material after another plentiful in the place where they stand, and each turn takes a limit away there: hunger
first, then hauling, then fear, then the limits on building big. The turn belongs to a place, it can slip back if the
place is stripped or left untended, and the wider world is still scarce, so there is always another place to bring
through. What stays scarce for ever is the right spot, other people's time, being first, and living things.

## 0. Calls taken (recorded so nobody re-litigates them)

Tags: **[O]** the owner decided it. **[D]** the owner delegated it ("lay it out as if it were yours"). **[P]** the
spec's proposal, chosen where the conversation left a gap; it is the default.

- **J1 [O]. Bloom may change what you can do**, not only how a place looks. This revises the Tier 1 and Tier 2 hard
  line "bloom output is presentation only". §12 lists every line and test that changes.
- **J2 [O]. A journey, never a switch.** There is no scarcity-versus-plenty mode setting. Survival flows into plenty.
- **J3 [O]. Sharing is chosen, never forced.** What a player made and holds is never taken or shared out by a rule.
  Ideas (Plans) copy free. No mechanic in this tier moves an item out of one player's inventory or chest to another.
- **J4 [O]. Pace is chosen once, when the world is made, and is fixed like the seed.** §2.
- **J5 [O]. A slow tide plus the players' push.** The world drifts towards plenty at the rate the pace sets; what the
  players build brings it sooner. Never a countdown shown to the player. §4.4.
- **J6 [O]. The turn is a rolling wave**, by material and by place. Places differ. §3, §4.
- **J7 [O]. More players make a place richer, not just faster.** No bonus per head, anywhere. §7.6.
- **J8 [O]. A place can slip back.** Slipping is always slower than rising, speeds up with scarcity behaviour, is
  feedback to the world, and must not be a tool for a player who wants to wreck things. §4.5.
- **J9 [O]. Loss is plain obsolescence.** Nothing softens it. A hand-made thing matters only to whoever cares. §6.2.
- **J10 [O]. "Of this place" is subtly visible.** §7.4.
- **J11 [O]. What stays scarce: places, other people's time (most of all), firsts, living things.** §10.
- **J12 [P]. Built things never rot; machines idle, they do not break; living things need care; use is upkeep.**
  The owner asked whether things should decay and did not object to this answer; it is not a confirmed decision. §9.
- **J13 [O]. Welcome, but never block.** People of a place can speed a newcomer's standing; they cannot stop it.
  Accepted as a starting point to be judged in play. §7.3.
- **J14 [D]. The first turn is food, felt in the body** (food fills more, hunger comes slower, healing is faster).
  Then wood, stone, iron, each through a machine the players built. §5, §6.1.
- **J15 [D]. The four freedoms** are what a turned place gives: from hunger, from hauling, from fear, to build big.
  Guests get the first three. §6.
- **J16 [P]. The unit of the turn is a Place**: the 9 x 9 chunk columns round a Hearth block. The bloom region (one
  chunk column) stays the unit of measurement. §3.
- **J17 [P]. The turn is driven by capacity, not by throughput.** A place turns a material when it holds enough
  working capacity for it (fields, groves, running machines), held over time. Counting items made per day would
  reward shuffling items through machines. §4.2.
- **J18 [P]. The authority computes it and saves it.** Place state is world state: one new `SimSystem`, one new
  `WorldSave` field, one new packet. The per-client `BloomField` stays as it is and keeps drawing colour and sound;
  it is no longer the only measure. §11.
- **J19 [P]. Free means "costs nothing to place here", not "conjured items".** Inside a place where a material is
  plentiful, placing a block of that material takes nothing from the stack, and breaking one drops nothing. No item
  appears from nowhere, so nothing can be carted out that a machine did not really make. §6.2.
- **J20 [P]. No rule in this tier depends on a villager entity existing.** Crews, the winch hand and greetings are
  rules on the place; villagers show them where villagers exist. A dedicated server spawns no village population
  today, and every slice must work there. §8.
- **J21 [P]. Standing is a yes or no per place, held by the world, never a number and never carried anywhere.** §7.
- **J23 [P]. A place asks for what it lacks, and places differ by their land.** The Hearth and the place's Site
  Boards show what the place is short of, worked out by the authority; nobody assigns it. A place's needs are
  weighted by the land it was founded on. §4.7.
- **J22 [P]. Creative worlds, flat worlds, the Workshop and trial arenas have no turn.** Creative already has no
  limits to lift, and the other three are authored spaces. §2.3.

## 1. Words

- **Place**: the land a Hearth claims (§3). The thing that turns.
- **Material**: one rung of the ladder: Food, Wood, Stone, Iron, Air (§4.1).
- **Scarce / Turning / Plentiful**: the three states of a material in a place.
- **Stage**: a place's name for how far it has come: Wild, Camp, Hamlet, Village, Town (§4.6).
- **Life**: the authority's measure of how alive a place is (§3.4). It is the Tier 1 and 2 bloom formula, run by the
  authority over the place.
- **Tide**: the world-wide drift towards plenty (§4.4).
- **Of this place / guest**: a player's standing in one place (§7).
- **Works**: the machines that give a place its capacity (§5).

Player-facing copy never uses "abundance", "scarcity", "economy" or any money word. It says "plenty", "plentiful",
"short", "of this place", "guest". All authored strings pass `copy_lint::BANNED_MONEY_WORDS`.

## 2. Pace: the one setting, fixed when the world is made

### 2.1 The setting
`WorldMeta.pace: u8`, appended last, `#[serde(default)]`. Values, append-only:

| Value | Name on the create screen | One line on the create screen | `unit` (ticks) | Whole ladder, unhurried |
|---|---|---|---|---|
| 0 | (none) | not offered; the value of every world made before this tier and of every world in §2.3 | none | no turn |
| 1 | Sprint | "An evening. Things change fast." | 14,400 (12 min) | about 1.6 hours |
| 2 | Steady | "A few weeks of evenings." (the default) | 72,000 (60 min) | about 8 hours |
| 3 | Saga | "A long story. Months." | 360,000 (5 hours) | about 40 hours |

`unit` is the time base every turn duration is built from (§4.3). "Whole ladder, unhurried" is the sum of the five
materials' rise times when capacity sits exactly at the need; a keen group does it in roughly half that.

### 2.2 Fixed means fixed
- Chosen in `MenuDialog::Create` (`menu.rs`, `draw_create_dialog`), written by `WorldMeta::new` callers, copied by the
  world fork and by `world_archive` pack and unpack, shown (read-only) on the world detail card.
- **No command, menu, console or admin action may write it.** There is no `/pace`. A test walks the command registry
  and fails if any command name or alias is `pace`, and a second test asserts `WorldMeta.pace` is never assigned
  outside `WorldMeta::new`, the create dialog, the fork copy and the archive unpack (a source grep in the test, the
  pattern `tick_determinism_lint` already uses).
- Reaches the simulation through `World::apply_meta_rules`, and joiners through `WorldRules.pace` (appended last in
  `WorldRules`; `from_meta`, `apply_to_meta`, default 0). Listed in `sim_digest` config.
- A dedicated server takes it from `--pace sprint|steady|saga` or `AXENSTAX_PACE` **only when it creates a fresh
  world**; on an existing world the flag is ignored with a logged line.

### 2.3 Worlds with no turn
`pace = 0`, and the Places system never runs, when the world is Creative at creation, `world_type == "flat"`,
`is_workshop`, or a trial arena (`scenario_def` present). A world that is later switched to Creative with `/gamemode`
keeps its pace and its place state, but while the world's play mode is Creative every freedom is moot and the
Places system pauses (state frozen, not reset), so a visit to Creative cannot be used to pump a place.

### 2.4 Existing worlds (owner, 2026-11-15)
**No migration.** Nobody is relying on the worlds that exist today, so nothing is carried over and there is no
"start the turn" offer. A world saved before this tier still loads and plays as it did, with `pace = 0`: no
Places, no turn, and its generated villages stay ordinary villages. The turn exists only in worlds created from
this tier on. Pace has exactly one write path, creation, and the test of §2.2 says so.

## 3. Places

### 3.1 The Hearth
- **Block 381, `HEARTH`.** Crafted: 8 cobblestone round 1 campfire. Placed by hand. Texture: reuses the furnace
  layers (the atlas is full at 512).
- Placing a Hearth founds a Place: the **9 x 9 chunk columns** centred on the Hearth's column (144 x 144 blocks, all
  heights). Key `PlaceKey = (cx, cz)`, the Hearth's column.
- Refused, with the existing "This land is claimed." toast, when the 9 x 9 would overlap another Place. A Place may
  contain Plots and Commons; they keep their own rules.
- The player who places it is its **founder** and is of this place from that moment (§7).
- Anyone may break a Hearth **only if they are of this place and the place is Wild or Camp** (§4.6); a Hamlet or
  above refuses with "This hearth belongs to the place now." The place's saved state is kept for 3 lived days after
  the Hearth is broken, so re-placing it in the same column restores it; after that it is forgotten.
- A world may hold at most `MAX_PLACES = 1,024` Places.

### 3.2 Village places
Every worldgen village is a Place from the start. Its key is the column of the village bell; it has no Hearth block
and cannot be un-founded. It starts **Wild** with whatever its houses, fields and villagers give it. This is what
gives a traveller somewhere to help (J6, and the owner's "missions to help an area").

### 3.3 Where a Place applies
A body, a block edit or a machine is "in" a Place when its chunk column is one of the 81. Height does not matter.
Outside every Place the world is as it is today: scarce, with every limit in force.

### 3.4 Life: the authority's bloom for a Place
The authority measures each loaded Place with the existing formula, so that the rule and the colour agree:

- `eco` per column: `bloom::scan` and `bloom::eco` exactly as built, run by the authority over the Place's 81
  columns, **one column per 8 ticks per world** (a full Place sweep takes about 32 s; with several loaded Places they
  take turns, oldest scan first). The natural-top regeneration keeps its existing budget.
- People term per column from the authority's own tables only: `b` (authors), `u` (lived in), `s` (Shelf), `k`
  (Commons), and the Feast Marker floor of `f`. Co-presence `c` and the Feast surge are left out: they are runtime
  only, and leaving them out makes Life a function of saved state.
- `life_target = mean over the 81 columns of target_scaled(eco, P, shelf scale)`.
- `life` eases towards `life_target` with the built time constants (up 360 s, down 2,400 s), per tick the Places
  system runs. `life` is saved.
- A Place is **alive** when `life >= 0.45` (the built "Waking up" line). Below it the place is **quiet**.

A column the authority has not loaded keeps its last `eco`. A Place with no column loaded is not stepped at all: a
place nobody is near holds steady (J8, "a region you've simply left alone holds steady").

## 4. The turn

### 4.1 The ladder

| Rung | Material | What its capacity is (§5) | Rise weight `w` |
|---|---|---|---|
| 0 | Food | fields, animals, a kitchen | 1.0 |
| 1 | Wood | a grove and a Sawmill | 1.0 |
| 2 | Stone | a Stone Mill | 1.5 |
| 3 | Iron | a Bloomery | 2.0 |
| 4 | Air | a Gas Works | 2.5 |

A rung cannot start Turning until the rung below is Plentiful (Food has no rung below). This is what makes the wave
legible: the cheap things have turned and the rare ones have not.

### 4.2 Capacity and need
Each rung has a `capacity` (an integer, §5) recounted for a loaded Place every 1,200 ticks (one minute) and whenever
one of its Works blocks is placed or broken. Each rung has a base `need` (§5), weighted by the place's land (§4.7).
The effective need is

```
need_eff = max(1, round(need * land * pace_need * (1 - tide)))  pace_need: Sprint 0.5, Steady 1.0, Saga 2.0
supply   = clamp(capacity / need_eff, 0, 2)
```

### 4.3 Progress
Each rung of each Place has `progress` in 0..=1 and a latched state.

Per Places step (every 20 ticks, `dt = 20` ticks), for a loaded, non-Creative Place:

```
T_up   = w * unit                       (ticks; unit from §2.1)
T_down = 4 * T_up                       (slip is always four times slower than the rise)

if rung below is not Plentiful:         progress falls as if supply = 0
else if supply >= 1 and place is alive: progress += dt * min(supply, 2) / T_up
else if supply >= 0.5:                  progress holds
else:                                   progress -= dt * (1 - 2*supply) * strain / (ballast * T_down)
```

- State: `Scarce` while `progress < 0.5` and never latched; becomes **Plentiful** when `progress` reaches 1.0; once
  Plentiful it stays Plentiful until `progress` falls below 0.5 (hysteresis, so a place does not flicker). Between,
  the state is `Turning` on the way up and still `Plentiful` on the way down.
- A quiet place (life below 0.45) cannot rise, whatever its machines. This is the "walled, hoarded place goes
  still" rule: capacity alone is not enough.

### 4.4 The tide
`tide = min(1, lived_ticks / (3 * 8 * unit))`, where `lived_ticks` is the count of world ticks during which at least
one player was present anywhere in the world (the existing lived-day gate, so an idle server does not drift). The
divisor is three times the whole unhurried ladder. At tide 1 every `need_eff` is 1: any Place with one working Works
block of a rung turns it. So a patient world gets there, a busy one gets there much sooner, and nothing is ever
shown as a countdown (J5). `lived_ticks` is saved with the Places field.

### 4.5 Slip: strain and ballast
- `strain` (1.0 to 3.0) is how hard scarcity behaviour is pushing the place down. It is the sum, capped at 3.0, of
  1.0 plus:
  - `+1.0` while the place is quiet (life below 0.45);
  - `+0.5` if any Commons Shelf in the place is marked looted;
  - `+0.5` if the place's mean `eco` has fallen by 0.15 or more since the start of the previous world day (stripping).
  All three are properties of the place read once per world day. None is tied to a person or to a single act.
- `ballast = 1 + min(4, lived_days / 15)`, where `lived_days` is the largest lived-day count among the place's
  columns (the Tier 2 use record). A long-lived place slips up to five times more slowly.
- Abuse checks (J8): slip never pays anyone (a Scarce rung drops nothing and unlocks nothing); the three strain
  inputs are day-grained, so one raid moves nothing; a guest cannot break Works or the Hearth (§7.5); a place that
  is merely unvisited is not stepped at all.

### 4.6 Stages
A stage is a name for the highest unbroken run of Plentiful rungs. It is what Satoshi, the Hearth and the place's
sign say.

| Stage | Plentiful rungs | Freedoms in force (§6), while the place is alive |
|---|---|---|
| Wild | none | none |
| Camp | Food | from hunger |
| Hamlet | Food, Wood, Stone | from hunger; from hauling (wood, stone); from fear |
| Village | + Iron | + from hauling (iron); crews (§8) |
| Town | + Air | + the blimp and a Great Work (companion spec) |

Wood alone (Food and Wood Plentiful, Stone not) gives free wood placement but the stage is still Camp. A freedom
needs both its rung Plentiful **and** the place alive; in a quiet place the freedoms are suspended, not lost, and
the Hearth says "This place has gone quiet."

### 4.7 What a place asks, and how places differ (J23)
**Land.** When a Place is founded (or first loaded, for a village place) the authority samples the biome of its 81
columns and their `eco`, and stores one `land` kind. It weights the base `need` of the rungs:

| Land | Rule of thumb | Food | Wood | Stone | What it teaches |
|---|---|---|---|---|---|
| Farmland | mostly plains, savanna | 0.75 | 1.25 | 1.0 | variety, because one crop blights |
| Woodland | mostly forest, taiga, jungle | 1.0 | 0.5 | 1.25 | tending a grove |
| Upland | mostly mountains, stone at the surface | 1.25 | 1.0 | 0.5 | working stone |
| Village | a worldgen village | 1.0 | 1.0 | 1.0 | starts with houses and fields; needs people (it has no founder, so its first members must reach standing) |
| Stripped | mean `eco` below 0.25 at founding | 1.0 | 1.0 | 1.0 | cannot rise at all until its Life passes 0.45: regrowth first (the Grey Quarry trial is this, as a lesson) |
| Mixed | none of the above | 1.0 | 1.0 | 1.0 | |

Iron and Air are 1.0 everywhere. `land` is saved and never changes.

**Asks.** The capacity count already knows what is missing. The authority turns the gaps of the current rung, and a
quiet place's Life gap, into at most three **asks**, picked from a fixed, numbered list (no free text), for example
"More kinds of crop", "A kitchen", "Animals", "A grove for the mill", "Somewhere green", "Open ground", "Fill the
shelf". They appear in the Hearth window under "This place is short of", and as rows on every Site Board in the
place that the authority ticks itself when the gap closes (a hand tick is refused on these rows). A village bell
shows the same. Nothing is assigned to a person and nothing is rewarded per ask; closing the gaps is what moves the
rung.

## 5. Works: what gives a place capacity

Design rules for every Works block: it does a real job the player can watch (items come out); it idles when not
powered or not fed and resumes at once (J12); it is a `PowerDevice` consumer on the existing binary power model (a
Water Wheel, Windmill, Hand Crank or Steam Generator runs it); its texture reuses existing layers; a guest cannot
break it inside a Place (§7.5). Output goes into the container directly below (the hopper rule), else spills as
ground items. Rates below are per Works block.

### 5.1 Food (rung 0), `need = 12`
No new block. Capacity is the sum, over the place, of:
- **Fields**: for each crop family present with at least 16 planted cells, `+2` (so variety counts, not acreage;
  cap 5 families, `+10`). A family that has a Blighted Crop standing in the place counts 0.
- **Animals**: `+1` for each passive farm species with at least 2 animals in the place (cap `+3`).
- **Kitchen**: `+2` if the place has a Campfire, Oven or Furnace within 8 blocks of a container holding food; `+2`
  more if it has a Feast Marker (a Feast was held here).
A mixed farm with a kitchen reaches 12 comfortably; a single huge wheat field reaches 2 and blights.

### 5.2 Wood (rung 1), `need = 8`
- **Block 382, `SAWMILL`.** Recipe: 4 planks, 2 cobblestone, 1 iron ingot, 2 sticks. When powered it fells **one
  grown tree** standing within 6 blocks (trunk and its leaves, the existing leaf-decay path), every 600 ticks,
  replants a sapling of the same species where the trunk stood, and puts the logs out as **planks, 4 per log**.
- Capacity: `+2` per powered Sawmill that has felled at least one tree in the last world day, cap 3 mills, plus
  `+1` per tree species with at least 4 saplings or trees inside the mill's reach (cap `+3`). A mill with no grove
  idles: the grove is the living half (J11, J12).

### 5.3 Stone (rung 2), `need = 8`
- **Block 383, `STONE_MILL`.** Recipe: 6 cobblestone, 2 iron ingots, 1 piston. Must stand on natural stone or
  deepslate (not placed). When powered it yields 1 cobblestone every 100 ticks without consuming the block under it.
- Capacity: `+3` per powered Stone Mill that produced in the last world day, cap 3.

### 5.4 Iron (rung 3), `need = 9`
- **Block 384, `BLOOMERY`.** Recipe: 8 bricks or stone bricks round 1 furnace, plus 2 copper ingots. Must have a
  Stone Mill within 16 blocks (its ore feed) and fuel (any furnace fuel in its slot; charcoal counts). When powered
  and fuelled it yields 1 iron ingot every 400 ticks.
- Capacity: `+3` per Bloomery that produced in the last world day, cap 3.

### 5.5 Air (rung 4), `need = 6`
- **Block 385, `GAS_WORKS`.** Specified in the companion spec with the blimp. Capacity `+3` per working Gas Works,
  cap 2.

### 5.6 Counting
`places::capacity::count(world, place) -> ([u16; 5], Gaps)`, pure, runs on the authority every 1,200 ticks per
loaded Place and on any Works block change, and also returns the gaps that §4.7 turns into asks. "Produced in the last world day" is one bit per Works block entity
(`worked_today`, with the day it was set), written by the machine when it puts out an item. The crop-family counts
reuse `bloom::kinds::crop_family`; the animal count is an ECS pass like the wildlife census.

## 6. The four freedoms

All four are decided by the authority from the Place table. `places::boons_at(world, x, z) -> Boons` is the single
question every call site asks:

```
Boons { fed: bool, free: MaterialSet (bits Wood, Stone, Iron), safe: bool, crews: bool, air: bool }
```

`Boons::NONE` everywhere outside a Place, in a quiet place, and in a Creative or pace-0 world.

### 6.1 From hunger (`fed`: Food Plentiful)
For a body standing in the place:
- **Food fills more**: `eat` heals and feeds `ceil(value * 1.5)`.
- **Hunger comes slower**: the drain interval is 1,200 ticks (built: 600).
- **Healing is faster**: the regen interval is 40 ticks (built: 80), still at a cost of one hunger point.
- Starvation, poison and the capacity of both bars are unchanged.

Seams: `item_actions::eat` and `PlayerCombat::tick_metabolism` gain a `fed: bool` argument (today they take no world
input). Call sites: the local seat path (`health_sync::tick_slot_combat` and the local eat arm) reads `boons_at` from
the world the seat plays in; the joiner path (`server.rs` per-player metabolism and `item_actions::serve_eat`) reads
it on the authority. A joiner is still told its hunger; nothing new on the wire for this freedom.

### 6.2 From hauling (`free`: Wood, Stone or Iron Plentiful)
The material classes are fixed lists in `places::materials` (pure, tested exhaustively against the block registry
so a new block must be classed or explicitly left out):
- **Wood**: every log, planks, stairs, slab, fence, door, trapdoor, ladder, sign and stick-built block of the seven
  wood species.
- **Stone**: stone, cobblestone, the stone and cobblestone building variants, bricks made of them, gravel, sand
  and glass are left out (they are not what a Stone Mill makes).
- **Iron**: iron block, iron bars, iron door, rails (`TRACK`), and other blocks whose recipe is iron only.
- **Never in a class**: any block with a block entity (chests, furnaces, hoppers, crafting stations, Works), so a
  container is never free and never vanishes.

Rules, inside a place where the class is in `free`:
1. **Placing a block of the class takes nothing from the stack.** The player must be holding at least one (the
   mills really make them, so there are plenty). The stack is the pattern.
2. **Breaking a player-placed block of the class drops nothing** (the chunk's existing placed bit). So a free block
   can never be turned back into an item and carried out. Blocks placed by hand before the turn drop nothing either:
   the material has stopped mattering here, which is J9's obsolescence made literal. **Natural** blocks (a tree that
   grew, stone in the ground) drop as they always did, so logs for a recipe are still cut from trees.
3. **A Plan build needs no materials for cells of the class** (`plan::lock_materials_for_mode` skips them when the
   anchor is in the place), and returns none for them.
4. Crafting, smelting, chests and item entities are untouched. Items made by the mills are real and may be carried
   anywhere; that is production, bounded by the machines' rates, not conjuring.
5. Tools and anything outside the three classes cost what they always did.

Every site that takes or checks a placed block must ask the same predicate
`places::free_here(world, cell, block) -> bool`, or the client, the joiner shadow and the Strict window disagree:
`PlayerSlot::take_placeable_for` and `GameState::take_for_placement` (client); `joiner_inventory::check_placement`
and `check_placement_hand` (Mirror shadow: no consume); `strict_edits::place_window` (Strict); the break-drop path
`break_drops::break_yield` (no drop); `plan::lock_materials_for_mode`.

**On the possession bridge.** A joiner's placement is checked log-only today (`PossessionTally`). This freedom does
not lean on that: it removes a cost on both sides by the same predicate, in Mirror and in Strict. It adds no new
thing a modified client can do, because a modified client can already place a block it does not hold. When
enforcement (C3) lands, `free_here` is part of the rule it enforces. No part of this slice may add a new
believed-items path.

### 6.3 From fear (`safe`: stage Hamlet or above)
- **No night spawns in the place.** `spawning::tick_mob_spawning` skips a spawn position whose column is in a safe
  place.
- **Hostiles do not chase a body in the place.** The target lists given to `brigand::tick_brigand_overrides` and
  `mob_ai::tick_mob_ai` list a body standing in a safe place as absent (the existing `spawn_protection` idiom,
  generalised: `places::targetable_pos`). This covers night spawns, hideout brigands and Berserkers. Hostile melee
  contact on a body in a safe place does no damage (host seats: the `HostileContacts` arm and the standalone
  contact path; joiners: `GameServer::tick_player_hazards`).
- **Raids skip a safe place** (`raid` wave scheduling ignores a village whose Place is safe).
- **Dying in the place costs nothing.** If the death position is in a safe place, the inventory is kept and no
  grave is made (`death::split_window` is not called; both the local and the joiner death paths). Fall, drowning,
  lava and starvation still kill; they just cost no trip.
- Animals that are dangerous by day (bear, hyena, shark, bee, goat) are unchanged: they are wildlife, not night.

### 6.4 To build big (`crews` at Village, `air` at Town)
`crews` is §8. `air` (the blimp) and the Great Work are the companion spec.

### 6.5 Guests and the freedoms
A guest has the first three freedoms in full (J15). `crews` and `air` are for people of the place (§7).

## 7. Standing: guests and people of the place

### 7.1 What it is
For each Place the world keeps a set of **members**: `AuthorKey`s (a verified npub, or a local seat). A player whose
key is in the set is **of this place**; everyone else there is a **guest**. It is a yes or no. It has no level, no
count and no history, it is held by this world only, and it is never sent to any other world or service (J21).

A player with no verified key (a guest sign-in on a guest-open server) has no key to record, so stays a guest
everywhere. Local seats on a host or in single-player use their seat key.

### 7.2 How a guest becomes of the place
By **deeds** done in the place. A deed is one of five kinds; doing the same kind twice counts once.

| Deed | Counts when |
|---|---|
| Built | the player is the recorded author of at least 16 blocks standing in the place |
| Tended | the player planted at least 8 crops or saplings in the place |
| Gave | the player put at least 4 items into a Commons Shelf in the place |
| Feasted | the player held or was a guest at a Feast in the place |
| Lent a hand | the player took part in a step of a Great Work in the place (companion spec) |

A guest becomes of the place on reaching `standing_deeds` different kinds. Default **2**. An operator may set 1 to 4
(`--standing-deeds`, `AXENSTAX_STANDING_DEEDS`, or the hosting panel); it is a server policy, not world state. The
founder is of the place at once. In a village place the first player to do two deeds there is its first member.

The world keeps, per place, a small pending table `deeds: BTreeMap<AuthorKey, u8 bitset>`; a row is removed when the
player becomes a member, and rows older than 30 lived days with no new deed are dropped.

### 7.3 Welcome (J13)
A person of the place may **welcome** a guest who is present: the Hearth window lists present guests by their
roster name, each with a Welcome button. A welcomed guest needs **one deed fewer** (never fewer than one). One
welcome per guest per place; any member may give it; it cannot be taken back; there is no way to un-welcome, vote,
block or remove. Removing a player is the operator's job (kick and ban, as built).

### 7.4 How it shows (J10)
- **The Hearth's roll.** The Hearth window (and a village bell's) has a page "People of this place" listing members
  by their current roster name, in the order they joined, with no numbers. Members who are not signed in show as
  the name they last had. Guests are not listed.
- **Villagers greet.** Where villagers exist, a villager within 6 blocks of a member, at most once per villager per
  world day, shows the existing speech line "Good to see you, <name>." A guest gets "Welcome, traveller." This is
  presentation; it runs on the client from the member bit the client is told (§11.3) and needs no villager on a
  dedicated server (J20).
- **The player's own sign.** On becoming of a place: one toast, "You are of this place now.", and the Hearth lights.
- Nothing floats over a player's head, nothing is shown on the roster or the inspect view, and a guest carries no
  mark.

This is the one place this tier shows something about a named person. It is a membership roll of a place, the same
kind of fact as a name on a door; it is not a score. §12 records it as a revision of "never shown per person".

### 7.5 What standing gates
- `crews` and `air` (§6.4), and starting or picking a Great Work.
- Breaking a Works block or a Hearth inside the place: members only (authority check in `validate_block_edit`, new
  `EditRefusal::NotOfThisPlace`, toast "Only people of this place can change that."). Creative bypasses, as with
  Commons protection.
- Nothing else. A guest may build, plant, eat, feast and use every freedom from §6.1 to §6.3.

### 7.6 Richer, not faster (J7)
No rule in this tier gives a bonus for the number of players. What more people bring is variety, through rules that
already count kinds and not heads:
- **Life** counts distinct builders in a column (the built `b` term, which saturates at 8) and the kinds of living
  thing, so a place built and planted by several hands is more alive, and a more alive place rises and resists slip.
- **Capacity** counts kinds (crop families, tree species, animal species), which a group covers more easily.
- **Great Works**: the full Work needs different people for keystones and for the raising (companion spec).
- **Plans**: each person's folio brings designs the place did not have (between-worlds spec).
More hands also get the building done sooner, in the ordinary way, with no rule helping.

## 8. Crews

In a place at Village stage, a member's Plan build is raised by the place's crew:
- **Pace**: the construction anchor places 4 cells per machine beat (built: 2). The pace does not rise with the
  number of players (J7).
- **Materials**: per §6.2 rule 3; cells outside the free classes are still locked from the builder's inventory.
- **No fee.** The sats-fee Builder commission (`builder.rs`) is untouched and stays client-only; crews are a rule on
  the ordinary construction anchor (`ConstructionAnchorData.crew: bool`, set at `plan::start_build` from
  `boons_at(anchor).crews` and the builder's standing).
- Where villagers exist, up to four walk to the site and swing while it rises (presentation, reusing the Builder's
  site animation). On a dedicated server the build rises with no villagers shown (J20).

**Prerequisite (debt to pay first, not to build on).** Today only a local seat can auto-build a Plan; a joiner is
refused (`JOINED_AUTO_BUILD_TOAST`) because the authority never holds a joiner's Plan body. Crews for joiners need
the Plan-bodies-on-the-authority slice of the companion spec (between worlds, §2). Until it lands, crews work for
local seats and the refusal stays for joiners.

## 9. Upkeep (J12)

- **Built things never rot.** No block is removed, aged or weakened by this tier.
- **Works idle.** Unpowered or unfed, a Works block makes nothing and its `worked_today` bit lapses at the next
  world day, so its capacity stops counting; powered again, it counts from the next day's recount. Nothing breaks.
- **Living things need care.** The grove must have trees for the Sawmill; the fields must stay varied; Life needs
  living cover. These are what slip reads.
- **Use is upkeep.** The Tier 2 use record, Worn Paths and the Shelf already work this way and feed Life.
- **Upkeep gets automated.** Hoppers feed fuel; a Water Wheel never needs cranking. A place run by machines that
  feed machines holds itself up, apart from its living half.

## 10. What stays scarce (J11)

No rule in this tier, or in any later slice, may make these free:
- **Places**: a Place is 9 x 9 chunks and cannot overlap another; there is one hilltop above that bay.
- **Other people's time**: Great Work steps need people present together; no machine or villager may stand in for a
  step marked "hands" beyond the solo allowance in the companion spec.
- **Firsts**: who devised a Plan is recorded once and is not for sale or transfer.
- **Living things**: trees and crops grow at their built rates; no Works block may place a grown tree or a mature
  crop.

## 11. State, save and wire

### 11.1 The system
New module `places/` (`mod.rs`, `state.rs`, `capacity.rs`, `step.rs`, `boons.rs`, `materials.rs`, `standing.rs`,
`tests.rs`), each file under about 500 lines. New `SimSystem::Places` (`sim_lend.rs`: `COUNT` 29 to 30, `ALL`,
`lent_owner` = Server, on a 20-tick cadence so removed from `every_tick`; tally tripwire). It runs:
- standalone: from `GameState::tick`, next to the use-record phase;
- lending host and `--solo-hosted`: inside the authority window;
- dedicated: inside `GameServer::tick`.
The `places/` path and `bloom/scan.rs`, `bloom/eco.rs` are added to `tick_determinism_lint`. All maps are
`BTreeMap`; `f32` progress and life are stepped in a fixed order and saved as `u16` permille to keep the digest
stable.

### 11.2 Save
One appended field, **`WorldSave` field 64, `places: Option<SavedPlaces>`**:

```
SavedPlaces {
  lived_ticks: u64,
  places: Vec<SavedPlace>,                       // sorted by key
}
SavedPlace {
  key: (i32, i32), hearth: Option<(i32, i32, i32)>,   // None for a village place
  life: u16,                                     // permille
  rungs: [SavedRung; 5],                         // progress permille: u16, plentiful: bool
  land: u8, capacity: [u16; 5], counted_tick: u64, asks: [u8; 3],
  eco_day_start: u16, lived_days: u16,
  members: Vec<AuthorKey>,                       // sorted
  deeds: Vec<(AuthorKey, u8, u32)>,              // key, deed bits, last lived day
  welcomed: Vec<AuthorKey>,
  removed_day: Option<u32>,                      // set when the Hearth was broken
}
```

`WORLD_SAVE_FIELD_COUNT` 63 to 64; `SAVE_FORMAT_VERSION` moves with it and with the layout revision bump for the new
block ids (381 to 385 across the slices); the Spec 02 sentence and footer table move per the built procedure.
`members`, `deeds` and `welcomed` name players, so **world export drops them** (`world_archive`), as it drops
`plot_succession`; the place's turn state is kept. A handover copy keeps them with seats neutralised. An invalid row
is a warned drop, never a refusal.

Works blocks carry one block-entity byte (`worked_today` and its day) in the existing power-device record
(`PowerDeviceKind` appended: `Sawmill`, `StoneMill`, `Bloomery`, `GasWorks`).

### 11.3 Wire
`PROTOCOL_VERSION` bumps once per slice that adds ids. New packet, appended tag **80, `PlaceState`**, authority to
joiner, changed-only, at most once per 200 ticks, for Places with a column the joiner has been pushed:

```
PlaceStatePacket { places: Vec<PlaceView> }      // at most 64 per packet
PlaceView { cx: i32, cz: i32, hearth_y: i16, stage: u8, alive: bool, plentiful: u8 (bits), turning: u8 (rung or 255),
            progress: u8 (0..=255 of the turning rung), you_are_member: bool }
```

No name and no key is in it. A test destructures `PlaceView` exhaustively and pins its size, the way the
`RegionPeople` test does. The Hearth's roll (§7.4) is a `BlockView::Hearth { names: Vec<String> }` sent only to a
player who opens the Hearth, capped at 64 names of at most 32 bytes, names sanitised as roster names are.

The joined client keeps a `RemotePlaces` map (cap 1,024) and answers `boons_at` from it for prediction (placement
without take, the eat animation); the authority's answer is the rule.

### 11.4 What the player sees
- The **Hearth window**: the place's stage, the five materials each as Short, Turning (with a plain bar) or
  Plentiful, "This place has gone quiet." when it has, the roll, and Welcome buttons for members.
- **Satoshi** gains lines for the first Camp, the first slip, and the first walk out of a turned place into a
  scarce one.
- **Crossing a Place's edge**: a two-word toast at most once a minute, "Entering <stage>" / "Leaving <stage>", and
  the HUD hunger bar gains a small leaf while `fed` applies.
- The F3 Grown-up panel gains a "Places" block: count of Places by stage, the tide as a percentage, the pace. These
  are world figures, never a person's.

## 12. Lines revised (every guard that must change, and its new wording)

The old hard line was "bloom output is presentation only". The new hard lines, binding on every slice:

1. **The turn belongs to a place, never a person.** Capacity, progress, Life and every freedom are properties of a
   Place. No player has a turn score, a contribution count or a rank.
2. **Standing is a yes or no per place.** It is shown only as a roll of names at that place's Hearth. It never
   leaves the world.
3. **Nothing is convertible.** No freedom, stage or standing can be traded, sold or turned into anything.
4. **The colour and the rule agree.** A place that looks grey is quiet; a quiet place gives nothing.
5. **Adult figures stay behind the Grown-up panel and stay about the world.**

Edits each slice must make as it lands (S1 makes the first group; later slices the rest):
- `CLAUDE.md`, Living World bullet: replace "bloom output is presentation only (crops, animals and villagers are
  not affected; consequences are Tier 3 and not built)" with the as-built Tier 3 summary and the five lines above.
- Spec 05: §14 intro ("presentation only ... no wire packet, no save field, no sim-lend `SimSystem`"), §16 hard
  lines, §16.9 (crew moods), §16.12 "Not built"; refresh the stale numbers in §16.
- Spec 01 module table (`bloom/`, and add `places/`); Spec 02 (field 64, layout revision, format version sentence);
  Spec 04 (packet 80, `WorldRules.pace`, protocol note); Spec 06 line on the panel.
- Tier 1 spec D6, D7, §1.8 and Tier 2 spec T3, T10: add a dated note "revised by Tier 3 J1 and J18"; do not rewrite
  history.
- Code comments: `bloom/mod.rs`, `bloom/field.rs`, `bloom/glue.rs`, `bloom/present.rs`, `bloom/terms.rs`,
  `crew_mood.rs`, the `game_loop.rs` bloom tick comment, `tally.rs`, `tally_ui.rs`: "presentation only" becomes
  "presentation; the rule is `places/`".
- Tests: `bloom/glue.rs` `only_a_dedicated_server_measures_bloom_round_its_players` stays true (the `BloomField` is
  still not what the authority reads) and gains a sibling asserting the Places system runs on all three paths. The
  `RegionPeople` 10-byte test is untouched (no field is added to it).
- `docs/ai-guide/21-the-living-world.md` (the "does it change the game?" answer and the Deferred list);
  `docs/player-guide/bloom.md` line "It never changes how hard the game is, what drops, or what you can do";
  `docs/player-guide/the-tally.md`, `who-built-it.md`; new player-guide pages for places and the Hearth.
- **Public site copy** (`tools/sites/marketing/templates/safety.html`, `home.html`, `roadmap.html`;
  `tools/sites/project/templates/built.html`): the safety page's sentence that the game shows aliveness "never as a
  number about a person" stays true; add nothing about the turn until the slice is live (red line 4: copy never runs
  ahead of code). Site edits are a separate change from the engine slice and go out with the release that ships it.

## 13. Red-line check (this spec)

- **1, no directory**: Places are inside one world. Nothing is listed anywhere.
- **2, no operated servers or relays**: no network service is added.
- **3, no central data**: members and deeds live in the world save on the operator's machine, are dropped on
  export, and are never sent to a relay. `PlaceView` names nobody.
- **4, positioning**: copy leads on building and tending a place. "Of this place" is belonging to somewhere you
  built, not a friend list; there is no feed, follower count or profile.
- **Grokster corollary**: `standing_deeds` and pace are ordinary operator and world settings; neither turns a
  safeguard off.

## 14. Tests (named in the house style; each slice adds its own)

Pure: `a_place_is_the_nine_by_nine_columns_round_its_hearth`, `two_hearths_cannot_claim_the_same_column`,
`a_rung_cannot_start_until_the_one_below_is_plentiful`, `slip_is_four_times_slower_than_the_rise`,
`a_long_lived_place_slips_more_slowly`, `one_days_raid_moves_nothing`, `a_quiet_place_cannot_rise_whatever_its_mills`,
`at_full_tide_one_working_mill_is_enough`, `an_idle_world_does_not_drift`, `a_single_huge_wheat_field_never_reaches_the_food_need`,
`every_block_is_classed_or_explicitly_left_out`, `plentiful_holds_until_progress_falls_below_half`,
`a_place_nobody_is_near_is_not_stepped`, `no_command_can_write_the_pace`.

Integration (`test_integration/places.rs`, `TestHost`): `food_fills_more_and_hunger_comes_slower_in_a_camp_for_a_joiner_and_a_host_seat`,
`a_free_block_takes_nothing_to_place_and_drops_nothing_when_broken`, `the_joiner_shadow_and_the_client_agree_on_a_free_placement_in_mirror_and_in_strict`,
`no_hostile_spawns_or_chases_in_a_hamlet`, `dying_in_a_hamlet_keeps_everything_and_makes_no_grave`,
`a_guest_cannot_break_a_mill_and_a_member_can`, `two_deeds_make_a_guest_of_the_place_and_a_welcome_makes_it_one`,
`a_place_view_carries_a_stage_and_bits_and_nothing_that_names_anyone`, `an_exported_world_keeps_the_turn_and_drops_the_members`,
`a_world_saved_before_places_loads_with_no_turn`, `the_places_system_runs_standalone_lent_and_dedicated`,
`a_creative_spell_freezes_a_place_and_does_not_pump_it`.

## 15. Known limits at this tier

- The authority's Life and each client's `BloomField` are two runs of one formula over slightly different inputs
  (the client adds co-presence and the Feast surge), so the colour can lead or lag the rule by a little. Unifying
  them (clients drawing from the authority's Life) is a later slice.
- Capacity is recounted once a minute; a Works block's `worked_today` bit is day-grained, so a mill that stops
  still counts until the next world day.
- A Place's edge is a chunk line and can cut through a build. The Hearth window shows the edge on request (a brief
  outline of particles).
- Dedicated servers show no villagers, so greetings and crew figures are absent there until villager population
  reaches dedicated servers.
- Crews and "Lent a hand" wait on companion slices.
- Guests without a verified key can never hold standing.
- Material classes are hand lists; a modded or future block must be classed by hand (the exhaustive test forces it).
