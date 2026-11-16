# Living World, Tier 3: the turn (from scarcity to plenty, place by place)

Status: BUILD SPEC, 2026-11-15. Written from the owner's design conversation of 2026-11-15. Not built. Every
rule is tagged in §0 as owner-decided, delegated or proposed; a proposal is the spec's default until the owner
changes it, and nobody should stop to ask before building it. Reworked later the same day after an independent
readiness review of slices S0 to S4: integer Place state, active places, no-drop provenance, a private Hearth view,
durable standing, the protection table and safe death are written into the sections below.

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
- **J8 [O]. A place can slip back.** Slipping at its fastest is slower than the slowest rise, speeds up with
  scarcity behaviour, is feedback to the world, and must not be a tool for a player who wants to wreck things.
  §4.5 says how slip is paced; §7.5 says what a place protects and what it does not.
- **J9 [O]. Loss is plain obsolescence.** Nothing softens it. A hand-made thing matters only to whoever cares. §6.2.
- **J10 [O]. "Of this place" is subtly visible.** §7.4.
- **J11 [O]. What stays scarce: places, other people's time (most of all), firsts, living things.** §10.
- **J12 [O]. Built things never rot; machines idle, they do not break; living things need care; use is upkeep.**
  Proposed in answer to the owner's question on decay and accepted by the owner on 2026-11-15. §9.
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
  `WorldSave` field, two new packets (the place state for every joiner, and the private Hearth view). The per-client
  `BloomField` stays as it is and keeps drawing colour and sound; it is no longer the only measure. §11.
- **J19 [P]. Free means "costs nothing to place here", not "conjured items".** Inside a place where a material is
  plentiful, placing a block of that material takes nothing from the stack, and a block placed that way never drops
  anything, wherever it later is and whatever later happens to the place. A block someone paid for drops as it
  always did. No item appears from nowhere, so nothing can be carted out that a machine did not really make. §6.2.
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
- `WorldMeta::new` leaves `pace` at 0. The create dialog (`MenuDialog::Create`, `draw_create_dialog`) offers Sprint,
  Steady (the default) and Saga and writes the choice; the world detail card shows it, read-only.
- **No command, menu, console or admin action may change it.** There is no `/pace`. Pace is written only on these
  paths, and the immutability test names each one:
  - **creation**: the create dialog (`menu.rs`); a dedicated server's fresh world (`server_main.rs`, its `is_new`
    block, from `--pace sprint|steady|saga` or `AXENSTAX_PACE`); a fresh Keep world (`keep_world.rs`, its `is_new`
    block: `AXENSTAX_PACE` if set, else Steady [P]). The Workshop and trial arenas leave it 0 (§2.3);
  - **copies**: `save::fork_world` copies the source's value into the struct it builds; archive unpack, the
    handover import and the handover retained copy carry it inside the metadata they copy;
  - **reading**: deserialising `world_meta.json` (serde default 0) and, after a torn metadata file,
    `save::recovered_meta`, which takes it from the Places carrier (`SavedPlaces.pace`, §11.2), as it already takes
    the generator version from `world.dat`;
  - **replication**: a joined client's `WorldRules::apply_to_meta` (called from `remote_client.rs`, `to_meta`)
    writes the server's value into its local copy of the metadata. A joined client decides nothing with it; it
    only predicts (§11.3).
- A first test walks the command registry and fails if any command name or alias is `pace`. A second reads the
  engine source (the pattern `tick_determinism_lint` uses) and fails if `.pace =` or a `pace:` field initialiser
  appears anywhere but the functions listed above.
- **Unknown values are refused**: a `world_meta.json` whose pace is above 3 is refused as a world from a newer
  build is; a `WorldRules.pace` above 3 refuses the join as malformed; `--pace` with any other word refuses to start.
  On an existing world `--pace` and `AXENSTAX_PACE` are ignored with a logged line.
- It reaches the simulation through `World::apply_meta_rules`, and joiners through `WorldRules.pace` (appended last
  in `WorldRules`; `from_meta`, `apply_to_meta`). `WorldRules::default` sets `pace: 0` explicitly rather than
  reading it from `WorldMeta::new`. Listed in `sim_digest` config.

### 2.3 Worlds with no turn
`pace = 0`, and the Places system never runs, when the world is Creative at creation, `world_type == "flat"`,
`is_workshop`, or a trial arena (`scenario_def` present). A world that is later switched to Creative with `/gamemode`
keeps its pace and its place state, but while the world's play mode is Creative every freedom is moot and the
Places system pauses (state frozen, not reset), so a visit to Creative cannot be used to pump a place.

### 2.4 Existing worlds (owner, 2026-11-15)
**No migration.** Nobody is relying on the worlds that exist today, so nothing is carried over and there is no
"start the turn" offer. A world saved before this tier still loads and plays as it did, with `pace = 0`: no
Places, no turn, and its generated villages stay ordinary villages. The turn exists only in worlds created from
this tier on. Pace is set when a world is made and never changed after; §2.2 lists every path that writes it.

## 3. Places

### 3.1 The Hearth
- **Block 381, `HEARTH`.** Crafted: 8 cobblestone round 1 campfire. Placed by hand. Texture: reuses the furnace
  layers (the atlas is full at 512). It is blast-proof, no piston moves it, it does not burn and it does not fall
  (§7.5 lists every path).
- In a world whose pace is not 0, placing a Hearth founds a Place: the **9 x 9 chunk columns** centred on the
  Hearth's column (144 x 144 blocks, all heights). Key `PlaceKey = (cx, cz)`, the Hearth's column. In a pace-0 world
  it is an ordinary block and founds nothing [P].
- The authority refuses the placement, and the block is put back with a toast, when:
  - its 9 x 9 would overlap another Place of any kind, a village Place or a removed one still kept included: "This
    land is claimed." (the existing toast);
  - the world already holds `MAX_PLACES = 1,024` Places, removed ones included: "This world can't hold another
    place." [P].
  A joiner's refusal goes through the ordinary edit refusal (`EditRefusal::Claimed`), a seat's through the local
  placement arm, so a refused Hearth leaves neither a block nor a Place. A Hearth placed inside a village Place is
  not refused and founds nothing: it becomes that village's hearth (§3.2).
- A Place may contain Plots and Commons; they keep their own rules.
- The player who places it is its **founder**: a member of the place from that moment, first on its roll (§7). S1
  saves this.
- **Breaking it**: only the founder, or a member who has been of the place for at least 3 lived days (§7.5), and only
  while the place is Wild or Camp (§4.6). A Hamlet or above refuses with "This hearth belongs to the place now.";
  anyone else is refused with "Only people of this place can change that." Creative bypasses, as Commons protection
  does.
- **A broken Hearth** makes the Place *removed*: it gives no freedoms and is not stepped, but it keeps its footprint
  (no other Hearth may overlap it) and still counts towards `MAX_PLACES`. Its saved state is kept for 3 lived days
  (the world's lived-day counter in `use_record`, which counts days on which anyone was present anywhere). A Hearth
  placed again on the same column within that time restores it as it was, members, deeds and rungs; whoever places
  it gains no standing by doing so and is a member only if they already were [P]. After 3 lived days the Place is
  forgotten. Expiry is checked on every Places step for every removed Place, whether anyone is near or not.
- A Place is one of three kinds, saved as such: **Hearth** (founded by a player), **Village** (§3.2) or **Removed**.

### 3.2 Village places
In a world whose pace is not 0, every worldgen village becomes a Place. Worldgen places no bell: the key is the chunk
column of the village's generated anchor (`World::village_anchors`, the `anchor_world` that `village_gen` records as
columns generate). Anchors appear as the world is explored, so each Places step looks through `village_anchors` in
sorted grid order and makes a Village Place for each anchor that has none, when its 9 x 9 overlaps no Place and the
world is below `MAX_PLACES`:
- an anchor whose footprint would overlap a player's Place, or a village Place made earlier, does not become a Place;
  the earlier Place stands. The check runs again on later steps, so a village whose blocker is forgotten (a removed
  Place past its 3 lived days) can become a Place then;
- at `MAX_PLACES` no village becomes a Place until one is forgotten;
- only the authority does this: a joined client generates villages to draw them and makes no Place.

