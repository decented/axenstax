# Authoring a Trial (Explorer Challenge)

This is a copy-pasteable recipe for adding **one new Explorer Challenge trial**
to AxeNStax. It is written so a weak/cheap model can follow it mechanically
and still ship something correct — every step names the exact file, the exact
thing to add, and what breaks (silently, or loudly) if you get it wrong.

A trial today is **one JSON file plus five small Rust edits** scattered across
two files. There is a lint suite (`trials_lint`, see the very last section)
that turns almost every mistake into a loud, specific `cargo test` failure —
but only if you actually run it. **Always finish by running it.**

Background/design docs (read only if you want the "why", not required to
author a trial): `docs/foundations/2026-06-06-feature-coverage-challenges.md`
(the event/objective system) and `docs/foundations/2026-06-24-trials-fun-redesign.md`
(the fun-first voice/arena redesign these trials follow).

All file paths below are relative to `game/engine/`.

---

## 1. The annotated `ScenarioDef` schema

A trial's JSON deserialises into `ScenarioDef` (defined in `src/scenario.rs`).
Fields with no default are **required** — omit them and `load_scenario_def`
returns a parse error. Fields with a default are optional.

```jsonc
{
  // REQUIRED. For a hand-authored trial this is always the literal string
  // "Challenge" (the other ScenarioKind values — HashDash/SatoriRush/
  // Test — are the engine's own built-in game modes, not something you author).
  "kind": "Challenge",

  // REQUIRED. The one-line premise shown in the Trials list, e.g.
  // "Quarry Run — break twenty blocks and feel a mine take shape".
  "display_name": "Title — one-line premise",

  // REQUIRED BY LINT for every bundled trial (default: null). The picture on
  // the trial's card in the lobby's Trials gallery. Two forms:
  //   (a) one `/give`-style name, e.g. "furnace": a block is drawn as a lone
  //       isometric cube, any other item (e.g. "bone") as a colour swatch;
  //   (b) a DIORAMA: a list of up to 8 blocks on a small integer grid, drawn as
  //       a little isometric scene (the form every bundled trial uses):
  //         [ { "block": "stone",   "at": [0, 0, 0] },
  //           { "block": "furnace", "at": [0, 1, 0] } ]
  //       `at` is [x, y, z]: x runs to the lower right, z to the lower left,
  //       y is up (y 0 is the floor). Keep each coordinate in -6..=6, one block
  //       per cell, and stack on something (nothing is drawn for gravity).
  //       Every `block` must be a real BLOCK name (see §4), not an item. Mobs
  //       cannot be drawn: suggest them with their blocks (hay, bones, fence).
  //       Non-solid blocks (crops, torches, doors) draw as upright sprites,
  //       rails/plates/cable as flat tiles, water/lava as bright liquid cubes.
  //       Aim for 3-8 blocks that tell the trial at a glance.
  // Presentation only — it changes nothing about play. `trials_lint` fails if
  // a name does not resolve, a diorama block is not a block, there are more
  // than 8, two share a cell, or one is off the grid.
  "card_art": [
    { "block": "stone", "at": [0, 0, 0] },
    { "block": "furnace", "at": [0, 1, 0] },
    { "block": "iron_block", "at": [1, 0, 0] }
  ],

  // OPTIONAL (default: null = visible from the start). UNLOCK BY DOING: when
  // the trial appears in the gallery. Only the ten front-shelf trials and
  // Scavenger leave it out; EVERY new trial sets it (a test fails otherwise).
  //   "on":    ChallengeEvents — ANY of them happening once, anywhere (the
  //            player's own world or any arena), unlocks the trial.
  //   "after": trial tokens — ALL of them completed unlocks it.
  //   Either clause unlocks (`on` OR `after`, never both required: the Grey
  //   Quarry has `on: [PlaceWentGrey]` and `after: ["generator"]`, and either
  //   one makes it appear). Give at least one. Same event JSON as objectives.
  //   "hint":  REQUIRED one-line nudge shown while it is hidden, in the shape
  //            "Something about horses…" (UK English, no money words).
  // `trials_lint` checks every `after` token exists, the hint is set, every
  // `on` event is really fired in gameplay, and the trial is reachable from the
  // front shelf (no unlock cycles, no orphans).
  "unlock": {
    "after": ["smelt"],
    "hint": "Something about a dark room and a switch\u2026"
  },

  // GOTCHA: this exact string is ALSO the reverse-lookup key. The running
  // scenario only carries its display_name at runtime (not your JSON's
  // filename or token) — so `challenge_help_for_display`, `trial_satoshi_for_display`,
  // and `trial_recipe_hints_for_display` all match the LIVE display_name
  // against `challenge_listing()`'s (token, display_name) pairs to find your
  // authored help/voice/hints. The finish postcard does the same
  // (`postcard::token_for_challenge`): it is kept under the token found here. If display_name here doesn't byte-for-byte
  // match what challenge_listing() reports (i.e. what's actually in this same
  // JSON file), those reverse-lookups silently return ("", "") / &[] and the
  // in-game help panel goes blank. In practice: just don't hand-edit
  // display_name in two places that could drift — there IS only one place
  // (this field), so this only bites if you literally paste an old
  // display_name string somewhere by mistake.

  // OPTIONAL (default: empty). Items placed in EVERY local player's hotbar
  // when the trial starts. `name` is a `/give`-vocabulary token (snake_case,
  // hyphens also accepted — normalised to underscore) — see §4 "Valid names".
  "kit": [
    { "name": "stone_pickaxe", "count": 1 }
  ],

  // REQUIRED. What ends the trial. See §2 "Objective shapes" below — for a
  // new Explorer Challenge this is almost always `Action`, `Sequence`, or
  // `Checklist` (Timed/FirstSatori/FreeRoam are for the built-in games, not
  // Explorer Challenges).
  "objective": {
    "Action": {
      "event": { "BreakBlock": { "block": null } },
      "count": 20
    }
  },

  // OPTIONAL (default: "None" — no running score; the trial's HUD is the
  // objective checklist, not a score readout). Every current Explorer
  // Challenge either omits this or doesn't need it — leave it out unless
  // you're building a score-attack (Scavenger's InventoryVariety is the one
  // exception among Challenges).
  // "scoring": "None",

  // OPTIONAL (default: null). A fixed world seed for a fair repeatable map, on
  // the CURRENT world generator (every new world's). The player spawns where
  // that seed's spawn search puts them, so the same seed is the same spot every
  // time. A dressed arena (see "Dressed arenas" below) pins one; so do
  // Scavenger, Dig Dash and Satori Rush (and each race, in `trials::CATALOG`).
  // "arena_seed": 1214218450,

  // OPTIONAL (default: false). Hides "Switch to Creative" in the pause menu
  // during the run. Explorer Challenges leave this unset/false.

  // OPTIONAL (default: "Reuse"). World lifecycle across replays. Explorer
  // Challenges leave this unset. From the gallery a trial launches a FRESH
  // `exp-*` world (the arena, mobs and kit are laid once, on the first play
  // tick). Only a `/scenario <token>` typed in your own world, or a kit-less
  // start from the J board, overlays the player's CURRENT world instead —
  // see `provision_all_players`'s fair_start logic: only a Timed Challenge,
  // like Scavenger, wipes the inventory.

  // GROUND RULE: a trial with an `arena` names its ground. Either
  // `"world_type": "flat"` (a plain floor: the lab, power, piston and machine
  // trials, where scenery adds nothing), or a pinned `arena_seed` on a natural
  // world AND an `arena.pad` (see "Dressed arenas" below) with every arena cell
  // on the pad. On random terrain with no pad a campfire floated and brigands
  // spawned in rock on four of five test worlds. The lint
  // `every_arena_trial_names_its_ground` fails a bundled trial that does not.
  // OPTIONAL (default: null each). Fresh-arena world shape, applied only when
  // the Trials board LAUNCHES a fresh world for this challenge (not when a
  // player runs `/scenario <token>` in their own world). Every current
  // Explorer Challenge sets `game_mode` and `time_lock` (below) plus
  // `mobs_enabled` (further below) to a fixed value; `weather_lock` (also
  // below, between them) is genuinely optional — only one trial uses it so
  // far (see its own note).
  "game_mode": "survival",   // or "creative" (only if the trial genuinely
                             // needs flight/instant-break/infinite blocks —
                             // e.g. "build", "lava-floor", any Tech trial
                             // wiring cable/pistons/logic).
  "time_lock": "day",       // or "night" (only three trials that want the
                             // ambient dark currently use "night" —
                             // "power"/"logic-gate"/"generator", the Tech
                             // trials whose glow/circuit effect reads best
                             // after dark; most trials use "day").

  // OPTIONAL (default: null). Pins the LOCAL weather window for as long as the
  // trial runs: exactly "clear" | "rain" | "storm". Unlike the three fields
  // above (world-shape values baked into the fresh arena's WorldMeta), this is
  // re-applied every tick from the RUNNING scenario, so `/scenario <token>` in
  // your own world pins the weather too — and it lands before the tick samples
  // the wind, which is what lets Power Plant ("generator") guarantee a turning
  // wind turbine.
  // An unrecognised value is IGNORED at runtime (forward-compatible defs) and
  // fails `trials_lint`'s `every_bundled_weather_lock_is_a_value_the_engine_honours`
  // at test time. A Workshop world still never has weather, lock or no lock.
  "weather_lock": "storm",
  "mobs_enabled": false,    // Turns off AMBIENT/ecosystem mob spawning so
                             // nothing except your authored `arena.mobs`
                             // exists. Every current Explorer Challenge sets
                             // this to false — arena-placed mobs spawn
                             // regardless of this flag (see `apply_arena_setup`
                             // in game_loop.rs), so this only suppresses
                             // UNWANTED extra wildlife wandering in.

  // OPTIONAL (default: null). Only set on the three ⚡ Race scenario wrappers
  // (sprint/cross-country/marathon) — never on an Explorer Challenge. Leave
  // it out.

  // OPTIONAL (default: {}). Balance knobs. Every field is optional.
  //   "work_exponent":    scoring exponent for work-scored games; leave it out.
  //   "bloom_time_scale": the living world's tempo while THIS trial runs in
  //                       its fresh arena (default 1.0). The Grey Quarry sets
  //                       12.0 so a recovery takes minutes, not an hour. It
  //                       counts ONLY in a fresh trial-arena world: the
  //                       in-world `/scenario` overlay never changes the
  //                       tempo of the player's own world
  //                       (`place_trial::effective_bloom_time_scale`).
  //   "world_pace":       "sprint", "steady" or "saga": the pace the trial's
  //                       fresh arena world is MADE with (default none: no
  //                       turn, a Hearth is only a block). Written once, by the
  //                       launch's named path (`place_trial::turn::
  //                       set_trial_world_pace`); a Creative trial gets none.
  //                       First Hearth sets "sprint".
  //   "place_steps":      Places steps per Places tick in the fresh arena
  //                       (default 1, at most 20): the turn's own tempo, the
  //                       Places twin of bloom_time_scale. First Hearth sets 12
  //                       so a fed place is a Camp in a minute or two.
  //   "blight":           true lets blight run in the fresh arena (every other
  //                       trial keeps it off). Only The Blight sets it.
  "tuning": { "bloom_time_scale": 12.0 },

  // OPTIONAL (default: null). Blocks + mobs planted next to the player's
  // spawn so the challenge is completable SOLO. `at` is a `[dx, dy, dz]`
  // offset from the player's spawn position (NOT world coordinates) —
  // built by `arena_build::build_arena`, called from
  // `GameState::apply_arena_setup` in game_loop.rs. Order: `fills`, then
  // `blocks` (so a single block can sit on a fill), then `mobs`.
  "arena": {
    "blocks": [
      { "at": [3, 0, 0], "block": "stone" }
    ],
    "mobs": [
      { "at": [3, 0, 0], "mob": "wolf", "count": 1 },  // "count" optional, default 1
      // OPTIONAL "gas" (blimp only): "full" starts the blimp with a full tank
      // (`blimp::GAS_FULL`), so the trial can fly at once without a Gas Works.
      // A new blimp has no gas and cannot climb. "full" is the one value;
      // `trials_lint` refuses any other value, or `gas` on a mob that is not a
      // blimp (at runtime both are ignored). See "Up and Away".
      { "at": [4, 0, 0], "mob": "blimp", "gas": "full" }
    ],

    // OPTIONAL (default: []). Box fills, inclusive corners, offsets from
    // spawn: a terraced 24x24 quarry is a dozen of these, not thousands of
    // `blocks` rows. Same block names as `blocks`. One fill is capped at
    // 100,000 cells (`arena_build::MAX_FILL_CELLS`; the lint checks it).
    "fills": [
      { "from": [6, -1, -12], "to": [13, -1, 11], "block": "stone" }
    ],

    // OPTIONAL (default: null). DRESSED ARENAS: level ground inside real
    // scenery. Laid FIRST, before fills, blocks and mobs. `from`/`to` are
    // `[dx, dz]` corners (inclusive). The floor is the cell under the spawn's
    // feet (dy -1): every footprint column gets `floor` there, `under` filling
    // any gap below down to solid ground, and open air for `clear` cells above
    // (higher where the ground stood higher, so nothing hangs over it). A ring
    // `blend` cells wide is graded 1:1 to the land round it (a column d out is
    // cut to floor+d or built to floor-d; a column with water on top is left
    // as a shore). Tufts and flowers stay where the ground was already level,
    // except where a mob stands. Every arena cell must be on the pad and below
    // `clear` (lint). Caps: 4,096 columns, clear 2..48, blend 0..12, and the
    // footprint plus its ring within 48 cells of the spawn (a pad further out
    // is not laid).
    "pad": { "from": [-3, -4], "to": [9, 5], "floor": "grass", "under": "dirt", "clear": 24, "blend": 4 },

    // OPTIONAL in the parser, REQUIRED for a bundled trial (the test
    // `every_trial_opens_facing_its_arena`). The start view: every seat faces
    // this `[dx, dy, dz]` offset on the fresh launch (keep it within 32). Point
    // it at the first activity with the best scenery behind it: at least half
    // the arena's blocks and creatures must be in view, nothing the arena lays
    // may stand in the player's face along it, and a night trial's lanterns
    // must be in view. Creatures are turned to face the spawn when laid. On
    // touch, `touch_focus` (an authored block) still wins.
    "look": [5, 0, 1],

    // OPTIONAL (default: []). Grey starts: the bloom level (0..1) the area
    // begins at, so a `Place` trial starts grey whatever the ground says.
    // Applied on the FRESH-WORLD launch only (never by `/scenario`). Give the
    // `Place` area and a level below its `at_least` (0.05 for a stripped place).
    "drained": [
      { "area": { "from": [6, -1, -12], "to": [29, 6, 11] }, "level": 0.05 }
    ]
  }
}
```

**Unknown-field guard (test-time, not runtime):** at RUNTIME,
`load_scenario_def` is deliberately **tolerant** — a typo'd/unknown field name
(e.g. `"displayname"` instead of `"display_name"`, or `"arena_seeed"`) is
**silently ignored**, not a parse error, and the real field just takes its
default. This tolerance is on purpose and must stay: `ScenarioDef` is also
persisted into a world's save (`WorldMeta.scenario_def`, re-parsed on load for
resumable Satori Rush) and deserialised from community-published open-stash
mods authored against other client versions — making unknown fields fatal
would break a stale save or a forward-published mod (the project's
tolerant-old-decode philosophy). A genuinely **missing required field**
(`kind` / `display_name` / `objective`, or a required nested field like
`arena.blocks[].block`) *does* still fail `load_scenario_def` loudly, as before.

**BUT for a BUNDLED trial you still get a loud failure** — the strictness lives
in `trials_lint` at test time. `every_bundled_field_is_recognised` (in
`src/test_integration/trials_lint.rs`) parses each bundled JSON both literally
and through `ScenarioDef`, then asserts every key you wrote survives the
round-trip; a dropped (typo'd) key fails the test, naming the trial and the
exact key path (e.g. `arena.mobs[0].conut`) at any depth. So: **always run
`cargo test trials_lint`** — that, not the parser, is what catches a field-name
typo in a trial you're authoring.

---

## 2. Objective shapes — and the one rule that matters most

```rust
Objective::Action { event: ChallengeEvent, count: u32 }       // "do X, N times"
Objective::Sequence { steps: Vec<Objective> }                  // ORDERED: step 0 must finish before step 1 counts
Objective::Checklist { items: Vec<Objective> }                 // UNORDERED: any order, all must finish
Objective::AnyOf { routes: Vec<Route> }                        // SEVERAL WAYS: the first route to finish wins
Objective::Place { area, measure, at_least, hold_seconds }     // BRING A PLACE BACK TO LIFE (living world) — see below
Objective::Timed { ticks: u32 }                                // built-in games only — not for Explorer Challenges
Objective::FirstSatori | Objective::FreeRoam                   // built-in games only — not for Explorer Challenges
```

**THE RULE: every leaf inside a `Sequence`, a `Checklist` or an `AnyOf` route
must be a plain `Action` (or a `Place`, below), and `AnyOf` is top level only.** Nesting a `Sequence` inside a `Sequence`, or a `Timed` inside a
`Checklist`, *parses fine* — but `ScenarioState::objective_is_complete` only
recognises `Action` leaves, so a non-`Action` leaf can **never complete** and
the trial silently stalls forever for every player who reaches it. This is
exactly what `trials_lint`'s `sequence_and_checklist_leaves_are_actions` check
catches — if you break this rule, that test fails and names the exact step
index (and, inside an `AnyOf`, the route).

**`AnyOf` — one trial, several ways.** Each route is `{ "name", "objective" }`,
where the objective is an `Action`, or a `Sequence`/`Checklist` of `Action`s
(never another `AnyOf`):

```json
"objective": { "AnyOf": { "routes": [
  { "name": "Cook and eat", "objective": { "Sequence": { "steps": [
      { "Action": { "event": "CookAtCampfire", "count": 1 } },
      { "Action": { "event": "EatFood", "count": 1 } } ] } } },
  { "name": "Roast three", "objective": { "Action": { "event": "CookAtCampfire", "count": 3 } } }
] } }
```

Every route sees every event and keeps its own progress; the first route to
finish completes the trial. The task list reads "Ways to finish:" then each route
by name with its steps, the end card says "You did it by: <route name>", and the
player's `TrialBests::ways_done` remembers each way done. **List routes
most-specific first:** when one event finishes several routes at once (a mule
birth is also "any breeding"), all count as done but the FIRST listed is the
one named. And check no route is a strict subset of an earlier-finishing one,
or the later route can never be the one that wins. `trial_task_labels` gets
one label per leaf, all routes end to end in order.

**`Place` — bring a place back to life (act two).** The objective is a
stretch of ground, not an event:

```json
"objective": { "Place": {
  "area": { "from": [6, -1, -12], "to": [29, 6, 11] },
  "measure": "Bloom",
  "at_least": 0.55,
  "hold_seconds": 20 } }
```

- `area` is two corners as `[dx, dy, dz]` offsets from the player's spawn (like
  `arena`); only x and z matter. Keep it under 64 columns a side.
- When the scenario starts, a bloom probe (`bloom::BloomField::add_probe`) is
  put over the area; it is taken off when the scenario ends. The leaf completes
  when the probe's level has stayed at or above `at_least` for `hold_seconds`
  of real time. `measure` is `"Bloom"` (the only one).
- A `Place` may stand alone, or be a leaf of a `Sequence`, a `Checklist` or an
  `AnyOf` route (in a `Sequence` it counts only when it is the current step).
- The task list shows the **stage words** after the line, never a number:
  "Grey and still" (level under 0.25), "Something's stirring" (under 0.45),
  "Waking up" (under `at_least`), "Alive" (at or above it, held). The HUD badge
  and the H panel show the same words. One task label per `Place` leaf.
- A bundled `Place` trial must bring an `arena` and start the area grey with
  `arena.drained` (lint `bundled_place_trials_start_their_area_grey`), or the
  probe would read whatever terrain it landed on and the trial could pass at
  once.
- Pace: the level eases toward its target with a 360 s time constant when
  rising (2400 s falling). Set `tuning.bloom_time_scale` (the Grey Quarry uses
  12) so a full recovery takes about 8 to 15 minutes of play. Then tune
  `at_least` against a scripted restoration (see
  `src/test_integration/grey_quarry.rs`): it must be reachable by real work
  (several tree kinds, crops, water, animals) and not by one shortcut.
- The end card draws the flower's two working petals (life and people; ideas
  and time are not built and are not drawn) from the
  probe's start and end terms, one sentence ("You brought it back mostly
  through life." / "...through people together." / "...through life and
  people together."), and Satoshi's end line (`trial_satoshi_end`, §5 (6)).
  `TrialBests::ways_done` records `"life"` and/or `"people"` for the trial,
  and the card lists the ways done once there is one.
- Terms: life is what grows (living blocks on top, kinds, crops, animals);
  people-together is players near each other, a Feast, a Commons. A solo player
  can reach `at_least` through life; the people route needs a crowd (about five
  guests at a Feast).
- The Bloom shelf's Place trials are the Grey Quarry (the gate: every other
  Bloom trial names it in `after`, `trials_unlock::next_hints_in` nudges it
  first), After the Raid (a grey village, its five villagers as Feast guests),
  The Blight (`tuning.blight`: a 380-cell wheat field that blights unless it is
  mixed, then a `HarvestCrop`) and Seed the Island (a bare island where many
  kinds count more than many of one). Their scripted plays are in
  `src/test_integration/place_trials.rs`.

**The turn (Tier 3) in a trial.** A trial can found a Place and watch it turn:
set `tuning.world_pace` (the fresh arena's world is made with that pace) and
`tuning.place_steps` (Places steps per Places tick), and listen for
`FoundPlace` and `PlaceCamp`. First Hearth is the example: `Sequence [CraftItem
hearth, FoundPlace, PlaceCamp]`, Sprint, 12 steps; the pen's three kinds of
animal, a kitchen (food in a chest near a fire) and a Feast make Food
Plentiful in a minute or two. Copy keeps the Tier 3 hard lines: the turn
belongs to the place, never a number or a rank on screen, never "safe" (say
"quiet nights" for what a Hamlet gives).

**`Checklist` fills the FIRST unfinished item that matches**, so put filtered
items before an unfiltered one (Skybox Studio lists the door and the window
before "place 30 blocks"; the other way round, the door would vanish into the
30).

JSON shape reminders (confirmed against the bundled JSON):
- A unit-variant event (no fields) serialises as a bare string: `"event": "TameMob"`.
- A struct-variant event serialises as `{"Variant": {field: value}}`:
  `"event": { "BreakBlock": { "block": null } }` (or `{"block": 5}` for a
  specific block id — but you'll almost always use a **name**, not a raw id,
  when hand-authoring; see §4).
- `Sequence`/`Checklist` wrap a `steps`/`items` array of `Action` objects — see
  `onboarding.json` (Sequence) and `explorer-funny-farm.json` (Checklist) for
  real examples.

---

## 3. The event palette

Every `ChallengeEvent` variant, what gameplay action fires it (verified fire
sites in `src/game_loop.rs`), and whether it carries a per-target filter.
"Unfiltered" means the objective can only ever say "any", never "this
specific one" — see §6 for what that implies for your arena.

| Variant | Fires when… | Filter |
|---|---|---|
| `BreakBlock { block }` | A block-break completes (survival AND creative/instant breaks — the latter fire with 0 work). | `Some(id)` = that block only; `None` = any block. |
| `PlaceBlock { block }` | A block-place commits. | `Some(id)` = that block only; `None` = any block. |
| `CraftItem { item }` | A craft completes at the `ResultSlot` click — fires the same for BOTH the 2×2 personal-inventory grid and the 3×3 crafting-table grid, so a `CraftItem` objective is satisfiable without a table. The event carries what was crafted. | `item: null` (or the bare string `"CraftItem"`, still accepted) = any craft; `"item": "<name>"` = only that output. The name is a `/give` name (`"iron_pickaxe"`, `"orange_dye"`, `"oak_planks"`, `"drafting_stamp"`) or an armour name `<material>_<slot>` (`"iron_helmet"`, `"leather_boots"`). An unknown name fails to parse (loudly in the lint), never a silent "any". |
| `CookAtCampfire` | A cooked item is taken OFF a campfire. | Unfiltered. |
| `TameMob` | A companion tame (cat/parrot/fox, `companion::tame_food`) OR a wolf bone-tame succeeds — two separate fire sites, same event. | Unfiltered — no species filter (see below). |
| `VendorSale` | A Vendor trade/barter settles (either the plan-buy path or the direct swap path). | Unfiltered. |
| `WorkshopPublish` | **Retired: never fires.** The variant is kept only so old scenario files still parse; do not author an objective on it (it can never complete). | Unfiltered. |
| `ClaimPlot` | A plot claim marker is planted. | Unfiltered. |
| `GainMaterial { material }` | A `MaterialId` (e.g. a Satori gem) enters the inventory. | `material` is a required, always-matched filter (no `None` option) — but no bundled Explorer Challenge currently uses this event; see the JSON shape below before you author the first one. |
| `KillMob` | The player lands the attributed killing blow on a mob. | Unfiltered — genuinely ANY mob death counts (this is intentional, not a gap). |
| `EatFood` | The player successfully eats a held food item (hunger/health gate applies — eating while full is a no-op, no event). | Unfiltered. |
| `HarvestCrop` | A block break happens on a crop block (`growth::is_crop`) — fires *in addition to* `BreakBlock` on that same break. | Unfiltered. |
| `SmeltItem` | A finished smelt is taken from a furnace's OUTPUT slot. | Unfiltered. |
| `CatchFish` | A fishing line successfully lands a catch. | Unfiltered. |
| `RideEntity` | The player mounts a rideable mob (`mob::is_rideable`) OR a minecart. | Unfiltered — species not distinguished (cart vs. horse vs. Nostrich all fire the same event). |
| `PowerDevice` | An electric lamp transitions to lit. | Unfiltered. |
| `UsePiston` | A piston (regular or sticky) actually moves a block this tick. | Unfiltered. |
| `Detonate` | A blasting keg's fuse reaches 0 and it explodes. | Unfiltered. |
| `UseBucket` | A bucket is filled OR emptied (BOTH ends fire — a "fill then empty" objective needs 2 counted). | Unfiltered. |
| `ShearOrMilk` | A sheep is sheared OR a cow is milked (both fire the same event). | Unfiltered — species not distinguished. |
| `BreedAnimals { offspring }` | Two adults pair and produce a baby. | `Some(kind)` = only when the baby is that species (e.g. `Mule` — the one cross-species hybrid, Horse×Donkey); `None` = any offspring. This is the ONE mob event with a real filter. |
| `SourceTurned { kind }` | A self-driving power source goes idle→**turning**: a Water Wheel catching a current, a Wind Turbine catching the wind. Fires ONCE per transition (never while it keeps turning, never when it stops). Distinct from `PowerDevice`, which is the far end of the circuit. | `kind` is a required `TurningSource` filter — `"WaterWheel"` or `"Windmill"` (the Wind Turbine keeps its old JSON name; `"WindTurbine"` also works), no "any" option (the two are different lessons). |
| `CompleteBuildGuide` | A laid build-along guide finishes — every cell of the plan verifies `Correct`. | Unfiltered (no per-plan filter). |
| `SaveSkin` | A painted avatar skin is pinned in the Workshop: saved to the wardrobe **and** worn. | Unfiltered. |
| `SpawnRig` | A rig authored in Rig Studio is spawned into the world. | Unfiltered. |
| `PlaceWentGrey` | A place in the player's own world went grey (living-world bloom, spec §1.7). Once per session; never inside a trial arena. | Unfiltered. |
| `HoldFeast` | A Feast Table was used with guests near and became a Feast Marker (living-world spec §3). The local holder only; a joiner fires no trial events. Needs a second player or a village near the table. | Unfiltered. |
| `ClaimCommons` | A Commons Stone was placed (living-world spec §4). The local player only. | Unfiltered. |
| `FoundPlace` | A local seat's Hearth founded a new Place (Tier 3 §3.1 step 3): fired from the placement arm after the founding stands. A restored Place, a village's hearth and a joiner's Hearth fire nothing. Needs a world with a pace: set `tuning.world_pace`. | Unfiltered. |
| `PlaceCamp` | A Place in the trial's world became a Camp (its Food rung Plentiful). The place's fact, never a person's. Fired once per run, only while a trial runs, from `src/place_trial/turn.rs`. Set `tuning.place_steps` so it is minutes away. | Unfiltered. |
| `PlanBuilt` | A Plan's auto-build ("Build it automatically") finished. Fired from the machine phase's drain (`machine_client.rs`), so a standalone game and a lending host fire it; a dedicated server and a joined seat do not. A Great Work's stage is not a Plan build. Build-along is `CompleteBuildGuide`, not this. | Unfiltered. |
| `WorksOutput { kind }` | A Works machine committed a beat's item into its chest: `"Sawmill"` (planks from a felled tree), `"StoneMill"` (one cobblestone), `"Bloomery"` (one iron ingot). Same drain as `PlanBuilt`. A beat that commits nothing (no grove, no room, no fuel) fires nothing. | `kind` is a required `WorksMachine` filter, no "any" option. |
| `StandOn { block }` | A local seat comes to be **over** a block of that kind: the block is in its feet cell or one or two cells below. A seated seat is judged at its mount, so a rider on a horse, a blimp resting on a pad and a cart on the rail above the marker all count. Fires once on **arrival**, never every tick while the seat stays; leaving and coming back is a second arrival, and a leaf that opens while a seat is already there counts it. Looked for only while the trial has an open `StandOn` leaf (fired from `src/scenario/stand_on.rs`). | **Required**: `"block": <id>` (an unnamed one is never looked for; the lint refuses it). The arena must lay that block (`blocks` or `fills`). Never an unlock `on` event (lint). Every bundled trial marks its goal with amethyst (73), "the purple block". |
| `GrappleHook` | A local seat's grappling hook takes: its rope goes from none to some on a fire (a fire while roped hooks anew and counts too). A missed shot fires nothing. | Unfiltered. The kit must hold a `grappling_hook` (lint); provisioning puts a kit's hook in the **off-hand** when that hand is free, so G works at once. |

**`StandOn` JSON encoding** (the block is a numeric id, as for `PlaceBlock`):
```json
{ "Action": { "event": { "StandOn": { "block": 73 } }, "count": 1 } }
```
Put the marked spot in the arena and say where it is in the steps ("the purple
block on the island"). It pairs with a step before it: `Sequence [RideEntity,
StandOn]` is "ride there", `Sequence [PlaceBlock x10, StandOn]` is "build your
way there". For a riding trial add `"mounted"` so the seat has to arrive
riding, not walk the last bit after getting off: `"Steed"` (a horse, donkey,
mule or Nostrich), `"Cart"` or `"Blimp"`, e.g.
`{ "StandOn": { "block": 73, "mounted": "Cart" } }`. The lint checks the trial
gives that mount (the mob in `arena.mobs`, a cart in the kit).
`GrappleHook` is a bare string like `RideEntity`:
`{ "Action": { "event": "GrappleHook", "count": 1 } }`.

**`SourceTurned` JSON encoding:**
```json
"event": { "SourceTurned": { "kind": "Windmill" } }
```

**Arena-shaped gotcha for the two turning sources:** a wind turbine needs
`weather_lock: "storm"` (or real altitude) if the trial is to be reliably
completable: a clear day at sea level is intermittent by design (see Power
Plant, `explorer-generator.json`). On a flat world (floor at y 79) a turbine
at ground level turns most of the time even on a clear day, so a "low stalls"
lesson needs shelter, not weather: Catch the Wind (`explorer-wind-turbine.json`)
roofs the ground with leaves (anything solid in the eight cells above the
blades stops it) and a turbine set on top of them, at y 88, always starts on a
clear day (0.10 lowest breeze + 0.26 for height >= 0.35).

**`WorksOutput` JSON encoding:**
```json
"event": { "WorksOutput": { "kind": "StoneMill" } }
```
A Works machine needs its whole set-up in the arena or the kit, or the trial
cannot end: power (a lever beside it), its chest (a Sawmill's and a
Bloomery's below it, a Stone Mill's above it), and for a Sawmill a grove of
four trees or saplings of one kind within six blocks, for a Stone Mill natural
stone under it, for a Bloomery a Stone Mill within 16 blocks and fuel in a
chest above it. A right-click on a chest opens it, so a block cannot be put
on top of one: lay the chest sunk in the ground under a `hopper` and let the
player set the machine on the hopper (The Mill Yard, The Bloomery). An arena
lays power blocks (a lamp, a lever, a mill) with their device and a Works
block with its record, so an arena lamp lights.

**`GainMaterial` JSON encoding (untested by any bundled trial — verified against
the enum, not copied from a real JSON):** `MaterialId` (`src/item.rs`) is a
plain unit-variant enum (`Stick`, `Coal`, `Diamond`, `Satori`, …), so it
serialises as a bare string — same pattern as `BreedAnimals { offspring }`'s
`MobType` filter. The full event is:
```json
"event": { "GainMaterial": { "material": "Satori" } }
```
(swap `"Satori"` for any other `MaterialId` variant name, e.g. `"Coal"`,
`"Diamond"`). There is no `None`/any-material option — `GainMaterial` always
names one specific material.

**Species-gated events — the trap the lint fixes:** `TameMob`, `ShearOrMilk`,
and `RideEntity` are unfiltered in the enum, but in REAL gameplay only certain
species can ever fire them:
- `TameMob` fires only for a companion species (cat/parrot/fox — whichever has
  `companion::tame_food`) or the Wolf.
- `ShearOrMilk` fires only for Sheep (shear) or Cow (milk).
- `RideEntity` fires only for `mob::is_rideable` species: Horse, Donkey, Mule,
  Nostrich (or the kit-provided cart).
- `KillMob` really is any mob — no species restriction.

If your arena's `arena.mobs` doesn't include a mob of the RIGHT species for
these three events, the trial is **unwinnable** and `trials_lint`'s
`arena_provides_objective_targets` check will fail, naming the trial and the
species it needs. This is exactly the bug class the harness exists to catch
(a `TameMob` objective over a cow-only arena used to pass silently before the
lint existed).

**Unfiltered-over-multiple-species is a DIFFERENT, separate check:** even
with the right species present, if your arena stocks **more than one
distinct species** for `KillMob`/`TameMob`/`ShearOrMilk`/`RideEntity`, the
lint's `unfiltered_event_trials_are_intentional` check demands you
consciously acknowledge "any of these is fine" by adding an entry to the
`UNFILTERED_EVENT_INTENTIONAL` allowlist in
`src/test_integration/trials_lint.rs` (with a one-line reason). If your
arena only ever stocks ONE species for these events (the normal case), you
need no allowlist entry at all.

---

## 4. Valid names — only use names that resolve

Everything you type as a name in a trial's JSON gets resolved through a real
registry at parse/apply time. An unresolvable name doesn't error loudly by
itself in every path — it's `trials_lint`'s
`every_challenge_kit_and_arena_name_resolves`-style test (in `scenario.rs`)
that catches it, so **only use names from these sources**:

- **`kit[].name`, `arena.blocks[].block` and `arena.fills[].block`** — resolved via
  `commands::builtins::give::resolve_item` in
  `src/commands/builtins/give.rs`. This is the exact `/give <name>` vocabulary
  (hyphens accepted, normalised to underscore). It covers placeable blocks,
  tools (`<material>_<tool>`, e.g. `stone_pickaxe`, `wooden_sword`,
  `iron_hoe`), single-tier tools (`bow`, `flint_and_steel`), and materials
  (`stick`, `bone`, `raw_fish`, `wheat_seeds`, `coal`, …). If the name you
  want doesn't exist yet, add an alias to `block_by_name` / `tool_by_name` /
  `material_by_name` in that file — this is the "conditional /give alias"
  step, only needed for a genuinely new item, never for an existing one.
  Saplings (`oak_sapling`, `birch_sapling`, `spruce_sapling`, and the other
  species) and `lead` resolve since the Grey Quarry (a fence is `oak_fence_post`,
  a gate `oak_fence_gate`; a bare `gate` is the Electricity logic gate, which
  Raiders at the Gate and Saddle Up laid by mistake until the art pass).
- **`arena.mobs[].mob`** — resolved via `mob::MobType::from_name` in
  `src/mob.rs`. Valid snake_case ids (verified, ~30 total): `cow`, `chicken`,
  `pig`, `sheep`, `villager`, `peddler`, `wolf`, `horse`, `rabbit`, `goat`,
  `bee`, `squid`, `nostrich`, `bear`, `hyena`, `brigand`, `marauder`,
  `berserker`, `knight`, `fish`, `shark`, `glow_squid` (or `glowsquid`),
  `fox`, `polar_bear` (or `polarbear`), `reindeer`, `cat`, `parrot`,
  `donkey`, `mule`, `crab`.
- **`trial_recipe_hints(token)` entries** (only if you add one — see §5 step
  6b) — must resolve via `resolve_item` AND have a real recipe card, checked
  via `crafting_catalogue::recipe_index_for_output`. Only add a hint for
  something the player actually crafts as part of the objective; it just
  auto-pins the recipe in the inventory UI, it isn't required.

If any of these names typo or don't exist, the relevant test fails naming the
challenge, the field, and the bad name — fix the spelling or (for a genuinely
new item) add the alias.

---

## 5. The places to touch — in order, with failure modes

Adding one new trial with token `<token>` (kebab-case, e.g. `"torch-relay"`)
touches these files. Do them in this order.

### (1) The JSON file — REQUIRED
**File:** `game/engine/assets/scenarios/explorer-<token>.json`
Author the full `ScenarioDef` per §1. Set `card_art` (the gallery card's diorama:
3-8 blocks that tell the trial at a glance; the island's doorway builds it).
Then add the card's picture to `game/engine/assets/trials/card_scenes.json` under
the token: its blocks, its subject and any animal (`"mob"`), item (`"item"`) or
mark it needs (Spec 05 "Card pictures"). `trials_diorama::scenes::tests` fails,
naming the token, until the scene is there, resolves and shows its subject large
enough. **Failure mode if skipped/wrong:** the
file doesn't exist → step (2)'s `include_bytes!` is a **compile error**
(missing file). If the JSON is malformed or missing a required field, every
test that parses bundled defs panics with a clear serde error naming the file.

### (2) `EXPLORER_CHALLENGES` — REQUIRED
**File:** `game/engine/src/scenario.rs`, the `EXPLORER_CHALLENGES` const
(currently 38 entries, unordered — just append a line).
**Add:** `("<token>", include_bytes!("../assets/scenarios/explorer-<token>.json")),`
**Failure mode if skipped:** the trial is **completely inert** — it doesn't
show up in `challenge_listing()`, `/scenario <token>` doesn't resolve it,
`named_builtin_def` returns `None` for it, no test even looks at it. No error,
no crash — it just silently doesn't exist. (This is also exactly why the
`_skeleton.example.json` template shipped alongside this guide is safe to
leave in the repo unregistered — it's inert until you add this line.)

### (3) `TRIAL_ORDER` — REQUIRED
**File:** `game/engine/src/trials.rs`, the `TRIAL_ORDER` const.
**Add:** `(TrialType::<Make|Tend|Brave|Tech|Bloom|Race>, TrialRef::Challenge("<token>")),`
AFTER the front shelf (the first `FRONT_SHELF_LEN` = 10 entries are the
day-one shelf and stay exactly as they are), in its shelf's group (Make, Tend,
Tech, Brave, Bloom), after the trials its `unlock` names. A new trial is never on the
front shelf: give it an `unlock` (§1) or
`the_front_shelf_is_the_first_ten_and_the_rest_unlock` fails. Pick the `TrialType` that best matches the trial's flavour (see the
existing entries for examples: `Make` = building/crafting/production, `Tend`
= animals/farming/trade, `Brave` = combat/danger, `Tech` = electricity/
logic/mechanisms, `Bloom` = act two: bring a place back to life (the Bloom
shelf, 🌸 soft pink, after Brave in the gallery; on the Trials island its
trials stand in the Tend wedge), `Race` = movement). The Trials island's clock
corner, where the races and every `Race` trial stand, holds four doorways and
does not grow; a fifth fails `trials_lint::every_clock_trial_has_a_doorway_on_the_island`,
which names the fix (another shelf, or a second ring in `trials_island_layout.rs`).
**Failure mode if skipped:** the test `trial_order_covers_every_trial_once`
(in `trials.rs`) **fails** with `"every Challenge must appear in TRIAL_ORDER"`
— your trial exists (from step 2) but never appears in the in-game Trials
lobby list.

### (4) `trial_task_labels` — REQUIRED (or the trial reads with generic wording)
**File:** `game/engine/src/scenario.rs`, the `trial_task_labels` function.
**Add:** `"<token>" => &["<one label per objective leaf, in order>"],`
The **number of labels must exactly match the number of objective leaves**
(1 for a plain `Action`, N for a Sequence/Checklist with N steps).
**Failure mode if wrong count:** `authored_task_labels_align_with_objective_steps`
(test, in `scenario.rs`) **fails**, naming the token and both counts.
**Failure mode if omitted entirely:** no failure — `trial_task_labels`
returns `&[]` for an unknown token and the UI falls back to generic
auto-derived wording (e.g. "Break 20 blocks") instead of your specific
phrasing ("Chop down the oak tree"). Not a bug, just worse UX — always add
this.

### (5) `challenge_help` — REQUIRED
**File:** `game/engine/src/scenario.rs`, the `challenge_help` function.
**Add:** `"<token>" => ("<one-line tagline>", "<detailed how-to>"),`
**Failure mode if omitted:** `every_bundled_challenge_has_authored_help` (and
`challenge_help_resolves_by_display_name`) **fail**, asserting the tagline/
how-to are non-empty for every entry in `challenge_listing()`.

### (6) `trial_satoshi` — REQUIRED
**File:** `game/engine/src/scenario.rs`, the `trial_satoshi` function.
**Add:** `"<token>" => ("<Satoshi's intro line>", "<Satoshi's hint line>"),`
**Failure mode if omitted:** `every_trial_has_satoshi_voice` (test) **fails**
— every bundled challenge token needs a non-empty intro + hint.
Keep the tagline and objective labels usable with any input. If the spoken
lines give controls, add a pair under the same token in
`game/engine/src/scenario/touch.rs`. Name the buttons shown by
`touch_input.rs` without assuming a side of the screen. If an editor needs a
keyboard, say so on the card and in Steps. An input-independent story can
share its existing lines. The `scenario::touch::tests` checks cover the
gallery, the in-game lookup and the task list.

A `Place` trial also gets an end line under its flower: add the token to
`trial_satoshi_end` (same file). It is optional for other trials.
**COMPLIANCE (checked by this same surface, and by `trials_lint`):** never
use money/earning words in this text (or anywhere else authored) — see §7.

### (7) `unlock` — REQUIRED for every new trial
In the JSON (§1): `on` events and/or `after` tokens plus a `hint`. Pick what
the trial builds on: the trial that teaches its skill (`after`), or the first
time the player does the thing in their own world (`on`). **Failure modes:**
no `unlock` fails the front-shelf test above; an unknown token, an empty hint
or an unreachable chain fails `every_unlock_is_reachable_from_the_front_shelf`.

### Conditional extras (only when they genuinely apply)
- **(6b) `trial_recipe_hints`** (`scenario.rs`) — only if your objective
  involves crafting something specific and you want its recipe auto-pinned in
  the inventory UI. Optional; `&[]` (the default, via the `_ => &[]` arm) is
  fine and most trials use it.
- **A `/give` alias** in `src/commands/builtins/give.rs` — only if a kit item
  or arena block/mob name you need doesn't already resolve (see §4). Adding
  one is additive and safe; don't rename or remove an existing alias (other
  trials/tests may depend on it).
- **A new `ChallengeEvent` variant** (`scenario.rs`'s enum + its `matches`
  method + `event_task_label`'s match + a real `fire_challenge`/`on_event`
  call site in `game_loop.rs` at the actual gameplay action, or for a machine
  outcome a `MachineFact` drained in `machine_client.rs`) — only if no
  existing event (see §3's full palette) fits what you want to track. This is
  rare; check the palette twice before doing this. If you do add one, you
  MUST also teach `trials_lint`'s `event_variant_name` exhaustive match (in
  `src/test_integration/trials_lint.rs`) about it — it's written as an
  exhaustive match specifically so a missed variant is a **compile error**,
  forcing you to update the lint alongside the enum.

---

## 6. Reachability — the arena must actually supply what the objective needs

If your objective names a concrete arena resource (a mob-count event, or a
block-count event with a specific block filter, or `HarvestCrop`, or
`BreedAnimals`), `trials_lint`'s `arena_provides_objective_targets` check
verifies your `arena` actually supplies enough of it — see §3's species-gating
note. If it doesn't, you get a clear failure naming the trial, the event, and
the shortfall.

**Block filters:** for `PlaceBlock { block: Some(id) }` the check counts the
matching `arena.blocks` entries AND the kit's stacks of that block (a block to
place comes from the player's hands). For `BreakBlock { block: Some(id) }` it
counts `arena.blocks` only (a block to break must be standing there). A block
obtained some other way (crafted, like First Workbench's crafting table) needs
a `REACHABILITY_MANUALLY_VERIFIED` entry as described below.

**If a trial's completion genuinely can't come from a statically-countable
arena resource** — e.g. a block that's *formed* by a world reaction (lava +
water → obsidian) rather than authored directly, or a kit-provided cart
rather than an arena mob — the check can't see that, and you must add an
entry to `const REACHABILITY_MANUALLY_VERIFIED` in
`src/test_integration/trials_lint.rs`: `("<token>", "<one-line reason>"),`.
**Keep this list minimal** — there's a companion test
(`reachability_allowlist_entries_are_actually_needed`) that fails if you add
an entry for a trial that would actually pass the static check anyway (i.e.
you don't need the bypass). Only reach for this when the static rule
genuinely can't express your trial's reachability — most trials never need it
(only 4 of the 37 current ones do: obsidian, rail-rider, craft, harvest).

---

## 7. Compliance — no money/earning words, anywhere

**Never** use money/earning framing in any authored text: `display_name`,
task labels, kit item names, `challenge_help`, or `trial_satoshi`. This is a
regulatory red line (see the project's `CLAUDE.md` "Regulatory Red Lines"),
not a style preference. `trials_lint`'s `compliance_banlist_covers_all_text_surfaces`
check (plus the pre-existing `trial_text_has_no_money_or_earning_words` test)
scans every one of those surfaces for whole-word matches against:

```
sats, bitcoin, btc, earn, earning, earned, payout, payouts, wallet, money,
cash, cashback, prize, prizes, sell, buy, lightning, wages, salary
```

**Use instead:** "trade", "barter", "swap" (a Vendor trial is a fair barter,
never a sale). "Trade your spare stone with the vendor" is fine; "Sell your
spare stone to the vendor" is not.

---

## 7b. Dressed arenas: a trial in real scenery

Outdoor trials (farming, fishing, riding, taming, fighting, the camp) stand on
a natural world, not flat grass: a pinned `arena_seed` on the current
generator, an `arena.pad` and an `arena.look`. Keep `"world_type": "flat"`
where scenery adds nothing or gets in the way (the lab, power, piston, mill
and turbine trials, and anything built in Creative).

1. Write the arena as usual, then a pad that covers every cell it writes with
   a margin of 2 (always including the spawn, `[0, 0]`), and a `look` at the
   arena's middle.
2. Find a seed: `SCAN_SEEDS=400 SCAN_TRIALS=<token> cargo test --lib --
   --ignored --nocapture arena_seed_scan` ranks seeds whose spawn is nearly
   level, dry and clear of trees and buildings under the pad, with water,
   trees or hills in a cone round the look and no cliff close in front.
3. Prove it: `cargo test --lib dressed_arenas` builds every dressed arena on
   its pinned seed with no GPU and checks the pad is level and open to the sky,
   every arena block has a floor, every mob stands in air on solid ground, and
   the start view is not bare or all sea.
4. Look at it: `TRIAL_SHOTS=<token> cargo test --lib -- --ignored
   --test-threads=1 --nocapture game_harness_trial_start_views` launches the
   trial through the real Play and saves its first view (it also checks the
   real launch built where the proof did). If the view is empty or faces a
   wall, change the seed or the `look`.

---

## 8. Finish: run the checks

After authoring, run (from `game/engine/`):

```bash
CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=<your build dir> cargo test --lib trials_lint
CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=<your build dir> cargo test --lib scenario
CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=<your build dir> cargo test --lib trials
```

**ALL of these must be green** before the trial is correct. Every failure
message is written to tell you exactly what's wrong and where — read it, it
names your trial's token, the field, and the fix. Don't hand-wave past a
failure; each one maps to a real way the trial would ship broken or
un-completable. Finish with a full `cargo test --lib` (or
`./check.sh`) before considering the trial done — the whole suite must stay
green, not just the trial-specific tests.

---

## 9. Worked example — adding "Sandcastle" end to end

A minimal trial: place 10 blocks of sand. Deliberately simple — a single
unfiltered `Action` objective needs no arena at all (no species-gating, no
reachability allowlist, no unfiltered-mob allowlist).

**(1) `game/engine/assets/scenarios/explorer-sandcastle.json`:**
```json
{
  "kind": "Challenge",
  "display_name": "Sandcastle — pile up ten blocks of sand into your own castle on the beach",
  "card_art": [
    { "block": "sand", "at": [0, 0, 0] },
    { "block": "sand", "at": [1, 0, 0] },
    { "block": "sand", "at": [0, 1, 0] }
  ],
  "unlock": {
    "after": ["build"],
    "hint": "Something about a day at the beach\u2026"
  },
  "kit": [
    { "name": "sand", "count": 10 }
  ],
  "objective": {
    "Action": {
      "event": { "PlaceBlock": { "block": null } },
      "count": 10
    }
  },
  "game_mode": "creative",
  "time_lock": "day",
  "mobs_enabled": false
}
```

**(2) `scenario.rs`, `EXPLORER_CHALLENGES`** — append:
```rust
("sandcastle", include_bytes!("../assets/scenarios/explorer-sandcastle.json")),
```

**(3) `trials.rs`, `TRIAL_ORDER`** — add in the Make group after the front
shelf (e.g. next to `"bouncer"`, another trial that appears after `"build"`):
```rust
(TrialType::Make, TrialRef::Challenge("sandcastle")),
```

**(4) `scenario.rs`, `trial_task_labels`** — one label (one leaf, a plain `Action`):
```rust
"sandcastle" => &["Place 10 blocks of sand to build your castle"],
```

**(5) `scenario.rs`, `challenge_help`:**
```rust
"sandcastle" => (
    "Pile up ten blocks of sand into your very own beach castle.",
    "You've got a stack of sand. RIGHT-CLICK to place it down, block by \
     block, wherever you like on the beach. Stack it up, spread it out — \
     any shape counts. Place 10 blocks in all to finish your castle.",
),
```

**(6) `scenario.rs`, `trial_satoshi`:**
```rust
"sandcastle" => (
    "Nothing beats an afternoon on the beach with a pile of sand and no plan \
     at all. Stack it however you like — there's no wrong castle.",
    "Just keep placing sand — ten blocks down and your castle's done, in \
     whatever shape you fancy.",
),
```

No conditional steps needed: `sand` already resolves via `/give`, `PlaceBlock`
already exists as an event, and no recipe hint applies (nothing is crafted).

Then run the checks in §8. If every one is green, "Sandcastle" is a
correctly-wired trial.

---

## The skeleton

`game/engine/assets/scenarios/_skeleton.example.json` is a minimal, valid,
**unregistered** `ScenarioDef` — copy it as the starting point for your
`explorer-<token>.json`, then fill in `display_name`/`kit`/`objective`/`arena`
for your trial. It is deliberately **not** listed in `EXPLORER_CHALLENGES`, so
it's inert: nothing loads it, no test scans it, `/scenario` can't launch it.
It only becomes live once you copy-and-rename it and complete step (2) above.