A village Place has no founder and cannot be un-founded. It starts **Wild** with whatever its houses, fields and
villagers give it, and its first members reach standing by deeds (§7.2). This is what gives a traveller somewhere to
help (J6, and the owner's "missions to help an area").

**Its hearth.** A Hearth placed inside a village Place founds nothing: it becomes that village's hearth, the block
the place's window (§11.3, §11.4) opens from. One per village; a second is refused ("This place has a hearth.").
Placing it gives no standing. Breaking it follows §3.1's rule and leaves the village Place as it was. Until a
village has a hearth its state shows through the edge toasts (§11.4), and from S5 through its Site Boards' asks
(§4.7). This bends the letter of "a Hearth is refused over a village Place": a Hearth whose footprint only overlaps
a village Place is refused; one standing inside it becomes its hearth [P].

### 3.3 Where a Place applies
A body, a block edit or a machine is "in" a Place when its chunk column is one of the 81. Height does not matter.
Outside every Place the world is as it is today: scarce, with every limit in force. Safety is asked through
`places::safe_at(world, x, z)`, the one seam where a later gift can add a halo outside a footprint (the Lighthouse,
W §3.7); where a footprint and a halo overlap, safe wins [P].

### 3.4 Life: the authority's measure of a Place
The authority measures each **active** Place (§3.5) with the Tier 1 and 2 formula, worked into integers so that a
saved and restored world steps exactly as an uninterrupted one does.

- **Scanning.** Each Places step (every 20 ticks) scans at most **3 columns**, shared round robin across the active
  Places. Each Place keeps a cursor over its 81 columns in a fixed order (x, then z, from the footprint's low corner);
  the Place whose turn it is scans the next loaded column after its cursor. A column that is not loaded is passed
  over and keeps what it had. With one active Place a full sweep takes 27 steps (27 s). The scan has its own budget,
  with its own natural-top cache and generation allowance at the built rate; it does not share the presentation
  `BloomField`'s. A machine that also draws presentation bloom (every standalone client and lending host, and a
  dedicated server measuring round its players) therefore scans those columns twice: once for colour, once for the
  rule.
- **What a scan records**, per column, in the Place's saved state (§11.2):
  - `eco`: the built life term, `bloom::scan::scan_columns` into an `EcoTally`, then `EcoTally::eco` with the
    column's wildlife kinds from the authority's own census. It is computed in `f32` as built and stored at once as
    a byte, `round(eco * 250)`, 0 to 250;
  - `aim`: the column's target, `bloom::level::target_scaled(eco, P, false, shelf scale)`, stored the same way. `P`
    comes from the authority's own tables only: `b` (authors), `u` (lived in), `s` (Shelf), `k` (Commons) and the
    Feast Marker floor of `f`. Co-presence `c` and the Feast surge are left out: they are runtime only;
  - the crop counts and the kitchen and Feast marks that capacity reads (§5.1).
  255 means "never scanned". Nothing after these bytes is floating point.
- **Life** is a permille, 0 to 1,000, with a saved remainder. `aim_mean` is the integer mean, over the columns that
  have been scanned, of `aim * 4`. Until the cursor first wraps, Life is *unknown* and the place is not alive; when it
  first wraps with at least one column scanned, Life is set to `aim_mean` directly. From then on each step eases it:

  ```
  gap   = aim_mean - life                      (signed permille)
  tau   = 360 steps if gap > 0, else 2,400     (the built 360 s and 2,400 s at one step a second)
  acc   = rem + gap
  delta = acc / tau                            (rounded towards zero)
  rem   = acc - delta * tau                    (reset to 0 when the sign of gap changes)
  life  = life + delta
  ```

  The remainder is what lets Life reach its aim: without it any gap below 360 permille would never move.
- A Place is **alive** when Life is known and at least 450 (the built "Waking up" line). Below it the place is
  **quiet**.

### 3.5 Active places
A Place is **active** while at least one living player body stands in one of its 81 columns: a seat or a joiner
present in the world and not dead, the bodies `use_record` already counts as present. Scanning, Life, the capacity
recount, rise, slip, the day mark and the deed checks (§7.2) run only for an active Place, and only while the world
is not in Creative (§2.3). Whether a column is loaded is never the test: a dedicated server keeps its spawn column
loaded with nobody connected (`server_stream`), and a Place there holds steady. A place nobody stands in holds steady
(J8, "a region you've simply left alone holds steady"), so an empty server or an empty Keep neither rises nor slips.
Village founding (§3.2) and the expiry of removed Places (§3.1) are not stepping, and run whether a Place is active
or not.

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
Each rung has a `capacity` (an integer, §5), recounted for an active Place when 1,200 ticks of the world tick counter
have passed since its last count (`counted_tick`), and on the next step after one of its Works blocks is placed or
broken (which sets `counted_tick` to 0). Each rung has a base `need` (§5), weighted by the place's land (§4.7). All
of it is integer arithmetic:

```
D        = 24 * unit                                     (the tide's span, §4.4)
land4    = the land weight in quarters                   (0.5 = 2, 0.75 = 3, 1.0 = 4, 1.25 = 5)
pace2    = the pace's need weight in halves              (Sprint 1, Steady 2, Saga 4)
rest     = D - min(lived_ticks, D)
need_eff = max(1, (2 * need * land4 * pace2 * rest + 8 * D) / (16 * D))   (round half up of
                                                         need * land * pace_need * (1 - tide))
s        = min(capacity, 2 * need_eff)                   (supply is s / need_eff, 0 to 2)
```

The largest `need_eff` is 30 (Food 12 on Upland land at Saga, tide 0).

### 4.3 Progress
Each rung of each Place has `progress`, a `u32` in billionths (0 to 1,000,000,000), and a latched state. Per Places
step (every 20 ticks, `dt = 20`), for an active Place in a world not in Creative:

```
w10    = the rise weight in tenths                       (Food 10, Wood 10, Stone 15, Iron 20, Air 25)
T_up   = w10 * unit / 10 ticks;   T_down = 4 * T_up
rise   = 10^9 * dt * s * 10 / (need_eff * w10 * unit)                                (u64, rounded down)
fall   = 10^9 * dt * (need_eff - 2*s) * strain2 * 15 * 10
         / (need_eff * 2 * ballast15 * 4 * w10 * unit)                               (u128, rounded down)

if the rung below is not Plentiful:          progress -= fall worked with s = 0   (floored at 0)
else if s >= need_eff and the place is alive: progress += rise                    (capped at 10^9)
else if 2*s >= need_eff:                      progress holds
else:                                         progress -= fall                    (floored at 0)
```

`strain2` and `ballast15` are §4.5's. The smallest steps were checked so that nothing stalls at Saga: the smallest
rise (Saga, Air, supply exactly 1) is `2*10^11 / (25 * 360,000)` = 22,222 billionths a step, so the full rise takes
45,000 steps, 12.5 hours, which is the 2.5 x 5 hours of §2.1. The smallest non-zero fall is on the Iron rung at Saga
(`need_eff` 17, the largest odd value Iron reaches, `s` 8, `strain2` 2, `ballast15` 75): `6*10^12 / 7.344*10^10`, 81
billionths a step; every other rung's smallest fall is larger. The largest step (Sprint, Food, supply 2) is
2,777,777.

- State: `Scarce` while `progress` is below 500,000,000 and never latched; becomes **Plentiful** when `progress`
  reaches 10^9; once Plentiful it stays Plentiful until `progress` falls below 500,000,000 (hysteresis, so a place
  does not flicker). Between, the state is `Turning` on the way up and still `Plentiful` on the way down.
- A quiet place (Life below 450 or unknown) cannot rise, whatever its machines. This is the "walled, hoarded place
  goes still" rule: capacity alone is not enough.
- At supply 0, `strain2` 2 and `ballast15` 15 the fall runs at a quarter of the rise rate at supply 1. At its
  fastest (supply 0, `strain2` 6, `ballast15` 15) it runs at three quarters of it, so slip is always slower than the
  slowest rise.

### 4.4 The tide
`tide = min(lived_ticks, D) / D`, with `D = 3 * 8 * unit`: three times the whole unhurried ladder. `lived_ticks` is
new: each Places step adds 20 to it when at least one living player body is present anywhere in the world (the
bodies of §3.5, in a Place or not), so an idle server does not drift; it does not advance in Creative. At tide 1
every `need_eff` is 1: any Place with one working Works block of a rung turns it. So a patient world gets there, a
busy one gets there much sooner, and nothing is ever shown as a countdown (J5). `lived_ticks` is saved in field 64.

### 4.5 Slip: strain and ballast
- **The day mark.** Days in this tier are the world tick counter divided by 24,000 (as `shelf::day_of_tick` does),
  so `/time`, sleeping and a restart do not move them. On the first step of an active Place in a day later than its
  `day_marked`, the place takes its day mark: it moves `eco_mark` into `eco_mark_prev`, sets `eco_mark` to the mean
  `eco` of its scanned columns (in permille), re-reads `strain2` and `ballast15`, and runs the deed checks of §7.2.
  Between marks both stay as read.
- `strain2` is strain in halves, 2 to 6: how hard scarcity behaviour is pushing the place down. It is 2, plus:
  - 2 while the place is quiet (Life below 450 or unknown);
  - 1 if any Commons Shelf in the place is marked looted;
  - 1 if `eco_mark_prev - eco_mark` is 150 or more (the place has been stripped since its previous mark);
  capped at 6. All three are properties of the place read at the day mark. None is tied to a person or a single act.
- `ballast15 = 15 + min(60, lived_days)`, where `lived_days` is the largest lived-day count among the place's columns
  in the Tier 2 use record (ballast is `ballast15 / 15`, 1 to 5). A long-lived place slips up to five times more
  slowly.
- What this guards and what it does not (J8): slip never pays anyone (a Scarce rung drops nothing and unlocks
  nothing); strain is read only at the day mark, so a single raid or a single looting changes nothing until the next
  mark (it can still stop a rise, because a quiet place cannot rise); a place nobody stands in is not stepped. It
  does not stop a player from stripping what they are allowed to break: §7.5 says what a place protects and what it
  does not.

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
**Land.** When a Place's scan cursor first wraps (§3.4), the authority reads the biome worldgen gives each of its 81
columns (from the seed; no chunk needs to be loaded) and the mean `eco` of the columns scanned so far, and stores one
`land` kind. Until then its needs use weight 1.0 (as Mixed) [P]. It weights the base `need` of the rungs:

| Land | Rule of thumb | Food | Wood | Stone | What it teaches |
|---|---|---|---|---|---|
| Farmland | mostly plains, savanna | 0.75 | 1.25 | 1.0 | variety, because one crop blights |
| Woodland | mostly forest, taiga, jungle | 1.0 | 0.5 | 1.25 | tending a grove |
| Upland | mostly mountains, stone at the surface | 1.25 | 1.0 | 0.5 | working stone |
| Village | a worldgen village | 1.0 | 1.0 | 1.0 | starts with houses and fields; needs people (it has no founder, so its first members must reach standing) |
| Stripped | mean `eco` below 0.25 when land is decided | 1.0 | 1.0 | 1.0 | cannot rise at all until its Life passes 450: regrowth first (the Grey Quarry trial is this, as a lesson) |
| Mixed | none of the above | 1.0 | 1.0 | 1.0 | |

Iron and Air are 1.0 everywhere. `land` is saved and never changes.

**Asks.** The capacity count already knows what is missing. The authority turns the gaps of the current rung, and a
quiet place's Life gap, into at most three **asks**, picked from a fixed, numbered list (no free text), for example
"More kinds of crop", "A kitchen", "Animals", "A grove for the mill", "Somewhere green", "Open ground", "Fill the
shelf". They appear in the Hearth window under "This place is short of", and as rows on every Site Board in the
place that the authority ticks itself when the gap closes (a hand tick is refused on these rows). A village Place's
hearth, once it has one, shows the same (§3.2). Asks are worked out at each capacity recount and saved. The Hearth
window shows them from S1; the Site Board rows land with S5 [P]. Nothing is assigned to a person and nothing is
rewarded per ask; closing the gaps is what moves the rung.

## 5. Works: what gives a place capacity

Design rules for every Works block: it does a real job the player can watch (items come out); it idles when not
powered or not fed and resumes at once (J12); it is a `PowerDevice` consumer on the existing binary power model (a
Water Wheel, Windmill, Hand Crank or Steam Generator runs it); its texture reuses existing layers; inside a Place
only the founder or a member of 3 lived days may break it, and it is blast-proof, no piston moves it and it does not
burn (§7.5). Output goes into the container directly below (a chest or a hopper, found as a hopper finds its
destination). A Works block runs a cycle only when that container can take the whole of the cycle's output, and
otherwise idles, so nothing spills and nothing piles up [P]. Rates below are per Works block.

### 5.1 Food (rung 0), `need = 12`
No new block. Capacity is the sum, over the place, of:
- **Fields**: `+2` for each crop kind with at least 16 cells in the place, cap 5 kinds (`+10`), so variety counts,
  not acreage. A cell counts when `blight::crop_kind` names it (the farmed-crop predicate: wheat, carrot, potato,
  corn, papyrus, cotton, hemp, and cornflower, field poppy and buttercup only on tilled soil), at any height. A
  Blighted Crop counts for no kind. The counts are the per-column crop counts the scan records (§3.4), so a column
  that is not loaded at a recount counts what it held when it was last scanned.
- **Animals**: `+1` for each of cow, sheep, pig and chicken with at least 2 living animals standing in the place at
  the recount (an ECS pass like the wildlife census), cap `+3`. The save does not keep untamed animals today (they
  re-scatter on load), so after a reload this term counts what is there at the next recount; until then the saved
  `capacity` stands.
- **Kitchen**: `+2` if a scanned column holds a Campfire, Oven or Furnace within 8 blocks on each axis of a chest
  holding at least one food item; `+2` more if a scanned column holds a Feast Marker (a Feast was held here). Both
  are marks the column scan records.

A mixed farm of three crop kinds and two kinds of animal with a kitchen reaches 10, and 12 with a Feast; a single
huge wheat field gives 2 and blights.

### 5.2 Wood (rung 1), `need = 8`
- **Block 382, `SAWMILL`.** Recipe: 4 planks, 2 cobblestone, 1 iron ingot, 2 sticks. Every 600 ticks while powered,
  and only when the container below can take the output, it fells one grown tree:
  - **Where**: trunks rooted within 6 blocks of the mill horizontally (a 13 x 13 column square centred on it), inside
    the mill's own Place, in loaded chunks only; never in a Plot that is not its author's
    (`plot::is_in_plot_foreign_to_author` with the mill's recorded author; a mill with no recorded author fells in no
    Plot), and never a cell `World::commons_protects` would refuse.
  - **A grown tree** is a root log (a log whose cell below is a block a sapling grows on), the run of logs of the same
    species above it, and every log of that species joined to that run face to face, at most 64 cells and at most 32
    blocks above the root [P]. Every one of those cells must be natural: not player-placed (`World::is_placed`) and
    with no free provenance (§6.2). A tree with any placed or free log, with any cell in an unloaded chunk, or
    reaching outside the allowed area, is left standing whole; a mill never fells part of a tree.
  - **Which tree**: the eligible root nearest the mill by squared horizontal distance, ties broken by lower x, then
    lower z, then lower y [P].
  - **What happens**: the tree's logs are cleared to air (its leaves are left to the built leaf decay), a sapling of
    the same species is set at the root cell, and the logs go into the container below as **planks, 4 per log**. The
    planks are real items: production, not conjuring. The cleared and replanted cells go out through the machine
    phase's cell-change list, as a piston's do.
  - Sapling growth (`growth::advance_saplings`) clears the placed bit, the author and any provenance on the cells it
    writes, so a tree grown from a sapling a player planted is a grown tree [P]. Today the root log keeps the
    sapling's placed bit, because writing air over the sapling clears the author but not the bit.
- Capacity: `+2` per Sawmill that is working (§5.6), cap 3 mills, plus `+1` per tree species with at least 4
  saplings or grown trees within the reach of a working mill (cap `+3`; counted when each mill runs a cycle and kept
  in its Works record). A mill with no grove idles: the grove is the living half (J11, J12).

### 5.3 Stone (rung 2), `need = 8`
- **Block 383, `STONE_MILL`.** Recipe: 6 cobblestone, 2 iron ingots, 1 piston. Must stand on natural stone or
  deepslate (not player-placed, no free provenance); placing it anywhere else is refused with "This needs natural
  stone under it." When powered it puts out 1 cobblestone every 100 ticks without consuming the block under it.
- Capacity: `+3` per Stone Mill that is working (§5.6), cap 3.

### 5.4 Iron (rung 3), `need = 9`
- **Block 384, `BLOOMERY`.** Recipe: 8 bricks or stone bricks round 1 furnace, plus 2 copper ingots. Must have a
  Stone Mill within 16 blocks (its ore feed) and fuel (any furnace fuel in its slot; charcoal counts). When powered
  and fuelled it yields 1 iron ingot every 400 ticks.
- Capacity: `+3` per Bloomery that is working (§5.6), cap 3.

### 5.5 Air (rung 4), `need = 6`
- **Block 385, `GAS_WORKS`.** Specified in the companion spec with the blimp. Capacity `+3` per working Gas Works
  (W §1 says what its output is), cap 2.

### 5.6 Counting
`places::capacity::count(world, place) -> ([u16; 5], Gaps)` is pure and also returns the gaps §4.7 turns into asks.
It sums what the place already holds: the per-column crop counts and kitchen and Feast marks its scans recorded
(§3.4), the live animal count, and the Works records (§11.2).

**Working.** One rule for every Works block: it counts towards capacity if it put out an item within the last 24,000
ticks of the world tick counter, `tick_counter - last_output_tick < 24,000`, with `last_output_tick` 0 for one that
never has. The counter is the world's monotonic `tick_counter` (saved in the authority clock), not the day clock, so
`/time` and sleeping change nothing, and a restart carries on from the saved values. Losing power stops output but
removes no capacity until the 24,000 ticks lapse; when power returns, the next output stamps the record again and the
next recount (at most 1,200 ticks later) sees it. A Works block's record (§11.2) is made when it is placed, dropped
when it is broken, and stamped only by an item actually going into the container below.

## 6. The four freedoms

All four are decided by the authority from the Place table. `places::boons_at(world, x, z) -> Boons` is the single
question every call site asks:

```
Boons { fed: bool, free: MaterialSet (bits Wood, Stone, Iron), safe: bool, crews: bool, air: bool }
```

`Boons::NONE` everywhere outside a Place, in a quiet, removed or not yet measured place, and in a Creative or pace-0
world. `free` covers placing and breaking blocks only: an item cost a later slice wants to waive (Blueprint Paper,
B §2) is its own explicit rule and never reads `free`. Safety is also asked through `places::safe_at` (§3.3).

### 6.1 From hunger (`fed`: Food Plentiful)
For a body standing in the place:
- **Food fills more**: `eat` heals and feeds `ceil(value * 1.5)`.
- **Hunger comes slower**: the drain interval is 1,200 ticks (built: 600).
- **Healing is faster**: the regen interval is 40 ticks (built: 80), still at a cost of one hunger point.
- Starvation, poison and the capacity of both bars are unchanged.

Seams: `item_actions::eat` and `PlayerCombat::tick_metabolism` gain a `fed: bool` argument (today they take no world
input). Every call passes it:
- local seats: the local eat arm in `game_loop.rs` (its call to `item_actions::eat`) and
  `health_sync::tick_slot_combat`, reading `boons_at` from the world the seat plays in;
- joiners in Mirror: `item_actions::serve_eat` (called from `hosted_server.rs`) and the server's per-player
  metabolism in `server.rs`, on the authority;
- joiners in Strict: `serve_strict_eat` (`hosted_server/strict_item.rs`), which calls `item_actions::eat` itself
  after `judge_eat`.

The drain and regen timers are not reset when a body crosses a place's edge: each tick uses the interval in force at
that tick, so a body that walks out of a fed place with more than 600 ticks on its drain timer loses a point at once.
A joiner is still told its hunger; nothing new on the wire for this freedom.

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
1. **Placing a block of the class takes nothing from the stack**, and the cell is marked free (its provenance,
   below). The player must be holding at least one (the mills really make them, so there are plenty). The stack is
   the pattern.
2. **A free cell never yields an item**, whatever later happens: the place slipping, going quiet or losing its
   Hearth, or a piston pushing the block out of the place. Breaking it by hand, a blast, fire or a fall gives
   nothing. So a free block can never be turned back into an item and carried out.
3. **A paid block drops as it always did** [P], inside a place or out: someone paid for it. **Natural** blocks (a
   tree that grew, stone in the ground) drop as they always did, so logs for a recipe are still cut from trees.
4. **A Plan build pays per cell** (below).
5. Crafting, smelting, chests and item entities are untouched. Items made by the mills are real and may be carried
   anywhere; that is production, bounded by the machines' rates, not conjuring.
6. Tools and anything outside the three classes cost what they always did.

**Free provenance.** The chunk's player-placed bit (`Chunk.placed`, read through `World::is_placed`) says only that a
player placed a block, not whether it was paid for. Free provenance is a second bit per cell, kept beside the chunks
rather than in them (a chunk record's layout does not change): `World::free_cells`, a map from chunk position to a
4,096-bit mask (64 `u64`, the shape of `Chunk.placed`), saved in field 64 (§11.2). It names nobody, so it survives
save, a Keep checkpoint and restore, and world export. It is authority state: a joined client's world holds none, and
no client predicts a free cell's yield (a break's yield is the authority's, `break_drops::break_yield`). The rules:
- **set** by the free-placement writer right after `World::place_player_block_as`, on every path that places free:
  the local placement arm, a joiner's accepted edit (Mirror and Strict), and a Plan build's free cell;
- **cleared** by `World::set_placed` (the author funnel every placement and break passes) and by any write that
  leaves the cell air or a fluid. A change of state in place (a door opening, a log stripped, a meta byte) keeps it;
- **carried** to the new cell by `piston::extend`, `piston::retract` and `falling_blocks::tick_falling_blocks`,
  exactly as they carry the placed bit (and, from S2, the author: §7.5);
- **read** by `break_drops::break_yield` (a free cell yields nothing) and by the Sawmill and the Stone Mill (§5.2,
  §5.3).
The map is part of S1's field-64 layout and stays empty until S3 places the first free block.

**Plan builds.** A cell's cost is decided per destination cell after rotation (the anchor plus the rotated offset
`plan::tick_build_reporting` already computes), never per anchor:
- at the start, `plan::start_build` locks materials only for the cells whose destination is not free at that
  moment. The material check (`plan::inventory_has_materials`), the survival lock (`plan::lock_materials_for_mode`)
  and the ghost preview's sufficiency tint (`plan_ui`) count the same cells, through one function,
  `places::paid_cells(world, plan, anchor, rotations)`;
- each cell is decided again when it is placed. A cell free at that moment is placed free: marked, nothing consumed,
  and any item locked for it stays locked. A cell not free is paid from `locked_materials`. A cell not free with
  nothing of its block left locked is skipped as a Commons-refused cell is (counted in `build_skips`), so a place
  that slips mid-build never conjures a block;
- what is still locked at the end comes back with the leftovers (`plan::spill_leftovers`), and `plan::cancel_build`
  refunds what is still locked: exactly the paid cells not placed.
Which cells were paid is therefore saved by what already exists: a placed cell has free provenance or not, and the
unplaced paid cells are the anchor's `locked_materials`. `ConstructionAnchorData` gains no field: it sits nested in
the middle of the save, and growing it would shift every later byte. An NPC Builder commission (`builder.rs`,
client-only, `builder_credit` set) never places free [P].

**Every site that takes or checks a placed block** asks `places::free_here(world, cell, block) -> bool` (the place's
boons at the cell, and the block's class), and passes the answer through reservation, prediction, execution and
recovery, not only to the final take, or the client, the joiner shadow and the Strict window disagree:
- client: `PlayerSlot::take_placeable_for` and `GameState::take_for_placement`, with auto-refill, and the off-hand
  (`take_placeable_cell`, which never auto-refills);
- Mirror shadow: `joiner_inventory::check_placement` and `check_placement_hand` (log-only, as built) take nothing
  for an accepted free placement and one block for any other, exactly as the client did (§11.3);
- Strict: `strict_edits::place_window` on the client's staged copy and on its live window, and on the server in
  `serve_strict_edit`; compound doors (`strict_doors::place_door_joined`, which runs `place_window` on a staged copy
  and then on the live inventory) pass the same answer to both. A Strict seat still places with its main hand only;
- Plan builds, as above.
The break path reads provenance (rule 2), not `free_here`. How a joined client's prediction is corrected when the
place changed under it is §11.3.

**On the possession bridge.** A joiner's placement is checked log-only today (`PossessionTally`). This freedom does
not lean on that: it removes a cost on both sides by the same predicate, in Mirror and in Strict, and the authority's
answer is final (§11.3: a placement claimed free where the authority finds it is not is refused, in both modes). A
modified client that claims a free placement where none is free gains nothing: the block is put back and nothing
was taken.
When enforcement (C3) lands, `free_here` is part of the rule it enforces. No part of this tier adds a new
believed-items path.

### 6.3 From fear (`safe`: stage Hamlet or above)
- **No night spawns in the place.** `spawning::tick_mob_spawning` checks every position it would spawn at, each
  member of a hyena pack at its own offset included, and skips any whose column is safe (`places::safe_at`). That
  covers the bears and hyena packs the night spawn also makes. Animals that are dangerous by day and come by other
  paths (bear, hyena, shark, bee, goat) are unchanged: they are wildlife, not night.
- **Hostiles do not chase a body in the place.** `places::targetable_pos` (the `spawn_protection::targetable_pos`
  idiom, generalised) gives the absent position for a body standing in a safe place. It is applied to the hostile
  target lists on every path: standalone, the brigand pre-pass and `mob_ai` targets in `game_loop.rs` (which pass raw
  positions today, with no spawn protection); on a lending host and a dedicated server, `GameServer::mob_targets`
  (`server.rs`), for local seats and joiners alike. A hostile already chasing a body loses its target on the step the
  body is inside. This covers night spawns, hideout brigands and Berserkers. Wildlife, pets and species interactions
  keep their own body list (`sim_mobs::species`, `MobBodies`), unchanged.
- **Hostile melee contact on a body in a safe place does no damage**: host seats through the `HostileContacts` arm
  (`game_loop.rs`), standalone through `tick_mob_attacks`, joiners in `GameServer::tick_player_hazards`.
- **Raids skip a safe place.** `raid::tick_scheduler_daily` rolls no raid for a village whose Place is safe. A raid
  that has been warned but not yet started is called off if its village is safe when its spawn tick comes [P]; a
  raid already under way goes on, but its raiders cannot target bodies in the place. (Raids are scheduled by a
  standalone client and a lending host only; a dedicated server schedules none.)
- **Dying in the place keeps everything.** If the death position is in a safe place:
  - **the inventory is kept and no grave is made.** Local seats: the death loop in `game_loop.rs` takes the branch
    it already takes in a `keep_inventory` world. Joiners: `HostedServer::handle_joiner_deaths` settles terminal
    grants once (`settle_terminal_grants`, as now), takes the `keep_inventory` branch (no `death::split_window`, no
    grave), and sends the replacement window (`send_inventory_sync`) carrying the copy's **current correction debt**
    instead of the empty debt it sends today. The old life's obligations survive the death, so a death in a safe
    place cannot clear them. The cursor, crafting grid, off-hand and armour are kept, as on every death today;
    in-flight Strict actions are superseded and requests wait for the respawn, as on every death today. A joiner
    save written afterwards carries the debt as built (v2).
  - **the body comes back at the place's Hearth, not at its bed**, so death is never free transport. The respawn
    (`safe_respawn_point` in the local respawn and in `GameServer::respawn_player`) is given the Hearth's cell (a
    village Place with no hearth gives its anchor) instead of the stored spawn. If no safe spot is found there, or
    the body died again within 200 ticks of coming back at that Hearth, it comes back at its bed as today, so a
    Hearth beside lava is not a loop [P]. The Hearth return is held in memory only: a body still dead across a
    restart comes back at its bed.
  Fall, drowning, lava and starvation still kill.

### 6.4 To build big (`crews` at Village, `air` at Town)
`crews` is §8. `air` (the blimp) and the Great Work are the companion spec.

### 6.5 Guests and the freedoms
A guest has the first three freedoms in full (J15). `crews` and `air` are for people of the place (§7).

## 7. Standing: guests and people of the place

### 7.1 What it is
For each Place the world keeps its **members**: rows keyed by `AuthorKey` (a verified npub, or a local seat), each
with the order it joined in, the lived day it joined on, and the last name the world saw for it (§11.2). A player
whose key has a row is **of this place**; everyone else there is a **guest**. It is a yes or no. It has no level and
no score, it is held by this world only, and it is never sent to any other world or service (J21).

A player with no verified key (a guest sign-in on a guest-open server) has no key to record, so stays a guest
everywhere. Local seats on a host or in single-player use their seat key.

### 7.2 How a guest becomes of the place
By **deeds** done in the place. A deed is one of five kinds; doing the same kind twice counts once. Deeds must last:
the two that count blocks are checked at the place's next day mark (§4.5), against what is standing then.

| Deed | Counts when |
|---|---|
| Built | at the day mark, at least 16 blocks stand in the place of which the player is the recorded author and which were paid for (no free provenance, §6.2) |
| Tended | at the day mark, at least 8 crops or saplings stand in the place of which the player is the recorded author (planting records the author, as building does) |
| Gave | the player's gift to the Commons Shelves in the place in one day, net of what they took out of them that day, reached 4 items |
| Feasted | the player held, or was a guest at, a Feast in the place (recorded when the Feast is held, from its shares) |
| Lent a hand | the player took part in a step of a Great Work in the place (companion spec, slice S9) |

Built and Tended are counted afresh at each day mark from the authorship table and the provenance map, so free
blocks earn nothing, and pulling crops up and planting them again earns nothing more than leaving them. Gave keeps
one running net per pending row for the current day: every transfer into a Commons Shelf in the place by that
player adds, every transfer out subtracts, and the net is tested and reset at the day mark (the hook sits where a
Shelf's contents change by a body's window op: Mirror's `window_ops`, Strict's `strict_container`, and the local
container window). Feasted and Lent a hand are recorded when they happen.

A guest becomes of the place on reaching `standing_deeds` different kinds. Default **2**. An operator may set 1 to 4
(`--standing-deeds`, `AXENSTAX_STANDING_DEEDS`, or the hosting panel); it is a server policy, not world state. The
founder is of the place at once. In a village place, and in a Hearth place whose members an export dropped (§11.2),
the first player to reach standing there is its first member.

The world keeps, per place, a pending row for each guest who has done a deed there (§11.2): the kinds earned, whether
they were welcomed, the day's Shelf net and the lived day of their last deed. A row is removed when the player
becomes a member, and dropped when 30 lived days pass with no new deed.

### 7.3 Welcome (J13)
A person of the place may **welcome** a guest who is present: the Hearth window (§11.3) lists the present guests by
name, each with a Welcome button. A welcomed guest needs **one deed fewer** (never fewer than one). One welcome per
guest per place, recorded in the guest's pending row; any member may give it; it cannot be taken back; there is no
way to un-welcome, vote, block or remove. Removing a player is the operator's job (kick and ban, as built). The
authority decides every welcome; the client never predicts one (§11.3).

### 7.4 How it shows (J10)
- **The Hearth's roll.** The Hearth window (a village's hearth's too) has a page "People of this place" listing
  members in the order they joined, with no numbers: by their current roster name when they are present, else by the
  last name the world saw for them. Guests are not listed.
- **Villagers greet.** Where villagers exist, a villager within 6 blocks of a member, at most once per villager per
  world day, shows a speech line "Good to see you, <name>."; a guest gets "Welcome, traveller." No such line exists
  today: the lines, the cooldown and drawing them over the villager are new client presentation, run from the member
  bit the client is told (§11.3). It needs no villager on a dedicated server (J20).
- **The player's own sign.** On becoming of a place: one toast, "You are of this place now.", and the Hearth lights.
- Nothing floats over a player's head, nothing is shown on the roster or the inspect view, and a guest carries no
  mark.

This is the one place this tier shows something about a named person. It is a membership roll of a place, the same
kind of fact as a name on a door; it is not a score. §12 records it as a revision of "never shown per person".

### 7.5 What standing gates, and what a place protects
Standing gates:
- `crews` and `air` (§6.4), and starting or picking a Great Work.
- **Breaking a Hearth or a Works block** inside the place: only the founder, or a member who has been of the place for
  at least 3 lived days (the member row's join day against the world's lived-day counter); a Hearth only while the
  place is Wild or Camp (§3.1). Becoming a member does not at once allow demolition. A refused break gets the new
  `EditRefusal::NotOfThisPlace` (a joiner) or the toast "Only people of this place can change that." (a seat).
- **[P, the owner may change this] Breaking a block another player authored**, inside the place, in Survival: a
  guest may not; a member may. This is the built Commons rule (`World::commons_protects`) applied place-wide to
  guests. It also means a guest may not harvest a crop a member planted.
Creative bypasses all of it, as with Commons protection. A guest may still place, plant, eat, feast, use every
freedom of §6.1 to §6.3, and break natural blocks and their own.

**What is protected, path by path.** The Hearth and the Works blocks hold against every way the engine destroys or
moves a block. Under the guest rule, authored blocks in a place hold against a guest's hands, and inside a place no
blast or fire clears an authored block [P].

| Path | Where | Hearth, Works blocks | An authored block in a place |
|---|---|---|---|
| Network edit, Mirror and Strict | `HostedServer::validate_block_edit`, which `serve_strict_edit` and `strict_door` also reach | refused, `EditRefusal::NotOfThisPlace` | a guest's break refused through `remote_authored_allows` (`EditRefusal::SomeoneElsesBuild`) |
| Local edit (standalone and host seats) | the local break path in `game_loop.rs` beside its Plot and Commons checks, and `commons_blocks_local_edit` at the other local edit sites | refused, toast as above | a guest seat's break refused, toast "Someone else built this." |
| Explosion | `explosion::resolve_blast` | immune (added beside the economy blocks in `blast_resistance`) | not cleared, inside a place, in Survival |
| Piston | `piston::extend`, `piston::retract` | never moved | moved, keeping its author and provenance |
| Fire | `Fire::tick` | does not burn | not burnt, inside a place, in Survival |
| Fluids | `water`, `lava`, `fluids::place_source` | untouched: fluids flow into air only | untouched |
| Falling | `falling_blocks::tick_falling_blocks` | not a falling block | falls keeping its author and provenance |
| Plan stamp | `plan::tick_build_reporting` | skipped, as a Commons-protected cell is | skipped unless the build's starter is its author or a member |
| Growth, leaf decay, path wear, dispensers, a bear eating a crop | `growth`, `LeafDecay::tick`, `path_wear::tick_wear`, `dispenser::realise_order`, `sim_mobs` | untouched: each writes only into air, leaves, grass or crops | a bear may still eat a crop |
| Operator region commands | `worldedit::write_cell` (`/fill` and the rest) | not covered: an operator's cheat, flagged in the World Integrity Ledger | not covered |

Pistons and falling blocks carrying the author revises Tier 2's "a block that moves lands anonymous" (the comment on
`World::set_placed` and the authorship tests that assert it change with S2). **Not protected**: animals (anyone may
still harm them), natural blocks and trees, the Commons Shelf (lockless by design: a guest may take from it, which is
what makes "looted" strain), and a block a piston or a fall carries out of the place, which leaves its protection at
the edge. This tier does not promise that a place cannot be harmed; it protects what this table says.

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
- **Materials**: per §6.2's Plan-build rule; cells outside the free classes are still locked from the builder's
  inventory.
- **No fee.** The sats-fee Builder commission (`builder.rs`) is untouched and stays client-only; crews are a rule on
  the ordinary construction anchor, recorded in field 64's `crews` list (reserved in S1, §11.2), set at
  `plan::start_build` from `boons_at(anchor).crews` and the builder's standing. `ConstructionAnchorData` does not
  grow (§6.2).
- Where villagers exist, up to four walk to the site and swing while it rises (presentation, reusing the Builder's
  site animation). On a dedicated server the build rises with no villagers shown (J20).

**Prerequisite (debt to pay first, not to build on).** Today only a local seat can auto-build a Plan; a joiner is
refused (`JOINED_AUTO_BUILD_TOAST`) because the authority never holds a joiner's Plan body. Crews for joiners need
the Plan-bodies-on-the-authority slice of the companion spec (between worlds, §2). Until it lands, crews work for
local seats and the refusal stays for joiners.

## 9. Upkeep (J12)

- **Built things never rot.** No block is removed, aged or weakened by this tier.
- **Works idle.** Unpowered or unfed, a Works block makes nothing, and its capacity lapses 24,000 ticks after its last
  output (§5.6); powered again, it counts from its next output. Nothing breaks.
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
New module `places/` (`mod.rs`, `state.rs`, `scan.rs`, `capacity.rs`, `step.rs`, `boons.rs`, `village.rs`,
`materials.rs`, `standing.rs`, `protect.rs`, `tests.rs`), each file under about 500 lines; `materials.rs` lands with
S3. New `SimSystem::Places` (`sim_lend.rs`: `COUNT` 29 to 30, `ALL`, `lent_owner` = Server, added to the list of
systems that do not run every tick in `every_tick`, and so to the tally tripwire's cadence rule). It runs every 20
ticks:
- standalone: from `GameState::tick`, next to the use-record phase;
- lending host and `--solo-hosted`: inside the authority window;
- dedicated: inside `GameServer::tick`.

Each run: add to `lived_ticks` (§4.4); make village Places and expire removed ones (§3.1, §3.2); then, for the
active Places only (§3.5), scan (§3.4), ease Life, take the day mark (§4.5), recount when due (§4.2), and step the
rungs (§4.3), in key order. All maps are `BTreeMap`. All saved and digested Place state is integers (§3.4, §4.3):
no `f32` is saved, digested or carried from one step to the next. `tick_determinism_lint`
(`test_integration/tick_determinism_lint.rs`) reads literal file names and does not recurse into directories, so
every production file of `places/` and `bloom/scan.rs` and `bloom/eco.rs` are added to its file list by name.

**Restore must not change the future.** An uninterrupted run and a run that is saved and restored, or Keep
checkpointed and restored through the `authority_checkpoint` API, make identical later decisions: the same Life,
progress, states and asks at every later step. The test runs in a world with mobs off, because the census reads
untamed animals and the save does not keep them (they re-scatter on load); everything else the step reads is saved.

### 11.2 Save
One appended field, **`WorldSave` field 64, `places: Option<SavedPlaces>`**. Its whole layout lands in S1, empty where
a later slice fills it, so S2 moves no save number and S3 moves the layout revision only for its new block ids:

```
SavedPlaces {
  pace: u8,                                    // the world's pace (§2.2); restores a torn meta
  lived_ticks: u64,                            // §4.4
  places: Vec<SavedPlace>,                     // sorted by key
  free_cells: Vec<SavedFreeChunk>,             // §6.2, sorted by chunk; S3 fills it
  works: Vec<SavedWorks>,                      // §5.6, sorted by cell; S3 fills it
  crews: Vec<(i32, i32, i32)>,                 // anchors a crew raises (§8, S7); empty until then
}
SavedFreeChunk { chunk: (i32, i32, i32), bits: Vec<u64> }      // exactly 64 words, never all zero
SavedWorks {
  cell: (i32, i32, i32), kind: u8,             // 0 Sawmill, 1 Stone Mill, 2 Bloomery, 3 Gas Works
  last_output_tick: u64,                       // 0 = never
  timer: u32,                                  // ticks towards the next cycle
  grove: u8,                                   // Sawmill: tree species counted at its last cycle
}
SavedPlace {
  key: (i32, i32),
  kind: u8,                                    // 0 Hearth, 1 Village, 2 Removed
  hearth: Option<(i32, i32, i32)>,             // the Hearth block; a village's hearth, if it has one
  removed_lived_day: u32,                      // kind Removed: the lived day its Hearth was broken
  revision: u32,                               // §11.3
  land: u8,                                    // §4.7; 255 = not yet decided
  life: u16, life_rem: i16, life_known: bool,  // §3.4
  cursor: u8, wrapped: bool,                   // §3.4: next column to scan, 0 to 80
  columns: Vec<SavedColumn>,                   // exactly 81: x, then z, from the footprint's low corner
  rungs: [SavedRung; 5],                       // SavedRung { progress: u32 (billionths), plentiful: bool }
  capacity: [u16; 5], counted_tick: u64, asks: [u8; 3],
  day_marked: u32, eco_mark: u16, eco_mark_prev: u16, strain2: u8, ballast15: u8,
  members: Vec<SavedMember>,                   // sorted by key
  next_seq: u32,
  pending: Vec<SavedPending>,                  // sorted by key
}
SavedColumn { eco: u8, aim: u8, crops: [u8; 10], marks: u8 }  // 255 = never scanned; marks: kitchen 1, Feast 2
SavedMember { key: AuthorKey, joined_seq: u32, joined_lived_day: u32, last_name: String }  // name: at most 32
                                                                                           // bytes, sanitised
SavedPending { key: AuthorKey, earned: u8, welcomed: bool, gave_day: u32, gave_net: i16, last_deed_lived_day: u32 }
```

- **Encoding**: serde derives for arrays of at most 32 elements, so the 81 columns and the 64-word masks are
  `Vec`s whose length the reader checks; a row with the wrong length is a warned drop. Every other array in the
  schema is 10 elements or fewer.
- **Numbers**: `WORLD_SAVE_FIELD_COUNT` 63 to 64; the layout revision and `SAVE_FORMAT_VERSION` move with it and again
  with each slice's new block ids (381 to 385 across the slices); the Spec 02 sentence and footer table move per the
  built procedure.
- **Present when it matters**: `places` is `Some` in every save of a world whose pace is not 0, even one with no
  Place yet, because it carries the pace; it is `None` in a pace-0 world. `save::recovered_meta` reads `pace` from it
  when it rebuilds a torn `world_meta.json`.
- **Identity**: `members` and `pending` name players (every `AuthorKey`, every `last_name`), so **world export
  empties both lists** (`world_archive::pack_world_for_export`), as it drops `plot_succession`. The turn state, the
  provenance map, the Works records and `crews` are kept: they name nobody. A Hearth place arrives with no members and
  behaves as a village place does: the first player to reach standing is its first member. A handover's transfer copy
  keeps the rows, with seat keys turned into the source's npub as `SavedAuthorship::neutralise` does (and refused for
  a split-screen seat, as there). An invalid row is a warned drop, never a refusal.
- **Works runtime state lives here, keyed by cell, not in the power-device record.** `PowerDeviceData` is nested
  inside `WorldSave` field 41 (`power_devices`), and growing it would shift every later byte of every save that holds
  a power device. `PowerDeviceKind` only gains appended variants (`Sawmill`, `StoneMill` in S3; `Bloomery`,
  `GasWorks`, `Winch` later), which old saves never contain. A test loads a save written before field 64 that holds
  power devices and checks every device and every later field.
- **Sites the built procedure touches** (named so none is missed): the exhaustive destructure in
  `WorldSave::sort_unordered_rows`; the tail reader (`read_tail`, `TailReader`) and the tail-size table
  (`absent_tail_encoded_len`, a new arm 64); the field-count tripwire and footer row (`save_format.rs`); the Spec 02
  sentence its test checks; the checkpoint mutation row (`save_fields!` in
  `test_integration/authority_checkpoint_mutation.rs`); `sim_digest`; the export rule (`world_archive`); the handover
  rule (`handover/live/eligibility.rs`, `neutralise`).

### 11.3 Wire
`PROTOCOL_VERSION` bumps once per slice that adds ids or wire fields.

**Packet 80, `PlaceState`**, authority to joiner:

```
PlaceStatePacket { full: bool, places: Vec<PlaceView>, gone: Vec<PlaceGone> }   // at most 64 of each
PlaceView { cx: i32, cz: i32, revision: u32, hearth_y: i16, stage: u8, alive: bool, plentiful: u8 (bits),
            free: u8 (bits), safe: bool, fed: bool, turning: u8 (rung or 255), progress: u8 (0 to 255),
            you_are_member: bool }
PlaceGone { cx: i32, cz: i32, revision: u32 }
```

- **Interest**: the Places with at least one column the joiner has been pushed (`ClientChunkPush::sent_columns`, as
  `region_people` uses).
- **Revision**: each Place keeps a saved `revision`, raised whenever anything in its view changes except
  `you_are_member` (that bit is per joiner and compared per joiner, as `region_people` compares its own sent values).
  The client keeps the highest revision it has for a key and ignores an older view or `gone`, so a delayed packet
  never undoes a newer one.
- **Full snapshot**: on join, and whenever the joiner's world changes (a reconnect, a different world), the server
  sends a full snapshot. Its first packet has `full: true` and the client clears its map before applying it; more
  packets follow with `full: false` while more than 64 Places are in view. The client also clears its map itself when
  it leaves a world.
- **Changes**: after that, changed-only. A change to `stage`, `alive`, `plentiful`, `free`, `safe`, `fed` or
  `you_are_member` goes out on the next Places step (20 ticks); a change to `progress` alone at most once per 200
  ticks.
- **Gone**: a Place that is removed or forgotten, or that leaves the joiner's interest, is sent once in `gone` with
  its revision, and the client drops it.

No name and no key is in it. A test destructures `PlaceView` exhaustively and pins its serialised size (its bincode
bytes, as the `RegionPeople` test pins its own; not `size_of`).

**Prediction, and how a wrong one is corrected.** The joined client keeps a `RemotePlaces` map (cap 1,024) and
answers `boons_at` from it to predict: placement without a take, the eat animation. The authority alone decides
whether an edit was free, when it applies it. From S3 each placement carries the client's claim, a `free: bool`
appended per edit (`InputPacket.edit_free`, index-aligned to `block_changes`, for Mirror; a `free` field on the typed
edit intent for Strict). One rule in both modes: **a placement may always be paid; it is free only when the client
claimed free and the authority finds the cell free.** So:
- **Claimed paid, found free** (the place rose before the client heard): accepted as a paid placement. The client
  took one block; the server's copy takes one too (Mirror's shadow through `check_placement`, Strict's staged
  `place_window`); the cell gets no free provenance and drops as a paid block. Both copies agree and nothing needs
  correcting; the player paid one block they need not have.
- **Claimed free, found not free** (the place slipped, or a modified client): refused. Mirror: the edit is refused
  through `validate_block_edit`'s path with the new `EditRefusal::NotFree` and the real block is sent back
  (`send_back_refused_edit`); the client took nothing and the shadow takes nothing, so no inventory needs
  correcting. Strict: `refuse_strict_edit` with `RefusalKind::StaleWorld`: the block is put back, a `Refused` row is
  recorded and `queue_live_correction_replace` sends the whole window; later in-flight actions become
  `Superseded`, as for any refused Strict edit. Either way the client predicts again from its newer `PlaceState`.
- **Local seats** (standalone, and a lending host's seats) read the authority's own Place table and never mispredict.
This adds no correction path: both outcomes use the acceptance and refusal paths each mode already has.

**Packet 82, `HearthView`**, request and reply (voice is parked and no longer holds 82). The Hearth window is a
private view, asked for by the player who opens it and sent to nobody else; it is never one of the block views
streamed to everyone holding a chunk (`block_views`).

```
client to server: HearthRequest { hearth: [i32; 3], op: Open | Refresh | Close, incarnation: u64 }
server to client: HearthReply   { hearth: [i32; 3], incarnation: u64, view: Option<HearthViewBody> }  // None: closed
HearthViewBody {
  stage: u8, alive: bool, quiet_line: bool,
  materials: [(state: u8, bar: u8); 5],        // Short, Turning (bar 0 to 255), Plentiful
  asks: [u8; 3], free: u8 (bits),
  members: Vec<Text<32>>, more_members: bool,  // at most 64 names, then "and others"
  guests: Vec<(token: GuestToken, name: Text<32>)>,  // at most 16
  you_are_member: bool, may_welcome: bool,
}
GuestToken { slot: u8, generation: u32 }
```

- `Text<32>` is the bounded text type `quest_wire` uses; every name is sanitised (`display_text::sanitise`, §11.4)
  before it is bounded. A full body is about 3 KiB.
- **Outside the action queue.** Quest and pack views are asked for through typed actions (`ActionIntent::Quest`,
  `ActionIntent::Pack`). A `HearthRequest` is not: it changes no window, block or standing, so it needs no place in
  the typed order and is served on arrival in both inventory modes, like a chat line. Only the Welcome below, which
  changes standing, is a typed action.
- **Guests** are the present players standing in the footprint who are not members and hold a verified key (one with
  no key can never reach standing, so is not listed). Each is named by a token: its server slot and the slot's
  connection generation (`ServerPlayer.attach_gen`, checked with `GameServer::is_joiner_of_gen`). A token that no
  longer matches a connected body is stale; a reconnect gives the slot a new generation, so every token from before
  is stale. Local seats are listed with their seat and generation 0.
- **Reach and life of the view**: `Open` is answered only when the requester's body is within the reach a container
  open uses and the Hearth stands; otherwise `None`. While it is open the server sends a fresh body when anything in
  it changes, at most once per 20 ticks, and `None` when the body leaves reach, the Hearth is broken, or the player
  dies or disconnects; the client's `Close` ends it. A `Refresh` is answered at most once per 20 ticks. One open view
  per player; a new `Open` closes the old one. S1 sends `members` (the founder) and an empty `guests`; S2 fills both.
- **Welcome** (S2) is `ItemAction::Hearth { cell, op: Welcome { token } }`. The authority checks that the actor is a
  member and within reach, that the Place stands at `cell`, and that the token names a connected, present guest in
  the footprint, of the same generation, not a member and not already welcomed; anything else is refused with the
  note "That traveller isn't here now.". Membership is never predicted: the client shows the result when the outcome
  and the next `HearthReply` arrive.
  - Mirror: the `ItemAction` packet (62) and its `ItemActionOutcome` (63), served by `item_actions` on the
    authority.
  - Strict: `ItemAction::Hearth` joins the typed item actions the server recognises (`hosted_server/actions.rs`,
    beside `Eat`, `CreativeGive`, `Drop`, `Sleep` and `Shoot`, so it no longer pauses the session as untyped) and the
    client's `strict_requests::route_item`, with `predicts_nothing`. It is served by `serve_strict_hearth`, on the
    pattern of `serve_strict_sleep`: judge, then a terminal `Accepted` or `Refused` row through
    `prepare_typed_result` and `complete_typed_result`, and an `ItemActionOutcome`. A replayed request gets the same
    terminal result through `receive_typed_action`'s duplicate path (`ActionResults::repeat`).

### 11.4 What the player sees
- The **Hearth window** (packet 82): the place's stage, the five materials each as Short, Turning (with a plain bar)
  or Plentiful, which classes are free (from S3), "This place has gone quiet." when it has, what the place is short
  of (§4.7), the roll, and from S2 the present guests with a Welcome button for members. Every name shown passes the
  shared sanitiser S0 adds (`display_text::sanitise`: control and bidirectional characters removed, then cut at a
  character boundary to 32 characters and 32 bytes).
- **Satoshi** gains lines for the first Camp, the first slip, and the first walk out of a turned place into a
  scarce one.
- **Crossing a Place's edge**: a two-word toast at most once a minute, "Entering <stage>" / "Leaving <stage>", and
  the HUD hunger bar gains a small leaf while `fed` applies.
- The F3 Grown-up panel gains a "Places" block: count of Places by stage, the tide as a percentage, the pace. These
  are world figures, never a person's.
- Every new string passes `copy_lint`. Its automatic scan covers only top-level `*_ui.rs` files and `menu.rs`, so the
  strings in `places/`, `places_client.rs` and `satoshi.rs` are added to its list by name.

## 12. Lines revised (every guard that must change, and its new wording)

The old hard line was "bloom output is presentation only". The new hard lines, binding on every slice:

1. **The turn belongs to a place, never a person.** Capacity, progress, Life and every freedom are properties of a
   Place. No player has a turn score, a contribution count or a rank.
2. **Standing is a yes or no per place.** It is shown only as a roll of names at that place's Hearth. It never
   leaves the world.
3. **Nothing is convertible.** No freedom, stage or standing can be traded, sold or turned into anything.
4. **The Hearth is the authority on a place's state.** The colour on screen is each client's own impression, drawn
   by its `BloomField` from slightly different inputs (co-presence, the Feast surge, what it has loaded, region by
   region rather than over the 81 columns), so a green edge round a stripped centre can look alive while the Hearth
   says quiet, and the two can differ for a while. A quiet place gives nothing, whatever colour a client shows.
   Drawing colour from the authority's Life is a later slice.
5. **Adult figures stay behind the Grown-up panel and stay about the world.**

Edits each slice must make as it lands (S1 makes the first group; later slices the rest):
- `CLAUDE.md`, Living World bullet: replace "bloom output is presentation only (crops, animals and villagers are
  not affected; consequences are Tier 3 and not built)" with the as-built Tier 3 summary and the five lines above.
- Spec 05: §14 intro ("presentation only ... no wire packet, no save field, no sim-lend `SimSystem`"), §16 hard
  lines, §16.9 (crew moods), §16.12 "Not built"; refresh the stale numbers in §16.
- Spec 01 module table (`bloom/`, and add `places/`); Spec 02 (field 64, layout revision, format version sentence);
  Spec 04 (packets 80 and 82, `WorldRules.pace`, from S3 the per-edit `free` prediction, protocol note); Spec 06 line
  on the panel.
- Tier 1 spec D6, D7, §1.8 and Tier 2 spec T3, T10: add a dated note "revised by Tier 3 J1 and J18"; do not rewrite
  history. With S2, the Tier 2 authorship rule "a block that moves lands anonymous" gains the same kind of note
  (pistons and falls now carry the author, §7.5).
- Code comments: `bloom/mod.rs`, `bloom/field.rs`, `bloom/glue.rs`, `bloom/present.rs`, `bloom/terms.rs`,
  `crew_mood.rs`, the `game_loop.rs` bloom tick comment, `tally.rs`, `tally_ui.rs`: "presentation only" becomes
  "presentation; the rule is `places/`". With S2, the comment on `World::set_placed` about moved blocks.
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
  No copy, in the game or out of it, says a place cannot be harmed: it says what §7.5 protects.

## 13. Red-line check (this spec)

- **1, no directory**: Places are inside one world. Nothing is listed anywhere.
- **2, no operated servers or relays**: no network service is added.
- **3, no central data**: members and deeds live in the world save on the operator's machine, are dropped on
  export, and are never sent to a relay. `PlaceView` names nobody; the Hearth view goes only to the player who opens
  it.
- **4, positioning**: copy leads on building and tending a place. "Of this place" is belonging to somewhere you
  built, not a friend list; there is no feed, follower count or profile. Safety copy claims only what is built.
- **Grokster corollary**: `standing_deeds` and pace are ordinary operator and world settings; neither turns a
  safeguard off.

## 14. Tests (named in the house style; each slice adds its own)

Each test names its harness, and each slice's done-when in the plan says which it adds:
- **Pure**: `places/tests.rs`, no world.
- **Authority**: `TestHost` (`test_harness.rs`), a `GameServer` with no transport: the rules as a dedicated server
  runs them.
- **Lent**: a real `HostedServer` through the lend window (`sim_lend::LentSim` with `OwnedSimParts`, as
  `test_integration/lent_world.rs` does): the rules inside a lending host's authority window.
- **Joined**: a real `HostedServer` and a real `RemoteClient` over the in-process channel transport
  (`joiner_authority::join_guest`; Strict seats as the `hosted_server/c3d_*` client tests set them up, with
  `InventoryMode::Strict`): what a joiner is actually sent, in Mirror and in Strict.
- **Client**: `HeadlessGame` (`test_game_harness.rs`), the full client, standalone and `--solo-hosted`. These tests
  are `#[ignore]` (they need a GPU) and are not part of `./check.sh`; each slice runs its own locally,
  `cargo test --lib -- --ignored game_harness`, one build at a time, and says so at merge.

Pure: `a_place_is_the_nine_by_nine_columns_round_its_hearth`, `two_hearths_cannot_claim_the_same_column`,
`a_rung_cannot_start_until_the_one_below_is_plentiful`,
`at_supply_zero_strain_one_and_ballast_one_slip_runs_at_a_quarter_of_the_rise`,
`slip_at_its_fastest_is_slower_than_the_slowest_rise`, `a_long_lived_place_slips_more_slowly`,
`a_strain_input_changes_nothing_until_the_next_day_mark`, `a_quiet_place_cannot_rise_whatever_its_mills`,
`at_full_tide_one_working_mill_is_enough`, `an_idle_world_does_not_drift`,
`at_tide_zero_one_crop_kind_alone_is_short_of_the_food_need_at_every_pace`,
`plentiful_holds_until_progress_falls_below_half`, `saga_progress_never_stalls_at_the_smallest_step`,
`life_reaches_its_aim_from_a_gap_of_one_permille`, `a_restored_place_state_steps_exactly_as_an_uninterrupted_one`,
`no_command_can_write_the_pace`, `only_the_named_paths_write_the_pace`, `an_unknown_pace_is_refused`,
`every_block_is_classed_or_explicitly_left_out` (S3).

Authority, lent, joined and client tests are listed slice by slice in the plan's done-when clauses. Together they
cover: the Places system on every path; an empty dedicated server whose spawn Place stays loaded neither rising nor
slipping; a save, a checkpoint and an export that change no later decision; delayed `PlaceState` with an edit in
flight in both directions and both inventory modes; the private Hearth view; the protection table of §7.5 with a
guest's keg, a piston, a local seat and a joiner; the free-material routes (a slip, a piston push, a Plan over the
edge, a mill fed player-built logs); durable deeds; and safe death with debt owed and grants pending, across a
restart.

## 15. Known limits at this tier

- The authority's Life and each client's `BloomField` are two runs of one formula over different inputs, so the
  colour can lead or lag the rule, and in a patchy place can disagree for as long as the patch lasts (§12, line 4).
  Unifying them (clients drawing from the authority's Life) is a later slice.
- Every machine that draws bloom and holds the authority scans the same columns twice (§3.4).
- Capacity is recounted once a minute, and a Works block counts for 24,000 ticks after its last output, so a mill
  that stops still counts for up to a world day.
- The save does not keep untamed animals, so a reload can change the Food rung's animal term at the next recount.
- A Place's edge is a chunk line and can cut through a build. The Hearth window shows the edge on request (a brief
  outline of particles). A block a piston or a fall carries over the edge leaves its protection behind (it keeps its
  free provenance).
- The Hearth return after a safe death is held in memory; a body that is dead across a restart comes back at its bed.
- Dedicated servers show no villagers, so greetings and crew figures are absent there until villager population
  reaches dedicated servers. They schedule no raids either.
- Crews and "Lent a hand" wait on companion slices.
- Guests without a verified key can never hold standing.
- Material classes are hand lists; a modded or future block must be classed by hand (the exhaustive test forces it).
