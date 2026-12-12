# Living World, Tier 3: the turn (from scarcity to plenty, place by place)

Status: BUILD SPEC, 2026-11-15. Written from the owner's design conversation of 2026-11-15. S1 (the turn) and S2 (standing)
are built on journey-spec, not yet shipped; the rest is not built. Every
rule is tagged in §0 as owner-decided, delegated or proposed; a proposal is the spec's default until the owner
changes it, and nobody should stop to ask before building it. Reworked later the same day after an independent
readiness review of slices S0 to S4: integer Place state, active places, no-drop provenance, a private Hearth view,
durable standing, the protection table and safe death are written into the sections below. Reworked again after a
second review: a saved scan order, Place incarnations and per-connection delivery numbers, provenance kept through
transformations, one fire guard, and machines that work in every world. Updated on 2026-11-16 with the owner's
decisions of that day (§0): hand-lit kegs and fire by people of a place (§7.5), and the calls delegated to this spec.
Open Plans (the companion spec B §2) is built for local seats as S6a (2026-11-25): the world keeps a washed copy of the Plan
behind every plaque, and a local seat may take a copy for one Blueprint Paper, free in Creative and where Wood is free. Its
limits are the "Open Plans (S6a)" entries of §15.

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
- **J13 [O]. Welcome, but never block.** People of a place can speed a newcomer's standing; they cannot stop it:
  a cell of a guest's deed that another player clears by hand (or with a keg or flame they lit by hand) before the
  day mark still counts for the guest, once (§7.2).
  Accepted as a starting point to be judged in play. Known limits, which are not people of the place: a server
  restart discards the unearned part of Built and Tended (§7.2), an operator may set `standing_deeds` high (§7.2), and
  a player with no verified key never reaches standing (§7.1). §7.3.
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
  limits to lift, and the other three are authored spaces. The owner's decision on existing worlds (§2.4) covers
  only worlds that already exist; that a world made Creative or flat never turns, whatever the pace, is this
  spec's own call, put to the owner. §2.3.
- **J24 [O]. One sentence for what a guest may break, used word for word wherever the rule is stated.** "Inside a
  place, in Survival, a guest may place blocks but may not break, harvest, blast or burn a block another player
  placed; people of the place may." Confirmed by the owner, 2026-11-16. §7.5.
- **J25 [O]. What the game keeps to judge a deed.** The game keeps, on the host's machine only, the working figures
  it needs to judge a deed (a day's net gift, which kinds are earned, the cells seen this run); they are never shown
  to anyone, never sent to any client, dropped on export and when a row expires, and are not a score. Decision E
  allows no per-person number; these are numbers kept about a person that nobody sees, accepted by the owner
  (owner, 2026-11-16). §7.2, §12.
- **J26 [O]. Play on the local network** is off by default on a machine that has an admin, as its own line the admin
  turns on (`LanPlay`); a machine with no admin is unchanged (owner, 2026-11-16). The rule is in the safeguarding
  spec, B §7.5 (B29). A player with no verified key exists only on the local network and on local split-screen
  seats. A guest-open server can be reached only on the local network, or by a signed-in player whose
  contact operates it (B §7.5). §7.1.

### Existing rules this tier changes
Each of these changes something that is built today. The owner decided E1, E2, E3, E5's blasts and fire, and E8 on
2026-11-16, and the same day delegated E4 to E13 otherwise to this spec; E14, added after that, is this spec's own
[P]. The plan's owner-call list points here.

- **E1 [O].** Pistons and falling blocks keep a block's author and free provenance, revising Tier 2's "a block that
  moves lands anonymous" (§7.5, §12). Confirmed by the owner, 2026-11-16.
- **E2 [O].** Inside a place, in Survival, a blast clears a player-built block only when a person of that place lit
  the keg by hand (or the blast was set off by such a keg, §7.5); every other blast spares player-built blocks there:
  a guest's keg, a keg set off by power, fire or a dispenser, and anything with no identified lighter. The keg that
  goes off is always used up (§7.5). Owner, 2026-11-16.
- **E3 [O].** Fire spares player-built flammable blocks inside a place, except the one block a person of that place
  sets alight by hand: spread never takes them, dispensers, lava and lightning never light them, a guest's strike on
  one is refused, and a joiner's `FIRE` edit over one is refused with `EditRefusal::Protected`, whose built meaning
  is bedrock (§7.5). Owner, 2026-11-16.
- **E4 [D].** The Commons break rule, built for a Commons Stone's footprint, applies place-wide to guests; a guest can
  no longer harvest another player's crops (§7.5). Delegated to this spec by the owner, 2026-11-16.
- **E5 [O for blasts and fire, D for pistons].** The Hearth and every Works block are blast-proof, never moved by a
  piston and not flammable, everywhere, for everyone, in pace-0 worlds too (§3.1, §5). Owner, 2026-11-16 (blasts and
  fire); delegated to this spec by the owner, 2026-11-16 (pistons).
- **E6 [D].** `growth::advance_saplings` clears the placed bit, author and provenance on the cells it writes (§5.2).
  Delegated to this spec by the owner, 2026-11-16.
- **E7 [D].** `apply_edit_world` stops calling `set_placed` and `record_author` for a tap, till, salt or grow judged
  legal, changing who counts as the author of a joiner's tilled or tapped block (§6.2). Delegated to this spec by the
  owner, 2026-11-16.
- **E8 [O].** A death inside a safe place keeps the inventory, makes no grave and respawns at the place's Hearth, not
  the bed, with a 200-tick anti-loop (§6.3). Confirmed by the owner, 2026-11-16.
- **E9 [D].** In a safe place night spawns stop, hostiles lose their targets, contact damage stops and no raid is
  rolled or one warned is called off, changing Tier 2's raid system (§6.3). Delegated to this spec by the owner,
  2026-11-16.
- **E10 [D].** A Plan stamp skips cells already standing and authored unless the build's starter is the author or a
  member, and a Works cell of a Plan is placed only if its placement rule holds (§7.5). Delegated to this spec by the
  owner, 2026-11-16.
- **E11 [D].** Each Commons Shelf's day baseline (`shelf::DayMark`, runtime only in Tier 2) is now saved (§11.1,
  §11.2). Delegated to this spec by the owner, 2026-11-16.
- **E12 [D].** Crews place 4 cells a beat (built: 2) for members in a Village-stage place (§8). Delegated to this
  spec by the owner, 2026-11-16.
- **E13 [D].** Blueprint Paper is free to a player taking a copy of a Plan in a place where Wood is free (B §2).
  Delegated to this spec by the owner, 2026-11-16. Built in S6a (2026-11-25) as `places::copy_is_free`: free in a Creative
  world, and where Wood is free at the plaque's own cell; Stone or Iron being free does not make a copy free.
- **E14 [P].** Flint and steel and the Magnesium Firestarter light a Blasting Keg and set a flammable block alight
  by hand, as Spec 05 and the player guide already say. The arms that do it are unreachable as built (§7.5), and E2
  and E3 need them. The flame is set on the struck block itself, not on the cell in front of it, and a joiner's
  strike is a request the authority runs (§7.5).

## 1. Words

- **Place**: the land a Hearth claims (§3). The thing that turns.
- **Material**: one rung of the ladder: Food, Wood, Stone, Iron, Air (§4.1).
- **Scarce / Turning / Plentiful**: the three states of a material in a place.
- **Stage**: a place's name for how far it has come: Wild, Camp, Hamlet, Village, Town (§4.6).
- **Life**: the authority's measure of how alive a place is (§3.4). It is the Tier 1 and 2 bloom formula, run by the
  authority over the place.
- **Tide**: the world-wide drift towards plenty (§4.4).
- **Of this place / guest**: a player's standing in one place (§7). "Guest" in these specs means only that: a person
  not of the place. The other two uses are always written in full: a "guest sign-in" (a player with no verified
  key, §7.1) and B §7.6's "guest on a shared machine".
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
    block, from `--pace sprint|steady|saga` or `AXENSTAX_PACE`; Steady when neither is given, and none for a
    Creative or flat world, §2.3); a fresh Keep world (`keep_world.rs`, its `is_new`
    block: `AXENSTAX_PACE` if set, else Steady [P]). The Workshop and trial arenas leave it 0 (§2.3);
  - **copies**: `save::fork_world` copies the source's value into the struct it builds; archive unpack, the
    handover import and the handover retained copy carry it inside the metadata they copy;
  - **reading**: deserialising `world_meta.json` (serde default 0) and, after a torn metadata file,
    `save::recovered_meta`, which takes it from the Places carrier (`SavedPlaces.pace`, §11.2), as it already takes
    the generator version from `world.dat`;
  - **replication**: a joined client's `WorldRules::apply_to_meta` (called from `remote_client.rs`, `to_meta`)
    writes the server's value into its local copy of the metadata. A joined client decides nothing with it; it
    only predicts (§11.3).
- A first test walks the command registry and fails if any command name or alias is `pace`. A second,
  `only_the_named_paths_write_the_pace`, reads the engine source the way `tick_determinism_lint` does (production
  code only: `#[cfg(test)]` items skipped and `//` comments stripped; every `.rs` file under `src/`, walked
  recursively). It fails on any line that assigns a pace (`.pace =`, not `==`) or initialises a `pace:` field (a
  declaration, `pace: u8`, is not an initialisation), unless that line is on its allowlist: entries of file and exact
  line text, each with a comment saying why, and an entry that no longer matches exactly the lines it names fails,
  as `ALLOWED` does there (an entry names one line, or a stated count where identical lines must be listed: the
  web lobby's three display-only list entries). The allowlist holds the write paths above
  (the create dialog, the two `is_new` blocks, `fork_world`, `recovered_meta`, `apply_to_meta`) and the carriers that
  must copy the value without deciding it: `WorldMeta::new` and `WorldMeta::from_folder` (a world with no meta file),
  the web lobby's display-only list entries, `WorldRules::default` (its explicit 0, below),
  `WorldRules::from_meta` (the wire record), `GameServer::world_rules` (the same record built from the live
  world), `World::new` (0 until `apply_meta_rules`) and `World::apply_meta_rules` (the simulation's copy). The
  save capture that builds `SavedPlaces` reads `World::pace` and writes no `pace:` line of its own
  (`Places::to_saved(world_pace)`), so it needs no entry. Test code (`#[cfg(test)]` items, the module files they
  declare such as `tests.rs`, and `test_integration/`) is not scanned. A
  `pace` that is not the world's (a local in `places/`) is named otherwise, so the lint never needs an exception for
  it.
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

Pace 0 switches off the turn, never the machines. The Works blocks of §5 are ordinary machines in every world: a
Sawmill or Stone Mill can be crafted and placed in a pace-0, flat or Creative world, runs on power, puts out real
items and keeps its record across a save (§11.2); it simply counts towards no place.

### 2.4 Existing worlds (owner, 2026-11-15)
**No migration.** Nobody is relying on the worlds that exist today, so nothing is carried over and there is no
"start the turn" offer. A world saved before this tier still loads and plays as it did, with `pace = 0`: no
Places, no turn, and its generated villages stay ordinary villages. The turn exists only in worlds created from
this tier on. Pace is set when a world is made and never changed after; §2.2 lists every path that writes it.

**As built (S1, step 2).** `WorldMeta.pace` is appended last with `#[serde(default)]`; `World::pace` is the simulation's copy
(`apply_meta_rules`), and `WorldRules.pace` carries it to a joiner (protocol 102). The write paths are exactly the ones above,
with these carriers added to the lint's allowlist: `WorldMeta::from_folder`, `World::new` and `GameServer::world_rules`; the
create dialog's field is `pace_pick`; a dedicated server's fresh world is Steady unless `--pace` or `AXENSTAX_PACE` says
otherwise and has none for a flat or Creative world. `test_integration/pace_lint.rs` holds `no_command_can_write_the_pace`,
`only_the_named_paths_write_the_pace` (an entry may name a count where identical lines must be listed) and
`an_unknown_pace_is_refused`. A `world_meta.json` that is missing (not torn) gives pace 0 even where a Places carrier exists:
only `recovered_meta` reads the carrier. `World::clear` keeps the pace, as it keeps `world_type`. `sim_digest` covers the pace
and what a save would write for the Place table.

## 3. Places

### 3.1 The Hearth
- **Block 381, `HEARTH`.** Crafted: 8 cobblestone round 1 campfire (a recipe added to `match_recipe_exact` in
  `crafting.rs`, with its catalogue card). Placed by hand only: a Plan build skips a Hearth cell, as it skips a
  Commons-refused one (§7.5). Texture: reuses the furnace layers (the atlas is full at 512). It is blast-proof, no
  piston moves it, it does not burn (not `block::flammable`) and it does not fall (§7.5 lists every path).
- In a world whose pace is not 0, placing a Hearth founds a Place: the **9 x 9 chunk columns** centred on the
  Hearth's column (144 x 144 blocks, all heights). Key `PlaceKey = (cx, cz)`, the Hearth's column. In a pace-0 world
  it is an ordinary block and founds nothing [P].
- **Placing a Hearth is judged in this order**, by the authority, the first match deciding:
  1. its column is the key of a Removed Place still kept: the Place is **restored** (below). A restore is not a
     founding: it takes no new incarnation, does not count again towards `MAX_PLACES` (a removed Place already
     counts) and is not judged for overlap (its own footprint is the one it overlaps);
  2. it stands inside a village Place's footprint: it becomes that village's hearth (§3.2), or, if the village has
     one, it is refused with "This place has a hearth.". This founds nothing and takes no capacity;
  3. it is a new founding, refused when its 9 x 9 would overlap another Place of any kind, a village Place or a
     removed one still kept included ("This land is claimed.", the existing toast), or when the world already holds
     `MAX_PLACES = 1,024` Places, removed ones included, or `next_incarnation` is spent (§11.2): "This world can't
     hold another place." [P]. Otherwise it founds a new Place with the next incarnation.
  A joiner's refusal goes through the ordinary edit refusal (`EditRefusal::Claimed`), a seat's through the local
  placement arm, so a refused Hearth leaves neither a block nor a Place.
- **A founding needs a standing key** (§7.1), and so does a restore (steps 1 and 3) [P]; becoming a village's hearth
  (step 2) does not. Every local seat has one, so only a joiner with no verified key can lack it. Its own client knows
  (its `JoinRequest` carried no `auth_event`): it does not place a Hearth whose column lies outside every live Place
  it has been told of (§11.3), takes nothing, and shows "Sign in to found a place.". A keyless step 1 or 3 that
  arrives anyway is refused by the authority through `validate_block_edit` with `EditRefusal::NotOfThisPlace`, as
  for any refused edit (Mirror: the block is sent back; Strict: its stale refusal and window correction). Inside a live
  Place the keyless client places as anyone does, so a keyless player may still set a village's hearth. A restore
  needs the key too because the client cannot tell a removed Place's column from open land.
- **The client's prediction.** A joined client, Mirror and Strict alike, predicts this order from the Places it was
  told of (`RemotePlaces`, §11.3) before it takes any item or predicts any block, only in a world whose pace is not 0
  (`places_client::hearth_placement_refusal`). If the Hearth's column lies inside a live Place it knows: a village
  with no hearth places as normal, keyed or keyless; a village that has a hearth takes nothing and shows "This place
  has a hearth."; a Hearth-founded Place takes nothing and shows "This land is claimed.". Otherwise, if the new
  9 x 9 would overlap a live Place it knows, it takes nothing and shows "This land is claimed.". Otherwise it is
  open land: a keyless client takes nothing and shows "Sign in to found a place.", a keyed one places, and the
  authority alone decides restore, founding and `MAX_PLACES`. So a Mirror joiner (whose refused placement is never
  refunded) loses no Hearth to a refusal its client could have foreseen from what it was told. The authority's
  judgement is unchanged; this only spares the item and the round trip.
- A Place may contain Plots and Commons; they keep their own rules.
- The player who places it is its **founder**: saved as `SavedPlace.founder` (their standing key, §7.1), and a member
  of the place from that moment (§7). The founder is that field, never inferred from the join order: after an
  export it is `None` and the place's first member is whoever reaches standing first (§7.2).
- **Breaking it**: only the founder, or a member who has been of the place for at least 3 lived days (§7.5), and only
  while the place is Wild or Camp (§4.6). A Hamlet or above refuses with "This hearth belongs to the place now.";
  a member of fewer than 3 lived days is refused with "Not yet. New people of a place wait three days."; anyone else
  is refused with "Only people of this place can change that." (one refusal, `EditRefusal::NotOfThisPlace`; the
  client picks the line from `you_are_member`). Creative bypasses, as Commons protection does. This rule is for
  the Hearth a standing Place names; a Hearth no standing Place names is an ordinary
  block: it founds nothing and opens no Place window. That covers a Hearth in a pace-0 world and one left by a save
  cut short (§11.2, "Interrupted saves").
- **A broken Hearth** makes the Place *removed*: it gives no freedoms and is not stepped, but it keeps its footprint
  (no other Hearth may overlap it) and still counts towards `MAX_PLACES`. Its saved state is kept for 3 lived days
  (the world's lived-day counter in `use_record`, which counts days on which anyone was present anywhere). A Hearth
  placed again on the same column within that time restores it as it was: founder, members, pending rows, rungs and
  incarnation; it is restored even when the world is at `MAX_PLACES`. Whoever places it gains no standing by doing so
  and is a member only if they already were [P]. After 3 lived days (`lived_day.saturating_sub(removed_lived_day) >=
  3`) the Place is forgotten. Outside Creative, expiry is checked on every Places step for every removed Place,
  whether anyone is near or not; while the world's play mode is Creative it is paused with the rest of the system and
  one whose days ran out meanwhile is forgotten on the first step after Creative ends (§2.3, state frozen).
- A Place is one of three kinds, saved as such: **Hearth** (founded by a player), **Village** (§3.2) or **Removed**.

**As built (S1, the Hearth, step 3).** One authority function judges a Hearth edit: `places::hearth::judge_placement`
and `judge_break` (pure), reached through `places_edit::judge`, which a seat's placement and break arms in
`game_loop.rs` and a joiner's `HostedServer::validate_block_edit` (then `apply_edit_world`) both call, with the
standing key of whoever acts (`places::standing::standing_key`: `Local(seat)`, the verified npub, or `None`). A
refused Hearth leaves neither a block nor a Place. The table is told of a cleared Hearth by `World::set_block`
itself (a break by any seat, a joiner's applied edit, an operator's `worldedit::write_cell`), so no Place stands
without its Hearth in play; a removed Place keeps no `hearth` cell and a restore sets the new one. A removed Place
whose three lived days have run out but that no step has forgotten yet no longer holds its land or can be
restored (outside Creative, where the system is frozen and it is still kept). A `FIRE` edit over any Hearth is
refused to every joiner (`EditRefusal::Protected`). On a `--no-lend` host a joiner can neither place nor break a
Hearth: both are refused `EditRefusal::NotOfThisPlace` (BRIDGE, deleted with `--no-lend`; §15). The Place changes only
once the Hearth block stands in its cell (`places_edit::apply`, on every path), and a placement above or below the
world is refused before the item is taken. The play mode a Hearth edit is judged in is the caller's, never a flag the
tick writes. A Strict seat's refused Hearth edit is a stale-world refusal and one window correction. A joined
client does no judging of its own yet (step 5): a refused edit reaches it as the block sent back. (Step 5 then added the client's prediction of the placement order, §3.1 "The client's prediction" and §11.3; the authority's judgement is still the only one that counts, and a refused break still reaches a Mirror joiner as the block sent back.)

### 3.2 Village places
In a world whose pace is not 0, every worldgen village becomes a Place. Worldgen places no bell: the key is the chunk
column of the village's generated anchor (`World::village_anchors`, the `anchor_world` that `village_gen` records as
columns generate). Anchors appear as the world is explored, so each Places step looks through `village_anchors` in
sorted grid order and makes a Village Place, with the next incarnation (§11.3), for each anchor that has none, when
its 9 x 9 overlaps no Place and the world is below `MAX_PLACES`:
- an anchor whose footprint would overlap a player's Place, or a village Place made earlier, does not become a Place;
  the earlier Place stands. The check runs again on later steps, so a village whose blocker is forgotten (a removed
  Place past its 3 lived days) can become a Place then;
- at `MAX_PLACES` no village becomes a Place until one is forgotten;
- only the authority does this: a joined client generates villages to draw them and makes no Place.

A village Place has no founder and cannot be un-founded. It starts **Wild** with whatever its houses, fields and
villagers give it, and its first members reach standing by deeds (§7.2). This is what gives a traveller somewhere to
help (J6, and the owner's "missions to help an area").

**Its hearth.** A Hearth placed inside a village Place founds nothing (step 2 of §3.1's order): it becomes that
village's hearth, the block the place's window (§11.3, §11.4) opens from. One per village; a second is refused
("This place has a hearth."). Placing it gives no standing. Breaking it follows §3.1's rule and leaves the village
Place as it was. Until a village has a hearth its state shows through the edge toasts (§11.4), and from S5 through
its Site Boards' asks (§4.7). This bends the letter of "a Hearth is refused over a village Place": a Hearth whose
footprint only overlaps a village Place is refused; one standing inside it becomes its hearth [P].

### 3.3 Where a Place applies
A body, a block edit or a machine is "in" a Place when its chunk column is one of the 81. Height does not matter.
Outside every Place the world is as it is today: scarce, with every limit in force.

Safety is asked through `places::safe_at(world, x, z) -> Option<PlaceKey>`: the Place whose safety covers that
column, or `None`. It is the one seam where a later gift adds a halo outside a footprint (the Lighthouse, W §3.7), and
it answers in this order:
1. the Place whose footprint holds the column, when that Place is safe (§6.3);
2. otherwise, among the safe Places whose halo covers the column, the one with the lowest key [P].
A safe footprint wins over any halo; where only halos overlap, the lowest key wins. S1 builds this function with the
halo list empty, and S9 fills the halo list and changes no caller (as built S9-7: the raised Works' halos, read through a
bucket index by 16 x 16 chunk columns, each halo answering only for its source's own incarnation; the authority's death
rule for a joiner reads footprints only until S9-9, W §3.7). Every caller that asks "is this safe" (`Boons.safe`
and S4's spawning, targets, contact and raids) uses `safe_at(..).is_some()`; S4's death rule (§6.3) uses the Place it
returns.

### 3.4 Life: the authority's measure of a Place
The authority measures each **active** Place (§3.5) with the Tier 1 and 2 formula, worked into integers so that a
saved and restored world steps exactly as an uninterrupted one does.

- **Scanning.** Each Places step (every 20 ticks) has **3 scan slots**, shared round robin across the active Places,
  and the order depends on saved state only. Each Place keeps a cursor over its 81 columns in a fixed order (x, then
  z, from the footprint's low corner). For each slot in turn: the Place whose turn it is is the active Place with the
  lowest key above `scan_after` (`SavedPlaces.scan_after`; past the highest key, or when it is `None`, the lowest);
  it takes the column at its cursor, its cursor moves on by one (wrapping from 80 to 0, which sets `wrapped`), and
  `scan_after` becomes its key. With one active Place all 3 slots are its, and a full sweep takes 27 steps (27 s).
  The slot is spent whether or not the column is loaded: a column that is not loaded (`World::column_holds_blocks`
  false for its chunk column) is passed over and keeps what it had [P], so loading never changes which column is
  next.
- **Natural tops.** A loaded column is always read against its natural top (`bloom::natural::NaturalRegion`, what
  worldgen leaves there), whether its sections are touched or fresh from worldgen, so what a scan finds never
  depends on whether a section came from worldgen or from the save. When the Places scan's own memo does not hold the
  column's top, the step generates it at once (`NaturalRegion::generate`), before it reads the column. The memo is
  session only (kept beside the Place table on `World`, never saved or digested, emptied by `World::clear`), bounded
  like the presentation cache (`natural::cache_cap`), and only saves repeating that work; it never decides what is
  scanned or what a scan finds. That is at most 3 generations a step, one step every 20 ticks,
  fewer than the presentation field's one every 4 ticks. The Places scan shares nothing with the presentation
  `BloomField`, its budget or its cache. A machine that also draws presentation bloom (every standalone client and
  lending host, and a dedicated server measuring round its players) therefore scans those columns twice: once for
  colour, once for the rule. Reading every column against a generated top, touched or not, is [P].
- **What a scan records**, per column, in the Place's saved state (§11.2):
  - `eco`: the built life term, `bloom::scan::scan_columns` into an `EcoTally`, then `EcoTally::eco` with the
    column's wildlife kinds from the authority's own census. It is computed in `f32` as built and stored at once as
    a byte, `round(eco * 250)`, 0 to 250;
  - `aim`: the column's target, `bloom::level::target_scaled(eco, P, false, shelf scale)`, stored the same way. `P`
    comes from the authority's own tables only: `b` (authors), `u` (lived in), `s` (Shelf), `k` (Commons) and the
    Feast Marker floor of `f`. Co-presence `c` and the Feast surge are left out: they are runtime only;
  - the crop counts and the kitchen and Feast marks that capacity reads (§5.1).
  `eco` 255 means "never scanned". Nothing after these bytes is floating point.
- **Life** is a permille, 0 to 1,000, with a saved remainder. `aim_mean` is the integer mean, over the columns that
  have been scanned, of `aim * 4` (summed in `u32`). Until the cursor first wraps, Life is *unknown* and the place is
  not alive; when it first wraps with at least one column scanned, Life is set to `aim_mean` directly. From then on
  each step eases it, in `i32`:

  ```
  gap   = aim_mean - life                      (signed permille)
  tau   = 360 steps if gap > 0, else 2,400     (the built 360 s and 2,400 s at one step a second)
  rem   = 0 first if rem and gap have opposite signs    (the saved rem carries the last direction)
  acc   = rem + gap
  delta = acc / tau                            (rounded towards zero)
  rem   = acc - delta * tau                    (|rem| < tau, so it fits the saved i16)
  life  = life + delta                         (stays within 0 to 1,000: delta never passes the gap)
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
Outside Creative, village founding (§3.2) and the expiry of removed Places (§3.1) are not stepping, and run whether a
Place is active or not. While the world's play mode is Creative the Places system pauses entirely, those two included
(§2.3, state frozen, not reset).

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
Each rung has a `capacity` (an integer, §5), recounted for an active Place on its next step when the count is due:
`counted_tick` is `None` (never counted, or marked due), or `tick_counter.checked_sub(counted_tick)` is `None` or at
least 1,200. Placing or breaking a Works block inside the Place sets its `counted_tick` to `None`, so the next step
of the active Place recounts, however young the world is. A recount sets `counted_tick` to `Some(tick_counter)`.
Each rung has a base `need` (§5), weighted by the place's land (§4.7). All of it is integer arithmetic, in `u64`
(the numerator below reaches 4,216,320,000 at Saga, Food on Upland land at tide 0, within 2% of the `u32` limit of
4,294,967,295, so it is kept wide):

```
D        = 24 * unit                                     (the tide's span, §4.4)
land4    = the land weight in quarters                   (0.5 = 2, 0.75 = 3, 1.0 = 4, 1.25 = 5)
pace2    = the pace's need weight in halves              (Sprint 1, Steady 2, Saga 4)
rest     = D - min(lived_ticks, D)                       (never below 0: the min comes first)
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

Every operand is widened to the stated width before the first multiplication. `fall` is worked out only in the two
branches that subtract it, where `2*s < need_eff` (or `s = 0`), so `need_eff - 2*s` is at least 1 and never wraps;
`progress -= fall` is `saturating_sub`, and `progress += rise` is a `min` with 10^9.

`strain2` and `ballast15` are §4.5's. The smallest steps were checked so that nothing stalls at Saga: the smallest
rise (Saga, Air, supply exactly 1) is `2*10^11 / (25 * 360,000)` = 22,222 billionths a step (rounded down from
22,222.2), so the full rise takes about 45,000 steps: exactly 45,001 at this floored rate (`22,222 x 45,000` is
999,990,000, just short of 10^9), 12.5 hours and one second, the 2.5 x 5 hours of §2.1. The smallest non-zero fall
is on the Iron rung at Saga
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
  so `/time`, sleeping and a restart do not move them. On the first step of an active Place in a day other than its
  `day_marked` (the day is `(tick_counter / 24,000) as u32`; "other than", not "later than", so a clock clamped back
  on load cannot stop the marks), the place takes its day mark: it sets `day_marked` to the day, moves `eco_mark`
  into `eco_mark_prev`, sets `eco_mark` to the mean `eco` of its scanned columns (in permille, summed in `u32`),
  re-reads `strain2` and `ballast15`, and runs the deed checks of §7.2. Between marks both stay as read.
- `strain2` is strain in halves, 2 to 6: how hard scarcity behaviour is pushing the place down. It is 2, plus:
  - 2 while the place is quiet (Life below 450 or unknown);
  - 1 if any Commons Shelf in the place is marked looted;
  - 1 if `i32::from(eco_mark_prev) - i32::from(eco_mark)` is 150 or more (the place has been stripped since its
    previous mark; a place that grew greener gives a negative difference, never a wrapped one);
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
needs both its rung Plentiful **and** the place alive; in a quiet place the freedoms are suspended, not lost. The
Hearth says "This place has gone quiet." only after the place's Life has been known and then fell: Life is known,
below 450, and has reached 450 at some time since the place was founded (a saved flag, `was_alive`, set the first
time it does). A place that has never been alive, new or not yet measured, shows no such line; it shows what it is
short of (§4.7).

### 4.7 What a place asks, and how places differ (J23)
**Land.** When a Place's scan cursor first wraps (§3.4), the authority decides one `land` kind, saves it, and never
changes it. It reads, from the seed and without loading anything, the biome `BiomeGenerator::biome_at` gives the
centre block of each of the 81 columns (`cx * 16 + 8`, `cz * 16 + 8`), and counts three groups: **farm** (Plains,
Savanna), **wood** (Forest, Birch Forest, Taiga, Jungle) and **upland** (Mountains); every other biome counts in
none. The first row that matches decides [P]:

| Order | Land (saved value) | Rule | Food | Wood | Stone | What it teaches |
|---|---|---|---|---|---|---|
| 1 | Village (3) | the Place is a village Place | 1.0 | 1.0 | 1.0 | starts with houses and fields; needs people (it has no founder, so its first members must reach standing) |
| 2 | Stripped (4) | the mean `eco` of its scanned columns, in permille, is below 250 | 1.0 | 1.0 | 1.0 | cannot rise at all until its Life passes 450: regrowth first (the Grey Quarry trial is this, as a lesson) |
| 3 | Farmland (0) | at least 41 of the 81 columns are farm | 0.75 | 1.25 | 1.0 | variety, because one crop blights |
| 4 | Woodland (1) | at least 41 are wood | 1.0 | 0.5 | 1.25 | tending a grove |
| 5 | Upland (2) | at least 41 are upland | 1.25 | 1.0 | 0.5 | working stone |
| 6 | Mixed (5) | none of the above | 1.0 | 1.0 | 1.0 | |

Rows 3 to 5 can never tie: two groups cannot both hold 41 of 81 columns. Until land is decided (`land` 255) the needs
use weight 1.0, as Mixed [P]. Iron and Air are 1.0 everywhere.

**Asks.** The capacity count already knows what is missing. At each capacity recount the authority works out at most
three **asks** from this fixed, numbered list (no free text; the numbers are saved in `asks`, append-only, 0 for an
empty slot). Each is given when its condition holds on the recount's own figures (`capacity::count`'s `Gaps`, §5.6)
and the Place's saved state [P]:

| Id | Shown as | For | Given when |
|---|---|---|---|
| 1 | "Somewhere green" | Life | the place is quiet and the mean `eco` of its scanned columns is below 450 permille |
| 2 | "Open ground" | Life | the place is quiet and no Commons Stone stands in its footprint |
| 3 | "Fill the shelf" | Life | the place is quiet and no Commons Shelf in it has a fill above 63 (the low seven bits of its `block_meta` byte, 0 to 127, that `shelf::tick` keeps) |
| 4 | "More kinds of crop" | Food | fewer than 4 food crop kinds count (§5.1) |
| 5 | "A kitchen" | Food | no scanned column has the kitchen mark |
| 6 | "Animals" | Food | fewer than 3 animal kinds count |
| 7 | "A feast" | Food | no scanned column has the Feast mark |
| 8 | "A working sawmill" | Wood | fewer than 3 working Sawmills (from S3) |
| 9 | "A grove for the mill" | Wood | the grove term (§5.2) is below 3 (from S3) |
| 10 | "A working stone mill" | Stone | fewer than 3 working Stone Mills (from S3) |
| 11 | "A working bloomery" | Iron | fewer than 3 working Bloomeries (from S5) |
| 12 | "Working gas works" | Air | fewer than 2 working Gas Works (from S8a) |

Priority: while the place is quiet, its Life asks come first, in id order (a quiet place cannot rise whatever it
builds). Then the asks of the current rung, the lowest rung that is not Plentiful, in id order, and only while that
rung's `s` is below its `need_eff` (a rung that can rise needs no ask). The first three are kept, in that order. An
ask whose block is not yet in the build is never given (the "from" column). An alive place whose rungs are all
Plentiful asks nothing.

They appear in the Hearth window under "This place is short of", and as rows on every Site Board in the place that
the authority ticks itself when the gap closes (a hand tick is refused on these rows). A village Place's hearth, once
it has one, shows the same (§3.2). The Hearth window shows them from S1; the Site Board rows came with S5 ("As built (S5)", below).
Nothing is assigned to a person and nothing is rewarded per ask; closing the gaps is what moves the rung.

**As built (S1, steps 1 and 4a).** The pure core is `places/` (`state`, `scan`, `capacity`, `step`, `land`, `boons`, `village`,
`hearth`, `standing`, `protect`, `saved`), with no engine wiring; `step_places` takes the pace as `StepCtx.turn` and the table
holds none, and `boons_at` and `to_saved` take it as an argument. A Place's 81 columns are indexed `dx * 9 + dz` (x outer),
the order of `PlaceKey`. A rung reads the rung below as it stood at the start of the step, so the order inside a step changes
nothing. A new Place starts with `strain2` 2, `ballast15` 15 and no eco marks. The first wrap of the scan cursor decides the
land, always; Life is set at the first wrap that has at least one scanned column. A footprint with no scanned column has
`eco_mark` 0 and is never Stripped. Only the Food rung can reach Plentiful in S1, because no Works block exists to give the
others capacity (§5.6). Asks 1 to 7 are in the build (`land::ASK_IN_BUILD`); 8 to 10 joined them in S3 (step C2) and 11 in S5 (the Bloomery); 12 waits for its block.

**Time at full capacity (v120).** After each active rung step, find the first rung below Plentiful.
If the place is alive, there are no asks, capacity for this rung equals its ceiling and supply is still below
need, set `waiting_for_time`. Otherwise clear it. This is the live need including land, pace and tide. The
Hearth names the fields or machinery already doing enough, with no count or estimated time. Its answer can
change between recounts without closing or creating an ask.

**As built (S5): the asks on the Site Board.** Ask 11 is now given (`land::ASK_IN_BUILD[11]`):
fewer than 3 working Bloomeries (§5.6). A Place keeps `closed_asks: u16` beside `asks` (bit N set = ask N), set in
`step_place` at a recount, before `asks` is overwritten: a **closed ask** is one shown at the previous recount whose own
condition (`land::ask_holds`) is false on the new recount's figures. It stays ticked until the next recount, whenever
that comes. It is never saved (§11.1), so it is empty for a new Place, after a save is reopened and when a Removed,
Hearth-founded Place is revived (`Placement::Restore`); a village Place that stood throughout keeps its ticks when a
Hearth is attached to it again (`Placement::Village`). Falling out of the top three is not closing. A Place that becomes
alive closes the Life asks it showed while quiet, so those rows show ticked once. Both lists ride the Place view (§11.3),
so every seat reads them, a Strict seat included.
A Site Board shows, above its jobs, one disabled unticked row per current ask of the Place standing at the **board's**
column and one disabled ticked row per closed ask, each worded by `hearth_ui::ask_words`. The rows are not jobs: they are
not in the board's eight slots, no op can name one, `surge_if_due` and the board's saved data are untouched, a click on
one sends nothing and the authority ticks them itself, so a hand tick on an ask is not possible (the row is disabled and
no op can name it). A local seat reads the Place at the board's column
(`place_at_column`, a Removed Place left out, as packet 80 leaves it out); a joined seat reads `RemotePlaces::live_at_column`. Neither
goes through the pace or Creative checks the freedoms use, so a frozen Place (pace 0, Creative) still shows its stored asks
and ticks on its board, as at the Hearth. A board in a village Place that has no Hearth shows them too. Fourteen rows (three
current, three closed, eight jobs) and the "Add a job" picker (twelve buttons) scroll inside a body bounded to the seat, with
Done always reachable; this was measured down to the smallest supported seat, 320 x 180 points. The board is **read-only for
a seat in the stricter inventory mode** (§15): its add, tick and remove controls are drawn disabled, no op leaves the
window, and the lines "Anyone can tick one off" and "Take a job off to add another" are not shown there (no help line is
shown there at all; "The board is full." still shows). On every seat the empty-board line shows only when the board has no jobs,
no asks and no closed asks.

## 5. Works: what gives a place capacity

Design rules for every Works block: it does a real job the player can watch (items come out); it idles when not
powered or not fed and resumes at once (J12); it is a `PowerDevice` consumer on the existing binary power model (a
Water Wheel, Windmill, Hand Crank or Steam Generator runs it); its texture reuses existing layers. It is a machine
in every world, inside a Place or not and whatever the pace (§2.3): it runs in `sim_machines::step` on every path,
never in the Places step, and its record (§5.6, §11.2) is saved whether or not the world has a turn. Everywhere it is
blast-proof, no piston moves it and it does not burn (not `block::flammable`), because its record is keyed by its
cell (E5: [O] for blasts and fire, owner, 2026-11-16; [D] for pistons); inside a Place only the founder or a
member of 3 lived days may break it (§7.5). Rates below are per Works block.

**One predicate for "keyed by its cell".** `places::protect::is_cell_keyed(id)` is true for the Hearth, `SAWMILL` and
`STONE_MILL`, `BLOOMERY` and `GAS_WORKS` (S8a), and since S9-1 for the Great Works blocks keyed by id
(`works::is_work_keyed`: the Foundation Stone 389, a Keystone 390 and the Work Plaque 391; the Ribbon 392 is a hanging
and is not keyed). Blast resistance (`explosion::blast_resistance`), the piston's
pushable check (`piston::is_pushable`) and fire (never ignited, never fuel) read it, and the Works blocks are not
`block::flammable`, which a test pins. `places::protect::is_place_block` stays "the Hearth only", because the Plan skip
(a Hearth cell is never stamped, §7.5) reads it [D] (S3 spec check, 2026-11-18).

**Output.** A Works block's destination is a chest (any tier; a Commons Shelf is the `Shelf` tier and counts, as it
does for a hopper, so a mill may fill a Shelf [D]: delegated to this spec by the owner, 2026-11-16). A **Sawmill's**
is the chest directly below it, or, when the cell directly below holds a hopper, the chest directly below that
hopper. A **Bloomery's** is a Sawmill's (S5; a Commons Shelf below counts). A **Stone Mill's** is the chest directly ABOVE it, with no hopper variant [D] (S3, review of C2, 2026-11-18):
a Stone Mill must stand on natural stone (§5.3), so a chest could never be the cell below it. Nothing else is a
destination (a hopper holds no items, and dispensers and droppers are not destinations). The destination is
resolved from the live chest BLOCK and its tier (`ChestTier::from_block`), never from stored contents alone [D] (S3,
review of C2, 2026-11-18): a chest nobody has opened has no `ChestData` (it is made on first open), and the mill
stages into a fresh, empty chest of that tier's size and installs it only when the whole output fits; a `ChestData`
left at a cell whose block is no longer a chest is never a destination. A cycle stages its whole output into a copy of the
destination's `ChestData` (or that fresh chest), filled item by item by the same insert function a hopper uses to push into a chest (so no
stack is larger than its item's `max_stack`), and commits
only when every item fits: then the world change of the cycle (a felled tree, §5.2) and the chest are written together, and the record's
`last_output_tick` is stamped. If anything does not fit, or there is no destination, nothing changes and the block
idles until the next cycle [P]. Nothing spills and nothing piles up. The largest single output is a Sawmill's 64-log
tree, 256 planks, four stacks of 64. A mill that fills a Shelf is nobody's Gave deed: no deed hook runs on a machine insert (§7.2) [D]
(S3 spec check, 2026-11-18). A chest that holds a mill's output is never destroyed by a Plan: a stamp skips a
container cell and the plaque never goes over one (§11.2, Plan builds) [D] (S3, review of C2, 2026-11-18).

**The cycle [D] (S3 spec check, 2026-11-18).** A Works record's `timer` counts game ticks. Each `sim_machines::step` (the four-tick
phase; its own stride constant is the amount) adds that stride while the block is powered. A beat happens when
`timer >= period` (Sawmill 600, Stone Mill 100), and the timer is then reset to 0 whether or not the output committed. (The Bloomery, built in S5, differs on both points: it advances only while it is powered, fed and its output has room, and it keeps the remainder over its period, 0 to 3 ticks; §5.4. The Sawmill and the Stone Mill keep the reset to 0, because a saved mill timer may sit off the four-tick stride.)
While unpowered the timer holds: it neither advances nor resets, so power returning resumes at once (J12). In an
unloaded chunk nothing runs. "Powered" is exactly the read the Electric Lamp uses to decide that it is lit (its
consumer device is on); the As-built paragraph of §5.6 names the function when the cycle is built.

**As built (S3).** The two powered mills and their destinations are described in §5.2 and §5.3. The mill phase runs on each world authority.

### 5.1 Food (rung 0), `need = 12`
No new block. Capacity is the sum, over the place, of:
- **Fields**: `+2` for each food crop kind with at least 16 cells in the place, cap 4 kinds (`+8`), so variety
  counts, not acreage. Only food crops count [D] (delegated to this spec by the owner, 2026-11-16): the four
  `blight::CropKind`s that grow food, `Wheat`, `Carrot`, `Potato` and `Corn`. The scan still counts every kind
  `blight::crop_kind` names (the farmed-crop predicate, which adds papyrus, cotton, hemp, and cornflower, field poppy
  and buttercup only on tilled soil) into `SavedColumn.crops`, at any height, and the recount reads only the four
  food kinds. A Blighted Crop counts for no kind. The counts are the per-column crop counts the scan records (§3.4),
  so a column that is not loaded at a recount counts what it held when it was last scanned. A column can hold far
  more than 255 crop cells of one kind, so the scan counts in `u32` and saves each kind's count as `min(count, 16)`;
  the recount sums the saved counts over the 81 columns in `u32` and a kind counts when its sum reaches 16.
  Saturating at 16 changes no answer: the sum reaches 16 exactly when the true count does.
- **Animals**: `+1` for each of cow, sheep, pig and chicken with at least 2 living animals standing in the place at
  the recount (an ECS pass like the wildlife census), cap `+3`. The save does not keep untamed animals today (they
  re-scatter on load), so after a reload this term counts what is there at the next recount; until then the saved
  `capacity` stands. This is left as built [D] (delegated to this spec by the owner, 2026-11-16).
- **Kitchen**: `+2` if a scanned column holds a Campfire, Oven or Furnace within 8 blocks on each axis of a chest
  holding at least one food item; `+2` more if a scanned column holds a Feast Marker (a Feast was held here). Both
  are marks the column scan records.

A mixed farm of three food crop kinds and two kinds of animal with a kitchen reaches 10, and 12 with a Feast; a
single huge wheat field gives 2 and blights. Food capacity is at most 15 (8, 3, 2 and 2). Against §4.2's `need_eff`
at tide 0 that is enough on every land at Sprint (5 to 8) and Steady (9 to 15; on Upland, 15, only with every term
full), and at Saga the Food rung waits for the tide on every land (18 to 30), as it already did when every farmed
crop counted (most 17).

**As built (S1, step 4a).** Food is the one rung with capacity in S1. The scan counts every kind `blight::crop_kind` names in
any column at any height; the recount reads only the four food kinds. Animals are the living (Health above 0) cows, sheep,
pigs and chickens by position in the authority's own ECS, counted per region over the footprint; a kind counts at two or
more. A kitchen is a Campfire, Oven or Furnace (lit or not) in any scanned column with a chest holding any food item within 8
blocks on each axis; there is no cap on heat sources. A Feast Marker sets the Feast mark.

### 5.2 Wood (rung 1), `need = 8`
- **Block 382, `SAWMILL`.** Recipe: 4 planks, 2 sticks, 2 cobblestone and 1 iron ingot, shaped 3 x 3 (P any planks,
  S stick, C cobblestone, I iron ingot; mirrored as other shaped recipes are) [D] (S3 spec check, 2026-11-18):

  ```
  P S P
  C I C
  P S P
  ```

  It is added to `match_recipe_exact` with its catalogue card. The four planks may be of any species, mixtures
  included, through `match_recipe`'s wood rule, because the Sawmill is not a species-dependent output, and the recipe
  book and Fill from bag reuse `affordable_grid`. Every 600 ticks while powered
  (its record's `timer`), it takes a beat: it records its grove (below), and with an empty grove it stops there and
  stages nothing ("a mill with no grove idles", J11, J12) [D] (S3, review of C2, 2026-11-18); otherwise it fells one grown
  tree if one is eligible and its destination can take the whole output (§5):
  - **Where**: trunks rooted within 6 blocks of the mill horizontally (a 13 x 13 column square centred on it), in
    loaded chunks only, and every cell of the tree in the same Place as the mill: a mill in a Place fells only inside
    that Place, and a mill outside every Place fells only outside every Place, so no mill reaches across a Place's
    edge [D] (delegated to this spec by the owner, 2026-11-16). "The same Place" means that the cell's column and the
    mill's column give the same answer from the one function the guest rule uses to decide which Place a column is
    in. That answer is an `Option`, so two "no Place" answers match too. The lookup is the guest rule's own
    (`Places::place_at_column`), with one filter: a Removed Place (its Hearth was broken) counts as no Place, so
    it matches the open land beyond it. A village is a Place whether or not it has a hearth, so a hearthless
    village matches itself. So: none matches none, Removed counts as none, a Hearth Place or a village matches
    only itself [D] (S3 spec check, 2026-11-18; owner, review of C1). Never in a Plot that is not its author's
    (`plot::is_in_plot_foreign_to_author` with the mill's recorded author; a mill with no recorded author fells no
    cell inside any Plot) [D] (S3 spec check, 2026-11-18), and never a cell `World::commons_protects` would refuse. Every cell a mill
    fells is natural (not placed) and `World::commons_protects` is false for an authorless cell, so the Commons check
    can never refuse a felling today; it stays as a guard.
    These rules are the same inside a Place and out.
  - **A grown tree** is a root log (a log whose cell below satisfies `block::sapling_soil(id)`, one pure predicate:
    grass and dirt, plus any podzol, coarse or rooted dirt variant the registry has, and never tilled soil; if the
    sapling place rule or growth already checks the block below, that check becomes this predicate) [D] (S3 spec check, 2026-11-18), the run of logs of the same
    species above it, and every log of that species joined to that run face to face, at most 64 cells and at most 32
    blocks above the root [P]. Each connected log set is one tree: a 2 x 2 Dark Oak, whose four grounded logs all
    satisfy the root rule, is one tree (found from its nearest root), counts once towards the grove and is felled
    whole in one beat; a sapling counts one [D] (S3, review of C2, 2026-11-18). Every one of those cells must be natural: not player-placed (`World::is_placed`) and
    with no free provenance (§6.2). A tree with any placed or free log, with any cell in an unloaded chunk, or
    reaching outside the allowed area, is left standing whole; a mill never fells part of a tree.
  - **Which tree**: the eligible root nearest the mill by squared horizontal distance, ties broken by lower x, then
    lower z, then lower y [P].
  - **What happens**: the tree's logs are cleared to air (its leaves are left to the built leaf decay, held to the mill's own
    felling rules: the leaves a mill's felling sets off are queued only if each still holds a natural leaf (not placed, not
    free) in the mill's Place and outside any Plot the mill may not fell in, and are checked again when each is removed; a
    leaf that fails is left alone. The ordinary leaf decay after a player's break is not changed [D] (S3, review of C2, 2026-11-18)), a sapling of
    the same species is set at the root cell, and the logs go to the destination as **planks of the tree's species, 4
    per log** (`Item::Block(planks_block_for(species))`) (a tapped rubber log counts as a rubber log; the species comes from `block::species_for_log`, which
    reads both rubber states, and the planks from `planks_block_for`, as the 0.2.41 wood change built them). Output
    and felling commit together or not at all (§5). The planks are real items: production, not conjuring. The cleared
    and replanted cells go out through the machine phase's cell-change list, as a piston's do.
  - Sapling growth (`growth::advance_saplings`) clears the placed bit, the author and any provenance on the cells it
    writes, so a tree grown from a sapling a player planted is a grown tree [P]. Today the root log keeps the
    sapling's placed bit, because writing air over the sapling clears the author but not the bit.
  - **Its grove**: at each beat the mill records `grove`, a bitmask of the seven wood species (bit = position in
    `block::ALL_WOOD_SPECIES`: Oak 0, Birch 1, Spruce 2, Jungle 3, Acacia 4, Dark Oak 5, Rubber 6) with at
    least 4 saplings or grown trees (as defined above, in the same reach) of that species. It is kept in the mill's
    record and saved.
- Capacity: `+2` per Sawmill in the Place that is working (§5.6), cap 3 mills, plus the **grove term**: the masks of
  the Place's working Sawmills ORed together, then counted (`count_ones`), cap `+3`. Two mills over one oak wood give
  1, not 2. A mill with no grove idles: the grove is the living half (J11, J12).

**As built (S3).** A powered Sawmill checks its eligible grove every 600 ticks, stages all planks into the chest directly below or through one hopper and fells only when the batch fits.

### 5.3 Stone (rung 2), `need = 8`
- **Block 383, `STONE_MILL`.** Recipe: 6 cobblestone, 2 iron ingots and 1 piston, shaped 3 x 3 (C cobblestone,
  I iron ingot, T piston; mirrored as other shaped recipes are) [D] (S3 spec check, 2026-11-18):

  ```
  C C C
  I T I
  C C C
  ```

  It is added to `match_recipe_exact` with its catalogue card. One rule for where it stands: the cell below must hold
  stone or deepslate that is not placed (free implies placed, so "not placed" covers both), inside a Place or not.
  Placing it anywhere else is refused on every placement path (§7.5): a local seat's toast "This needs natural stone
  under it."; for a Mirror joiner the new `EditRefusal::NeedsNaturalStone` (appended); for a Strict seat
  `refuse_strict_edit` with the same note, whose toast is shown only when the client sees no stone below the target
  (the refusal line, below) [D] (S3, review of C2g, 2026-11-18); and the joined client preflights it from the placed
  bits it holds. A Plan shows no toast at all: it skips the cell, silently, through `places::protect::plan_skips`, the one plan-skip
  predicate, before any material is taken, at no cost [D] (S3 spec check, 2026-11-18): a Plan's cell with no natural
  stone under it is not built and shows no refusal (its item comes back with the build's leftovers); only an
  exact match already standing is settled instead (§11.2, Plan builds). When powered it puts
  out 1 cobblestone every 100 ticks without consuming the block under it, when its destination can take it: the chest
  directly above it (§5, Output) [D] (S3, review of C2, 2026-11-18). A chest below it is never its destination.
  **The rule is asked on every cycle** [D] (S3, review of C2, 2026-11-18): on each beat, before any output is staged,
  `stone_mill_stands_on_natural_stone` must hold, or the mill idles that beat (the timer was reset as for any beat
  with no destination). A mill whose natural stone was mined away, or replaced by placed stone, makes nothing, whatever
  stands above it, and works again only on natural stone.
  **The refusal line [D] (S3, review of C2, 2026-11-18).** A Strict seat's refused placement shows "This needs
  natural stone under it." only when the client's own view of the cell below the target is not stone or deepslate
  (`works::strict_refusal_line`; provenance is ignored, which a client may not know). Over a stone the client sees, the
  refusal carries no reason of its own and the generic refusal path answers: a refusal by a foreign Plot, a guest rule or
  placed stone the client did not know of says nothing about stone.
- Capacity: `+3` per Stone Mill in the Place that is working (§5.6), cap 3.

**As built (S3).** A powered Stone Mill checks its natural stone or deepslate floor each beat and stages one cobblestone into the chest directly above every 100 ticks.

### 5.4 Iron (rung 3), `need = 9`
- **Block 384, `BLOOMERY`.** The top and bottom rows of the workbench each hold three cobblestone. Two copper ingots flank a furnace in the middle row. Must have a
  Stone Mill within 16 blocks (its ore feed) and fuel, which it draws one item at a time from the chest directly above
  it (any furnace fuel, at the furnace's values: coal burns 240 seconds, a species log 30 seconds, planks 12 seconds
  and leaves 1 second). When powered, fed and fuelled it yields 1 iron ingot every 400 ticks.
- Capacity: `+3` per Bloomery that is working (§5.6), cap 3.

**As built (S5).** Block 384 is a power consumer and never an active source; it is mined with a pickaxe (hardness 2.0), drops itself and has one block id. Its recipe uses cobblestone, not `STONE`, because mining stone drops cobblestone, the Stone Mill puts cobblestone out and nothing in Survival turns it back into stone: a `STONE` recipe could not be crafted in a fresh ordinary Survival world (the Test Lab's kit does grant stone). The ore feed is a Stone Mill block standing in a loaded column, at most 16 blocks away on every axis and at a straight-line distance of at most 16. It need not be powered, but it must have its machine record (a Stone Mill a joiner placed in a `--no-lend` world feeds nothing while the host lacks that record; §15). Nobody fuels a Bloomery by hand, on any seat: it takes one unit of the first fuel in the chest directly above it (a chest of any tier except a Commons Shelf, which would read as looting) each time its burning unit runs out, and keeps only that unit's remaining burn time, in its saved power device. The chest must be a chest block that has been opened or filled at least once. Players, joined or not, fill it as they fill any chest through the container window; a hopper fills it by the ordinary hopper rule, and a Sawmill standing on it fills it with planks (240 burn ticks each), so the two machines chain. One ingot takes 400 ticks (20 seconds) of burning: 20 leaves (20 ticks each) make one, ten planks make six, two logs make three and one coal (4,800) makes twelve. There is no charcoal item. The Bloomery takes fuel, burns and advances its 400-tick timer only while it is powered, fed and its destination has room for one ingot; otherwise the chest, the burn time and the timer all hold. Output goes to the chest below, or the chest below one hopper; a Commons Shelf below counts. Breaking it spills nothing and loses at most the unit that was burning, together with the ingot in progress: a Bloomery placed again starts its 400-tick timer at zero. A blast does not harm it or its burn time. It has no lit look. Its hover text is "Fuel goes in the chest above. Ingots come out below. Needs a Stone Mill within 16 blocks." under a first line: a local seat reads "Bloomery — powered" or "Bloomery — unpowered", and a joined seat, which runs no power sweep and holds no machine records, reads "Bloomery" alone and says neither. A machine counts as working for 24,000 ticks after its last ingot (§5.6). Site Boards show the place's current asks above their jobs. An ask whose own condition has stopped holding at a recount is shown ticked until the next recount; the tick is not saved (§4.7). Joined seats read the asks from the authority's Place view (packet 80).

### 5.5 Air (rung 4), `need = 6`
- **Block 388, `GAS_WORKS`** (386 and 387 are S12a's Gate Arch and Signal Lamp). Specified in the companion spec (W §1).
  Capacity `+3` per working Gas Works (W §1 says what its output is), cap 2, so **two working Gas Works meet the base
  Air need**.

**As built (S8a, 2026-12-03).** Fuel comes by the Bloomery's chest-above rule (§5.4: the first fuel slot of a chest
block directly above, any tier but a Commons Shelf, with its storage); no feed and no destination. It rests while full:
no draw and no burn at a beat while its last charge is under 12,000 ticks old on `tick_counter`; otherwise each beat
burns at most 4 ticks and a charge is 2,000 burn ticks, so a fresh machine stamps 1,996 ticks after its first beat and
again at age 13,996 from rest. Stamps read `tick_counter`, never the day clock. `PowerDeviceKind::GasWorks` is bincode
tag 18; record kind 3; the restore clamps its timer to 1,999 and the burn of a Gas Works or Bloomery device to 4,800,
and clears a Gas Works stamp ahead of the restored counter. Layout revision 16 (footer 84), protocol 110. `count_reads`
counts working Gas Works into `CountReads.gas_works` and ask 12 is live. The blimp's lift is S8b's.

### 5.6 Counting
`places::capacity::count(columns, reads) -> ([u16; 5], Gaps)` is pure over the saved columns and a `CountReads`, and
also returns the gaps §4.7 turns into asks. It sums what the place already holds: the per-column crop counts and
kitchen and Feast marks its scans recorded (§3.4), the live animal count, and the machine records (§11.2) of the
Works blocks inside the place, which the world-backed `places_reads::WorldReads::count_reads` reads for it: the working
count per rung, and the OR of the working Sawmills' groves. `capacity::wood`, `stone`, `iron` and `air`, the grove's
`& 0x7f` and `CountReads`'s machine fields were built in S1; S3's counting work is `count_reads` and the machine
records [D] (S3 spec check, 2026-11-18). `Gaps` holds
the figures §4.7's ask conditions read: food crop kinds counted, animal kinds counted, the kitchen and Feast marks, and
per rung the working machines and (Wood) the grove term.

The live Places phase keeps the Works records available to the world-backed reader throughout each recount.

**Working.** Every Works block counts towards capacity if it put out an item within the last 24,000
ticks of the world tick counter: `last_output_tick` is `Some(t)` and `tick_counter.checked_sub(t)` is `Some(age)` with
`age < 24,000`. A block that has never put anything out (`None`) never counts, so an unpowered mill in a world's first
day counts nothing. The counter is the world's monotonic `tick_counter` (saved in the authority clock), not the day
clock, so `/time` and sleeping change nothing, and a restart carries on from the saved values. Losing power stops
output but removes no capacity until the 24,000 ticks lapse; when power returns, the next output stamps the record
again and the next recount (at most 1,200 ticks later) sees it.

**Full stores (v120).** Once that output window expires, the authority can still count a machine at a recount
if it has a real prior stamp, stands loaded and powered, and has enough of its product that it cannot commit
another batch. Check its actual destination and tier, using the same direct or hopper path as production.
A Stone Mill needs its natural bed and full stacks of cobblestone in every slot. A Bloomery needs its feed
and fuel for the remainder of the next ingot (the burning unit plus available fuel above) and full stacks of
iron ingots in every output slot. A Sawmill needs a living grove and a grown tree it could fell now. Its chest
holds only planks, at least half the tier's total capacity in units, with too little room for that first
eligible tree's exact species and whole batch. Count the current grove mask. Gas Works have no output chest
and keep the charge rule. This is a read only. It never consumes stock or fuel, advances a timer, refreshes
a stamp, credits a deed or counts the same machine twice. The recount sets `stocked` if any such machine counted.

**Reading the physical mill.** A seat aiming within reach sees one short condition under the mill's name.
This text fits above the crosshair in that seat's usable viewport, including on touch and at low detail.
Dialogs, the objective, Plan guidance and transient notices have priority. No new control or sound is required.

On the local authority, check the natural bed, outlet, record, power and space for the next batch. A stocked
rest requires the same prior production, current readiness and product tests as full stores above, even during
the ordinary output window. A blocked output gets a separate no-room message. A Sawmill distinguishes too
few trees of one kind from waiting for a grown tree. Its eligible grove and next batch are sampled only when
needed and at most once in ten game ticks per seat. A changed output stamp or another targeted mill cannot
reuse that tree. Other conditions, including a withdrawal from the store, are read afresh.

A joined seat reads the visible blocks only. It can identify missing storage and a bed of the wrong block
type. It never guesses provenance, power, stock or grove from its local copy or from the Place's aggregate
cue. An open chest or Commons Shelf window can report the space for cobblestone or a full plank store from
its own displayed slots, including the host's ordinary container mirror on a joined seat. A partially filled
Sawmill chest alone cannot prove the next tree will fit. No extra inventory, identity or machine data is sent.
These readings change no production, capacity or permission. The Hearth reports the Place's state.

**A machine record's life.** It is stamped only by output actually committed to the destination (§5). It is made
wherever the block's power device is made, and follows the device at every site [D] (S3 spec check, 2026-11-18): the local place and
break arms in `game_loop.rs` (all of them); `finish_edit_world` (a joiner's accepted edit, Mirror and Strict, where the
device follows the block kind), keyed on a kind change, so a same-kind re-place keeps device and record; a Plan
build's stamp (§7.5); `worldedit::write_cell`, which drops the record for the old block and creates one for the new;
the save restore (a Works block loaded with no record gets a fresh one: timer 0, `last_output_tick` `None`, grove 0; a record whose cell holds no Works block of its kind is dropped; and every power device is first checked against its block, `power::reconcile_devices_with_blocks`, so a stale Sawmill record at a Stone Mill with its matching device drops only the record, and a lamp's device under a Sawmill is dropped and replaced);
and the `TestHost` place and break helpers. `chunk_intake.rs` (a joined client building devices for pushed chunks)
never creates a record, because records are authority state. A Plan stamp makes a power device for every power block it
places, by the same call `finish_edit_world` uses (the device follows the block kind), and a Works block's record with
it. Today the stamp makes no device at all, so a Plan-built Water Wheel or lamp had none: this fixes an existing gap
(unless the builder finds a Plan-built power block gets its device some other way, a lazy creation or a network
rebuild; the record then hangs on that site, which the As-built paragraph names), and a test pins that a Plan-built
power block has its device. The record is dropped wherever the device is dropped, and, so that no route can leave an orphan, each machine step also drops
any record whose loaded cell no longer holds its Works block, and the save restore drops any record whose cell does
not hold a Works block of its kind (§11.2, "Interrupted saves"). `capacity::count` counts only a record whose cell
holds its kind, so an orphan never counts, even for the steps before a sweep. Placing or breaking a Works block
inside a Place marks that Place's recount due (§4.2).

**As built (S1).** `places::capacity::count(columns, reads) -> ([u16; 5], Gaps)` is pure over the saved columns and a
`CountReads` (the animal kinds counted, whether a Commons Stone stands in the footprint, whether any Shelf is filled, and the
working machine count per rung). The world-backed `CountReads` is built by `places_reads::WorldReads::count_reads`, which in S1
passes no machine counts, so Wood, Stone, Iron and Air capacities are 0 and those rungs stay Short (S3 counted the mills and S5 the Bloomeries; Air waits for S8a). The machine record, the
working rule and the machine sweeps of this section are S3's; field 64 already carries the empty `machines` list (§11.2).
`places/hooks.rs`'s BRIDGE `cell_is_free` (it returns false today) is replaced in S3 by a read of `World::free_cells`
(§6.2).

**As built (S3, step C1): the inert blocks.** C1 adds blocks 382 `SAWMILL` and 383 `STONE_MILL`, and nothing that runs.
They place and break through the existing power-block device paths (so they have a power device wherever any power
consumer does), have no machine record, timer or capacity yet (C2), and are not freely placeable (C3). Numbers: layout
revision 10 to 11, save format 74 to 75; the protocol moves 103 to 104 with the wire items of a later step.
`places::materials::class_of(block) -> Option<Material>` holds the class lists of §6.2, and
`places::protect::is_cell_keyed` is what blast, piston and fire read. `PowerDeviceKind` gains `Sawmill` and
`StoneMill`, appended; as consumers they are never active sources.

**As built (S3, step C3): free provenance on every local path (§6.2).** Decided and recorded wherever a seat
places, and honoured wherever the server reads the bit. Native joiners carry the claim in Mirror and Strict (§11.3).
- *The decision.* `places::free_here(world, cell, block)` (`places/hooks.rs`, re-exported as `places::free_here`) is
  `materials::class_of(block)`, then `boons::class_free_at` at the cell's column with `world.pace`; false with pace 0, in
  Creative (`world.places.creative`) and for a block in no class. The local half is `places::hooks::free_placement(world,
  placeable, cell)`: the block the hand would place (`PlayerSlot::placeable_id_for`, no take) when that is free, else
  `None`. It is made once, before any taker; the placement arm in `game_loop.rs` calls it only when not Creative and not
  joined, and a `Some` answer takes nothing (no `take_for_placement`, no refill, no off-hand take).
- *Set sites.* `World::place_player_block_as_deciding(.., free)` is `place_player_block_as` plus the bit: a free placement
  `set_free_cell`s after the placed bit and author, a paid one clears any stale bit; `place_player_block_as` is the paid form.
  Callers that pass the decision: the local placement arm and a door's top half (one decision for both halves);
  `HostedServer::apply_edit_world` (placed branch, after `set_block`, `set_placed`, `record_author`; the decision is a new
  argument, `false` at its three callers: Mirror, Strict `strict_edit`, `strict_door`'s two halves). Callers that stay paid
  because their blocks are in no class or are not C3's: crop, papyrus and hung-print arms, world systems. (The Plan stamp took the decision in C3b, §6.2.)
  `note_local_author(pidx, cell, free)` and `note_author(.., free)` get the real decision: a free placement makes no Built row.
- *Takers.* `place_window(inv, slot, free)` and `joiner_inventory::check_placement(_hand)(.., free)` take the decision: a free
  placement takes nothing and a joiner's call passes `false`; `settle_joiner_placement` returns `!free` (paid) as its deed
  answer; in `serve_strict_edit` and `serve_strict_door` the decision is made before the boxed closure and moved into it.
- *Clear sites.* `World::set_block` clears the bit on any air, fluid or `FIRE` write (inside the write, whether or not `edit`
  is set; fire is the one clear site for both writers, `fire::ignite` and the spread, so a free plank set alight loses its
  bit at once and burnout leaves air; review of C3); `worldedit::write_cell` clears it on every cell it writes; growth clears
  it explicitly (`make_natural`); `retain_sections`, `discard_column` and `clear` drop the mask, and `remove_chunk` drops it
  only when it removes a live chunk (review of C3: it kept no mask for an evicted section that stays held, then lost it);
  eviction and restore leave it. A transformation
  writes a non-air block and so keeps it (nothing in `apply_edit_world` touches it for one).
  `World::set_placed` does not clear the bit (the "cleared by `set_placed`" bullet above is not what was built, and growth
  clears explicitly for that reason): the placement writer sets or clears it right after `set_placed`, and a break's air write clears it.
- *Carry sites.* `piston::extend` and `piston::retract` (sticky pull) and `falling_blocks::tick_falling_blocks` read the bit
  before the source cell is touched and `set_free_cell` the destination after `set_placed`, as for the placed bit.
- *Read sites.* `break_drops::break_yield(.., free)` (a free block yields no drops and no Satori), `places::grove`
  (a Sawmill never fells a free tree), `rubber::apply_tap` (false on a free cell), `process_one_edit` (a joiner's explained
  `TapRubber` on a free cell is refused with `send_back_refused_edit` and `refuse_use` before the world half and the
  settlement), `places::hooks::cell_facts` (a free cell has no Built kind).
- *Every `break_yield` caller.* The local hand-break arm (`game_loop.rs`, reads `World::is_free_cell` as an argument before the
  cell is written); `HostedServer::joiner_break_yield` (Mirror, reached from `process_one_edit`, and Strict, reached from
  `strict_edit`; the bit is read before `apply_edit_world`); the Strict client's `break_route` (it reads only the
  replacement, from its own world, which holds no free bits). Blasts (`explosion::resolve_blast`), fire, a piston and a
  fall drop no items and never call `break_yield`: the air write clears the bit and nothing is yielded. Leaf decay,
  crop trampling and other system breaks touch no classed block.
- *A Mirror door top (review of C3).* `process_one_edit` reads the free bit of the validated bottom half's cell (the cell
  below, which `below_holds_a_door_bottom` just proved holds a door bottom) when the edit is an explained `DoorUpper`, and
  passes it into `apply_edit_world` as the write's decision, so the refilled top takes the bottom's bit; breaking it
  then drops nothing. A `DoorUpper` the server does not explain is an ordinary paid placement, as before.
- *`--no-lend` (review of C3, BRIDGE).* One process-wide runtime flag, `hosted_server::is_no_lend()`, set by `set_no_lend`
  from the `--no-lend` argument in `lib.rs::run` before any world is entered, never saved and never on the wire. While it is
  set `places::free_here` (so `free_placement`, and every path that asks) is false, and `places::boons::announced_free`
  gives 0 for `PlaceView.free` and for the Hearth window's body, so nothing is placed free in that process (before hosting or
  after, by the host's world or the owning server's copy) and a joiner's client never claims free there (C5). Plentiful and
  every other boon are unchanged. `hosted_server::host_world_mode()` (Owned or Lent) reads the same `is_no_lend()`, so one
  reader decides both (C3b; a test build keeps the flag per thread, so the real setter and reader are tested without
  switching the process-wide flag on). It says that nothing is *placed* free there, not that nothing free is ever there: see
  §15. Delete it with `--no-lend`.
- *Not in C3.* The wire claim and `NotFree` (C5); chunk records and interrupted saves (built and tested in C4); (Plans paying per cell are C3b, built: §6.2); the Hearth window and the hotbar note (C6).

**As built (S3, step C2): the mill machine.** The records and the cycle are `places/works.rs` (kinds, periods, the
"working" rule `is_working`, `follow_block`, `sweep`, `restore`, the Stone Mill's placement rule), `places/mill.rs`
(the cycle) and `places/grove.rs` (a Sawmill's reach, trees and grove). *Powered* is `power::is_block_powered`, the
public wrapper over `consumer_powered`, the one read the Electric Lamp uses to decide that it is lit; the stride is
`sim_clock::MACHINE_BEAT` (4). `sim_machines::step` calls `places::mill::tick` once per machine step after the drying
racks, on every path that runs the step (standalone, a lending host, a dedicated server), whatever the world's pace.
The output insert is the hopper's own: `hopper::dest_slot` and `hopper::put_one`, one unit at a time, into a clone of
the destination's `ChestData` (`World::chest_at`, any tier, a Shelf included) or, for an unopened chest or a Shelf with no
data yet, a fresh `ChestData::for_tier` that `World::insert_chest` installs on commit (C2f), committed only if every unit fits; the
felled and replanted cells go out through `block_machines::cell_changes` into the step's change list, and each
felled log is noted, with the mill that felled it, for leaf decay (`World::note_log_fall`, drained by the pass that
owns decay into `LeafDecaySystem::on_mill_log_felled`). The note is session only and bounded at 4,096 a pass, a cap
shared by every mill: one mill never reaches it (a beat fells at most 64 logs and the pass drains every tick), but
a large batch of simultaneous fellings by many mills can, and a note over the cap is lost [D] (S3, review of C2,
2026-11-18). A log is noted unless the cap is met or a checkpoint is taken between the felling and the decay pass:
a lost note leaves leaves unqueued, so a canopy can hang there, and it can also cost the saplings those leaves would
have dropped as they decayed (a real, if small, effect: the hanging canopy and the sapling are both lost, not only
a picture). No deed hook runs.
The record follows the block through `works::follow_block` at: the local place arm and both local break arms in
`game_loop.rs` (not on a joined client); `finish_edit_world` (Mirror and Strict); `worldedit::write_cell`; a Plan
stamp (`plan::stamp_power_device`, which also makes the power device for every power block it stamps; before it a
Plan-built power block had none, and no lazy creation existed); and the `TestHost` place and break helpers. Never
`chunk_intake.rs`. Two sweeps catch every other route: `works::sweep` in each machine step (loaded columns only) and
`works::restore` in `places_save::restore`, the function that runs the Hearth sweep (`SweepScope::AfterRestore`), even for
a save with no `places` field. `places_reads::WorldReads::count_reads` counts a record only while its cell holds its
kind and `is_working`. A Plan skips (`places::protect::plan_skips`, before any material is taken) a Hearth cell, a
standing Hearth, any cell already holding a Works block other than the one it would stamp there (C2f), and a Stone Mill with no natural stone under it; the
completion plaque skips any `is_cell_keyed` cell. A Works block breaks only for the founder or a member of three
lived days (`hearth::judge_works_break`, asked by `places_edit::judge`). Asks 8 to 10 are in the build.
C2 as first built left a Stone Mill with no possible destination (it stood on natural stone and filled only the chest
below it); C2f settled it (below).

**As built (S3, step C2f): the review of C2.** *Destination.* `mill::destination(world, kind, mill)`: a Sawmill's is the
chest below it or through one hopper, a Stone Mill's the chest directly above it; the chest is the live chest block
(`ChestTier::from_block`), its `ChestData` is cloned or, for a chest never opened, made fresh with `ChestData::for_tier`,
and `World::insert_chest` installs it on commit. The hopper (`hopper::container_at`) still reads `ChestData` alone, so it
passes over an unopened chest; that is unchanged. *Grove.* `grove::look` takes each connected log set once, from its
nearest root, and `mill::sawmill_beat` returns after recording the grove when it is 0. *Leaf decay.*
`LeafDecaySystem::on_mill_log_felled` queues only leaves `grove::may_decay_leaf` allows and tags each with its mill
(`mill_scope`, session only, not digested or checkpointed); the tag is checked again when the leaf is removed, and a
player's log break clears the tag of any leaf it queues. A checkpoint restore drops the tags, so a leaf a mill queued
and a restore met in flight decays as an ordinary one (§15). *Plan.* `plan_skips` skips a cell holding a Works block
other than the one the Plan stamps; a cell holding exactly that block is settled in the stamp (no write, device and
record made if missing, locked material consumed, no deed); the stamp and the plaque release the old power device
before the write (`plan::release_power_device`) and install the new one after it; the plaque runs both. *Restore.*
`places::works::restore` runs `power::reconcile_devices_with_blocks` first (loaded columns only), then the records.
*Refusals.* `protect::guest_may_not_break` exempts every Works machine (`places::works::is_works_block`; as built
S9-1 it no longer reads `is_cell_keyed`, so the Great Works blocks, which have no judge of their own yet, stay under
the guest rule), so a Works block's own judge answers a guest; a Strict seat's refused Stone Mill placement reaches its client as the journaled edit of the `Refused` receipt
(`RemoteClient::refused_stone_mills`) and the game loop shows "This needs natural stone under it.". A Plan's skip stays
silent. *Operator and harness.* `worldedit::write_cell` returns before any side effect for a cell outside the world's
height, and a same-block write returns early keeping device and record; the `TestHost` placement keeps both on a
same-kind placement. *Determinism.* The power device sweep and `reseed_on_load` enqueue in cell order.

**As built (S3, step C2g): the review of C2f.** Every rule below is [D] (S3, review of C2, 2026-11-18).
*Plan.* `plan::tick_build_reporting` settles a cell that already holds the exact Works block the stamp would write before
`plan_skips`, the Commons check, the guest rule or the Plot check is asked (no write happens there, so none has anything to
protect): the device and record are made if missing, the locked material is consumed. `places::protect::holds_stored_items`
names a container (a chest block of any tier, opened or not, a Shelf, or a furnace, vendor, auction, grave, dispenser or
dropper, composter, campfire or item-frame entity); `plan_skips` skips such a cell at no cost, and the completion plaque,
which already steps over a Hearth or a Works block (`is_cell_keyed`) to the next free cell up, steps over a container the same
way. `plan::release_power_device` removes a `PowerDevice` entity and nothing else. The stamp's Hearth skip is on the Hearth block
id, not on a standing Place. *Mill.* `mill::stone_mill_beat` asks `works::stone_mill_stands_on_natural_stone` on every beat,
before staging. *Leaf decay.* `LeafDecaySystem::on_mill_log_felled` skips a leaf already on the decay queue or the check queue,
and a support check ends with `release_check_scope`, which clears the scope only of a leaf that is not already scheduled; only
a player's break (`on_log_broken`) takes the scope off. *Restore.* `places::works::restore` reconciles every device against its
block (`power::reconcile_devices_with_blocks`, which seeds nothing), then calls `power::reseed_on_load` once with the cells of the devices it dropped; `save::
restore_world_save_state` no longer seeds. *Guest rule.* `protect::guest_may_not_break` exempts the Hearth always and the Works
blocks as the paths that ask the Works judge need; `guest_may_not_break_unjudged` is the same rule with no Works exemption,
which `HostedServer::joiner_guest_rule_refuses` asks when the host's world is mirrored (`--no-lend`: `judge_hearth_edit`
returns before `places_edit::judge`), so a guest's break of a founder-authored mill there is refused `SomeoneElsesBuild` as
before the exemption. *Refusal line.* `works::strict_refusal_line` and `hearth_game::show_refused_stone_mills_from` (§5.3; the toast function lives in the client half, outside the tick-path files the determinism lint scans); the owed-correction
mechanism is untouched. *Determinism.* A drop equidistant between two auto-collecting chests goes to the lowest cell in
(x, y, z) order (`chest::tick_chest_autocollect` scans the chests sorted); `power::recompute` re-evaluates consumers and gates
in cell order.

**As built (S3, step C2h): the review of C2g.** Every rule below is [D] (S3, review of C2g, 2026-11-18).
*One recogniser.* `places::protect::holds_stored_items` now also names a Steam Generator whose fuel box holds a stack, a Drying
Rack that holds a log (`World::drying_racks`) and a saved Latent Print, beside the containers C2g named, so the stamp and the
plaque skip them at no cost. A test pins it against `explosion::spill_block_contents` (a store the blast spills is always one
the recogniser names; C3c re-based the pin on the full list of stores, §6.2). *Attachments.* A stamp or the plaque that replaces a block hands back every recoverable face attachment
once, as the items `blueprint_attach::recovered_item_for` names (a laid captured Plan is an `Item::Plan` with its design):
`BuildStep::recovered` and `CompletedBuild::recovered` carry them with their cell, and the callers spill them there
(`plan::spill_recovered`; the generic sweep in `sim_machines` and a commission in `builder.rs`). `plan::tick_build` is now
test-only: no production caller discards them. *Exact container match.* `plan::tick_build_reporting` settles a cell that holds
exactly the container the stamp would write (`holds_stored_items` and the same block) before the container guard, as it
settles a Works match: nothing written, contents untouched, locked material consumed unless the standing block is free (C3c: the standing bit, not the decision made now; §11.2, Plan builds). *Restore.* `power::reconcile_devices_with_blocks` returns the cells it dropped; `places::works::restore`
passes them to `power::reseed_on_load`, which enqueues their neighbours in the one seed (§11.2, Machine records).
*Plaque.* Its eight candidate cells are only legal heights (`0..WORLD_HEIGHT`); when all are taken or off the world there is
no plaque: nothing is recorded, written or broadcast. *Order.* `plan::lock_materials_for_mode` builds the locked stacks in
block-id order, and `plan::spill_leftovers` sorts the stacks it throws by block id, so two skipped materials spill the same
way whatever the map's order (existing anchors too). The orderings of `power::recompute` and the chest auto-collect are the
named functions `power::in_cell_order` and `chest::in_cell_order`, tested with a reversed input. *Toast.* The Strict refusal
receipts are drained and shown by one function, `hearth_game::show_refused_stone_mills_from`, which `game_loop` calls in one
line; the function is tested, the line is not (the harness tests that reach `GameState` need a GPU).

**As built (S3).** Mill records follow their devices and reconcile after restore. The recount uses a live record with output younger than 24,000 ticks. Sawmill output into a Commons Shelf credits no Gave deed.

**As built (S5): the Bloomery's machine and the Iron count.** Block 384 follows the Works record rules above with `works::BLOOMERY_KIND` = 2 (`kind_of_block`, `block_of_kind`, `period_of` = `BLOOMERY_PERIOD` 400, the restore scan list), and `protect::is_cell_keyed` reads `works::is_works_block`, so no per-site edit was needed: every make, drop and reconcile route already goes through `follow_block`, `ensure_device_and_record`, `sweep` and `restore` by kind. A same-kind replace keeps the device (burn time) and the record (timer and stamp). `PowerDeviceKind::Bloomery` is appended as bincode tag 17. The machine step is `places/mill.rs::bloomery_step`, run from `tick` every `MACHINE_BEAT` (4 ticks) on all three executions through `sim_machines::step`, after the column-present and `power::is_block_powered` checks. In order: fed (`is_fed`: a Stone Mill standing, `works::holds_its_kind`, in a present column, every axis distance at most 16 and the squared distance at most 256), then room for one iron ingot in the destination (`has_room`, read from the live chest with `hopper::dest_slot`, without copying it; a destination with no chest data yet has room). If any check fails nothing changes: no fuel is taken, the burn time of a unit already burning does not fall and the timer holds. Otherwise, up to four times: when the burn time is 0, `draw_fuel` takes one unit of the first slot that holds at least one unit of a fuel (a restored stack of count 0 is no fuel) from a live chest block that is not a Shelf with its `ChestData` (an unopened chest has none), and only when the Bloomery's own cell holds a `Bloomery` power device to keep the burn time in; else stop. Then one burn tick is taken and one added to the timer. A chest that gave a unit is written back once (`insert_chest`), read from the world on that step and never from a copy held across steps. When the timer reaches 400, and only then, the ingot is staged and committed, `last_output_tick` is stamped and the remainder (`timer - 400`, 0 to 3) is kept. Every fuel value is a multiple of 20, so in play the remainder is 0; the rule is there so that a restored off-stride state loses nothing. `works::restore` clamps a Bloomery's saved timer to at most 399, and its device's burn time left to the longest single unit's, one coal's 4,800 (the device keeps only the unit burning, so no save can hold more). `furnace::tick_burner` is not used. The feed search looks only at the Stone Mill records of the chunk columns within reach, and a Bloomery with no Stone Mill record in reach is remembered and not searched again until the Stone Mill records change; that memo is session only and never changes what a machine does. Measured: on a fresh test host the first machine step is on the 4th tick, 20 leaves give an ingot at exactly `h.tick(400)`, and a lent two-joiner cycle makes one ingot at exactly 396 ticks after the first draw, never two in a tick.
`places_reads::count_reads` counts `bloomeries`: working (§5.6, "Working"), inside the Place's footprint and holding their kind. `capacity::iron` is `3 * min(n, 3)`, so at most 9. Measured in tests, each at its own tide: a played Hamlet at the Steady pace (Hamlet at tick 220,000, Life 713) had an Iron need of 8 at the two-Bloomery recount and 7 or 8 at the three-Bloomery recount, and took three Bloomeries to become a Village (Iron Plentiful at tick 362,440); a played Sprint Hamlet had an Iron need of 4 at both recounts, and two Bloomeries met it and cleared ask 11 (that test stops at the recount and does not play on to a Village); with a seeded `lived_ticks` of 0 the Steady need was 9, which two Bloomeries do not meet and three do. In the played test a keeper writes grown logs at a Sawmill's tree spot whenever none stands there, so the test does not prove that replanting alone keeps the Sawmills going. It reads the stage only at the end of each 20,000-tick cycle, so each quoted tick is the tick by which the stage was reached; it may have been reached earlier. At Saga the need can stand above the three-machine cap of 9, so Iron cannot rise there until the tide eases the need (§4.4). In a Village, iron blocks, iron bars and track are free to place (§6.2), tested for a Mirror and a Strict joiner.

## 6. The four freedoms

All four are decided by the authority from the Place table. `places::boons_at(world, x, z) -> Boons` is the single
question every call site asks:

```
Boons { fed: bool, free: MaterialSet (bits Wood, Stone, Iron), safe: bool, crews: bool, air: bool }
```

The turn gives no ordinary boons outside a Place, in a quiet, removed or not yet measured Place, or in a
Creative or pace-0 world. S4's `safe` read follows the frozen table in Creative and requires an alive Place at
Hamlet or above. Pace zero leaves S4 inactive even when a save retains Places. The Place table is preserved [D] (owner, 2026-11-20). The value is computed by `places::boons::safe_at(&world.places, x, z)`;
S9 halos will reach the same callers. [D] (S4 spec check, 2026-11-18) The `free` bits come from one shared predicate, `places::class_free_at(world, x, z, class) ->
bool` (true where the class's rung is Plentiful and the place alive, false in every case the first sentence lists),
which `places::free_here` (§6.2) is built on. `free` itself waives only the cost of placing a block of a free
class: an item cost a later slice wants to waive (Blueprint Paper, B §2) is its own explicit rule, written where that
cost is charged, and asks `class_free_at` for the class it names. S6a built the first such rule, `places::copy_is_free` (a Plan copy's one
Blueprint Paper; Open Plans, B §2).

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


**As built (S1, freedom from hunger, step 6a).** One question, `GameServer::body_fed(i)` (server) and
`GameState::seat_fed(pidx)` (client), reads `places::boons_at` at the body's block column (the authority's table
and `World.pace`; a joined seat reads `places_client::boons_at` as a prediction). The numbers are
`combat::HUNGER_DRAIN_INTERVAL_FED_TICKS` 1,200, `HEALTH_REGEN_INTERVAL_FED_TICKS` 40 and
`item_actions::food_worth(value, fed) = ceil(value * 1.5)` (heal and feed alike). `eat`, `PlayerCombat::tick`,
`tick_metabolism` and `health_sync::tick_slot_combat` carry `fed: bool`. Call sites: the local eat arm and
`tick_slot_combat` in `game_loop.rs`; `serve_eat` (through `handle_item_action`) and the per-player metabolism in
`server.rs::tick`; `serve_strict_eat`. A joined seat runs no metabolism of its own, so `fed` there only drives the
HUD leaf (`hud_ui::draw_fed_leaf`). Guests are fed: the question never asks who the body is. Pinned by
`places::tests_fed` and `hosted_server::c3d_fed_tests` (a Mirror and a Strict joiner).

### 6.2 From hauling (`free`: Wood, Stone or Iron Plentiful)
The material classes are fixed lists in `places::materials` (pure, tested exhaustively against the block registry
so a new block must be classed or explicitly left out):
- **Wood**: every species log block (a tapped rubber log included), planks, stairs, slab, fence, door, trapdoor,
  ladder and stick-built block of the seven wood species. A sign is not in the class: it has a block entity, and
  the "never in a class" rule below wins over every list. The legacy `GreenLog`, `SeasonedLog` and
  `KilnDriedLog` are species-neutral materials and not blocks. Crafting substitution (any planks where the kind of
  wood does not matter) makes no Plan material or placed block id interchangeable: a Plan cell stays an exact species.
- **Stone**: stone, cobblestone, the stone and cobblestone building variants and bricks made of them. Gravel, sand and
  glass are left out (they are not what a Stone Mill makes).
- **Iron**: what exists today, `IRON_BLOCK`, `IRON_BARS` and the rail track (`TRACK`). There is no iron door and no
  brick block yet; a block added later whose recipe is iron only and that has no block entity joins the list.
- **Never in a class**: any block with a block entity (chests, furnaces, crafting stations, Works), and the hopper
  (a conduit with no block entity of its own), so a container or a conduit is never free and never vanishes. The test
  `every_block_is_classed_or_explicitly_left_out` walks every id the registry knows: each is in exactly one class or in
  an explicit left-out list with a one-word reason group, so a new block fails it until it is classed. No classed block
  falls (only sand and gravel have gravity, and both are unclassed). The exclusion takes precedence over the lists
  [D] (S3, review of C1, C3b): a block with a block entity or per-cell state (a sign, a drying rack, a chest) is in no
  list, whichever family it looks like. `left_out` is independent of `class_of` (it never asks it), so a block in a
  class and in an exclusion arm fails the test's `both` branch; the excluded stone variant families (sandstone,
  granite, marble, limestone, slate and deepslate) are named one by one, so a new variant family never inherits
  "rock" and must be decided; the Hearth's reason is "place", a Works block's "works", a drying rack's "entity".

Rules, inside a place where the class is in `free`:
1. **Placing a block of the class takes nothing from the stack**, and the cell is marked free (its provenance,
   below). The player must be holding at least one (the mills really make them, so there are plenty). The stack is
   the pattern.
2. **A free cell never yields an item**, whatever later happens: the place slipping, going quiet or losing its
   Hearth, or a piston pushing the block out of the place. Breaking it by hand, a blast, fire or a fall gives
   nothing, and using it gives nothing either: a free rubber log yields no Rubber when tapped (below). So a free
   block can never be turned back into an item and carried out.
3. **A paid block drops as it always did** [P], inside a place or out: someone paid for it. **Natural** blocks (a
   tree that grew, stone in the ground) drop as they always did, so logs for a recipe are still cut from trees.
4. **A Plan build pays per cell** (below).
5. Crafting, smelting, chests and item entities are untouched. Items made by the mills are real and may be carried
   anywhere; that is production, bounded by the machines' rates, not conjuring.
6. Tools and anything outside the three classes cost what they always did.

**The decision.** `places::materials::class_of(block) -> Option<Material>` names the block's class, and
`places::free_here(world, cell, block) -> bool` is `class_of(block)`, then `places::boons::class_free_at` at the cell's
column with the world's turn (built in S1, with `Material`, `Boons.free` and `place_boons`), and false in Creative or
with pace 0. It is also false in a `--no-lend` process (BRIDGE, review of C3; §15). The free decision is made once, before any placement taker is called, and a free placement calls no taker
[D] (S3 spec check, 2026-11-18).

**Free provenance.** The chunk's player-placed bit (`Chunk.placed`, read through `World::is_placed`) says only that a
player placed a block, not whether it was paid for. Free provenance is a second bit per cell. In memory it is
`World::free_cells`, a map from chunk position to a 4,096-bit mask (64 `u64`, the shape of `Chunk.placed`), held only
beside a held chunk and only on placed cells. On disk it is part of that chunk's own file (§11.2, "Chunk records"),
so a chunk's blocks, placed bits and free bits are written, and read back, as one unit, and no save, however it is
cut short, can bring back a free block without its bit (§11.2, "Interrupted saves"). It names nobody, so it survives
save, a Keep checkpoint and restore, a handover and world export. It is authority state: a joined client's world
holds none, and no client predicts a free cell's yield (a break's yield is the authority's,
`break_drops::break_yield`). Evicted chunks count as held: the map is keyed by chunk position on `World`, eviction and
restore leave it alone, and `discard_column`, `remove_chunk`, `retain_sections` and `clear` drop it, `remove_chunk` only when it really removes a live
chunk (a mask beside a chunk it leaves held, an evicted one, is kept) [D] (S3 spec check, 2026-11-18; S3, review of C3,
2026-11-18). The rules:
- **set** by the free-placement writer right after `World::place_player_block_as`, on every path that places free:
  the local placement arms and a Plan build's free cell (both through `place_player_block_as_deciding`), and a joiner's
  accepted edit (Mirror and Strict), whose site is `apply_edit_world`'s placed branch, after `set_block`,
  `set_placed` and `record_author`. A door's two
  halves always carry the same bit: the local door arm and Strict's `serve_strict_door_place` mark both cells from
  one decision, and a Mirror `DoorUpper` half copies the bit of the bottom half below it (§11.3);
- **cleared** by the placement writer for a paid placement (it sets or clears the bit right after `set_placed`;
  `World::set_placed` itself does not touch it [D] (S3, after C3, 2026-11-18)) and by `World::set_block`
  wherever it writes air or a fluid, whether or not its `edit` flag is set, so every write that empties a cell, by any
  path, clears it. `worldedit::write_cell` (an operator write) clears the bit on every cell it writes, whatever the
  block. Growth (`growth::advance_saplings`) clears placed, author and free explicitly on each cell it writes.
  `World::set_block` also clears it when it writes `FIRE`: a flame consumes the block it is written over, and a
  free plank must not carry its bit while it burns [D] (S3, review of C3, 2026-11-18). A free bit on a cell whose
  block some other non-air write swapped is kept, and that is accepted, because apart from fire only transformations
  do that [D] (S3 spec check, 2026-11-18);
- **kept by a transformation.** A transformation changes a block in its cell without removing it: a meta-only change
  (a door opening), or an accepted use whose kind changes a solid block into another solid block in place, which in
  the engine today are exactly `UseKind::TapRubber`, `Till`, `Salt` and `GrowCrop` (`UseKind::transforms_in_place`
  in `use_edits`, a new pure predicate, tested over every kind). It is not a new placement: it keeps the cell's
  placed bit, its author and its free bit. The local arms already do this (they write through `World::set_block`,
  which touches none of the three); the joiner path does not today, because `HostedServer::apply_edit_world` calls
  `set_placed` and `record_author` for every block-changing joiner edit. S2 gives `apply_edit_world` the edit's use
  kind and judged verdict (moved from S3 by the early S2 review, 2026-11-17; S3 adds the free bit to what it keeps), and
  skips both calls only for a transformation whose verdict is `Legal` or `Drift` (the
  server's own judge agrees the use explains this change from this cell). Any other verdict keeps today's
  `set_placed(true)` and author: a Mirror use judged `Impossible` still lands (it is log-only), and a modified client
  that tags, say, air turning into a tapped log must get a placed block, never a natural one a Sawmill would fell. So
  an honest joiner's tap neither marks a natural log placed nor makes the tapper its author, and a free log stays
  free. Strict has no use-tagged edit today (a use's edit pauses a Strict session, as the `strict_edits` module note
  says); when one is added it goes through the same skip;
- **carried** to the new cell by `piston::extend`, `piston::retract` and `falling_blocks::tick_falling_blocks`,
  exactly as they carry the placed bit (and, from S2, the author: §7.5). No classed block falls, so the fall carry is
  unreachable in play; it is kept because it is cheap and mirrors the placed bit, and a pure-function test with a
  forced bit pins it [D] (S3 spec check, 2026-11-18);
- **read** by `break_drops::break_yield` (a free cell yields nothing), by the Sawmill and the Stone Mill (§5.2,
  §5.3), and by the rubber tap. `break_yield` takes the cell's free bit as an input, and every caller reads it before
  the cell is written: the local hand-break arms, the joiner break yield (Mirror and Strict), blasts, fire and any
  other path that drops items from a destroyed block. The As-built paragraph of the step that wires it lists every
  caller [D] (S3 spec check, 2026-11-18).

**A free rubber log yields no tapping product.** A free one is easy to come by: a Plan stamps its Wood cells free
in a free place without anyone holding a rubber log. The check comes before anything is made or taken:
- locally, inside `rubber::apply_tap` (which the game loop's tap arm and the `TestHost` tap helper both call): it
  returns `false` for a free cell, so no Rubber is added, no toast is shown and nothing changes;
- for a Mirror joiner, in `HostedServer::process_one_edit`, beside the `DoorUpper` refusal and before
  `apply_edit_world` and the use settlement: a `TapRubber` use on a free cell is refused (`send_back_refused_edit`,
  `refuse_use`), so neither the copy's product nor the believed path for an unfit product (`settle_joiner_use`) runs.
  The joiner predicted the tap, because its world holds no free bits; it undoes it from its own record
  (`use_edits::SentUses`) when the refusal arrives, as for any refused use;
- a Strict seat has no tap (above).
The cooldown index never holds a free cell, so the cooldown cannot bring it back as tappable, and breaking it
yields nothing (rule 2).
S1 adds the map, empty (§11.2, "Lifetime"); S3 places the first free block and writes the chunk records' free
section. A mask goes with its chunk: it is dropped wherever a chunk is dropped without a save
(`World::retain_sections`, `World::remove_chunk`, `World::discard_column`).

**Plan builds.** A cell's cost is decided per destination cell after rotation (the anchor plus the rotated offset
`plan::tick_build_reporting` already computes), never per anchor:
- at the start, `plan::start_build` locks materials only for the cells whose destination is not free at that
  moment. The material check (`plan::inventory_has_materials`), the survival lock (`plan::lock_materials_for_mode`)
  and the ghost preview's sufficiency tint (`plan_ui`) count the same cells, through one function,
  `places::paid_cells(world, plan, anchor, rotations)`;
- each cell is decided again when it is placed. A cell free at that moment is placed free: marked, nothing consumed,
  and any item locked for it stays locked. A cell not free is paid from `locked_materials`. A cell not free with
  nothing of its block left locked is skipped as a Commons-refused cell is, so a place that slips mid-build never
  conjures a block;
- **a cell that already holds exactly the planned block is settled by the standing block's own free bit, and is
  never written again** [D] (S3, review of C3b, 2026-11-18; this supersedes C2h's "containers only"): a block that
  carries the free bit consumes nothing; a block that does not consumes one locked unit of its material when a unit
  remains. The decision made now (the Place may have slipped or lifted since) is NOT read for a settled cell: the
  bit says what was paid for that block. A lit twin counts as its unlit block (a lit furnace where the Plan stamps
  a furnace). One rule, three settlement points: a Works block (before any guard for a new write), a container
  (before the container guard) and any other block (at the point the stamp would have written it, after the
  guards). So a build resumed after an interrupted save pays each paid cell exactly once and refunds nothing for a
  block that stands, whichever bits the lost session set;
- **a restore presettles every cell that already stands, before anything can spend or return its unit** [D] (S3,
  review of C3c, 2026-11-19): at every restore, once the chunks and the record are in and before any tick, edit or
  cancel, each build that holds its own materials walks its remaining cells (the cursor to the end) at their stamp
  destinations. A cell standing exactly as designed (a lit twin counts as its base) is presettled: with no free bit it
  debits one unit of its material from the lock if a unit remains; with the free bit it debits nothing. The
  presettled cells are kept in a runtime set, never saved. No guard (Plot, Commons, `plan_skips`, Hearth, stored
  items) is asked: nothing is written, so they have nothing to protect. A save writes the lock with the debits of
  the presettled cells still standing ahead of the cursor added back, so the next restore derives them again and
  none is debited twice. When the stamp reaches a presettled cell it settles it with no further debit and drops
  it from the set. A presettled cell broken or replaced before then has left the set AT ONCE [D] (S3, review of
  C3r, 2026-11-19): any write that changes the block at its destination (to anything but the planned block's lit
  twin), or its free bit, retires the entry in the world's block-write funnel (`World::set_block`, which every
  writer reaches: a break, a piston, a blast, a fall, a fire, an operator's edit, a received change, the stamp).
  Its debit is permanent, so another block that comes to stand there later (a different paid plank a sticky piston
  pushes in, one placed by hand) is not the plank the debit stood for, and the stamp decides the cell as any
  other. The read-time check (`presettled_stands`: the planned block with the same bit) stays as defence in depth,
  for a writer that bypasses the funnel (below). A cancel refunds the lock as it stands (the presettled debits are
  already taken). The stamp-time settlement above stays for a cell that was not standing at the restore (a match
  placed by hand since). So with a mixed cut (some chunks new, some old, the anchor old) an earlier cell left as
  air can no longer spend the unit a later standing paid block stands for, and a guard can no longer refund a
  paid block that stands;
- what is still locked at the end comes back with the leftovers (`plan::spill_leftovers`), and `plan::cancel_build`
  refunds what is still locked: exactly the paid cells not placed. What does not fit the bag is returned to the
  caller, which throws it through `plan::spill_leftovers` once [D] (S3, review of C3b, 2026-11-18);
- **the plaque is the Tier 2 plaque again** [D] (S3, review of C3c, 2026-11-19): it is written by the paid writer and
  drops one Mason's Mark (`ARCHITECT_PLAQUE`) whatever the build cost. It converts to nothing (no recipe, fuel table or
  Barter table names it) and there is one per completed build, so a wholly free Plan's plaque is no way to farm
  anything. This supersedes C3c's rule that a plaque took the free bit of the cell it replaced (and its per-cell
  bit tests); the review of C3b's "free build plaque" finding is closed by this decision;
- **a build already under way at an anchor refuses a second start there** [D] (S3, review of C3b, 2026-11-18):
  `plan::validate_placement` returns `BuildUnderway` before any material is taken, so two seats confirming one
  anchor before the first stamp cannot replace the first build's locked materials;
- **the ghost asks only for what the destination costs** [D] (S3, review of C3b, 2026-11-18): Inspect's "Place in
  world" is offered whenever the player holds the Plan, and lists the Plan's contents, not a price; the ghost quotes
  `places::paid_cells` for the place it is over (`plan::ghost_price`) and the confirmation enforces that list
  (`plan::ghost_confirm`); a Builder commission's site pick quotes the commission's own list. A cell is drawn where
  the stamp writes it (`plan::stamp_destination`, the one destination function);
- **the ghost's price is current, for every seat** [D] (S3, review of C3c, 2026-11-19): `plan::ghost_frame` computes the
  placement check, the quote, the sufficiency and the tint in one call per frame for every seat, so a Place that
  slips under a ghost held still changes the price with the tint. The quote is kept on the seat (`ghost_quote`) and
  drawn under the ghost's keys for the ghost's whole life (no expiry). It is the INITIAL LOCK, labelled so ("Locks at
  the start: 3x Stone."): stamp-time changes and protected skips can lower what is finally used. The Auto panel keeps
  the quote it showed, and `plan::start_quoted_build` compares it with the destination's list at the debit: a list that
  changed is refused (`BuildStartError::PriceChanged`, nothing taken) and the panel re-quotes and asks again;
- **a guide opened by the confirmation uses the stamp's destinations** [D] (S3, review of C3c, 2026-11-19):
  `build_guide::BuildGuide::for_stamp` lays its first layer at `plan::stamp_origin` (one above the anchor), so every
  cell is checked where the stamp writes it, and its "go and gather" list (`build_guide::gather_list`) counts only the
  paid destinations plus one of each block kind a free cell needs in hand (a hand that holds none places nothing free);
- **a settlement writes nothing and changes no authorship** [D] (S3, review of C3c, 2026-11-19): the exact-match
  settlement does not call `note_author` and does not touch the seen set, so a reload's replay over blocks the
  starter placed by hand makes no Built deed (a hand-placed block keeps the deed its own placement earned, this run or
  not at all), and another player's replacement keeps its own author;
- **a commission claims its site before any material is taken** [D] (S3, review of C3c, 2026-11-19):
  `builder::confirm_commission_site` refuses a site where an anchor exists or another commission's Builder is already
  headed (`CommissionRefusal::SiteTaken`, the same refusal as a self-build's `BuildUnderway`) before the debit. A Builder
  drives only its own anchor (a commission's credit, the same commissioner, design and turn: `anchor_is_commissions_own`);
  one that arrives and finds another build's anchor refunds its commission in full through the refund path
  (`FailureReason::SiteTaken`) and stands down. A commission refund counts the actual remainder (`add_item`'s returned
  stack plus any units beyond the attempted stack), and a FREE block standing at a commissioned cell is reported once to the
  commission's refund path (`BuildStep::skipped`), so its unit comes back; a PAID block standing there keeps the
  commission's unit, as in a self-build;
- **determinism** [D] (S3, review of C3c, 2026-11-19): `cancel_build` sorts the locked stacks by block id before filling the
  bag (which material takes the last slot never depends on a saved order), and `power::recompute` emits changed cable
  visuals in cell order;
Which cells were paid is therefore saved by what already exists: a placed cell has free provenance or not, and the
unplaced paid cells are the anchor's `locked_materials`. `ConstructionAnchorData` gains no field: it sits nested in
the middle of the save, and growing it would shift every later byte. An NPC Builder commission (`builder.rs`,
client-only, `builder_credit` set) never places free [P].

**As built (S3, step C3b): a Plan pays per cell.** [D] (S3, C3b, 2026-11-18). `places::paid_cells(world, plan, anchor,
rotations)` (`places/hooks.rs`) counts, at each rotated destination (`anchor + (rx, 1 + ry, rz)`), only the cells for
which `free_here` is false. `plan::start_build` locks that list, and `plan::inventory_has_materials` and
`plan::lock_materials_for_mode` take it as their argument (the ghost preview in `game_loop.rs` builds it from the
world, anchor and rotation it is drawing), so the check, the lock and the tint can never disagree; a bag short of the
paid cells is refused with the paid count. `plan::tick_build_reporting` decides every cell again, after the guards for
a new write (the exact Works match, the claim, `plan_skips`, the Commons) and before the write: for a build that holds
its own materials (not one started in Creative, not a commission, which pays for every cell outside the anchor), a
cell free now is written through `place_player_block_as_deciding` with the free bit and takes nothing (anything locked
for it stays locked), a paid cell takes its unit from `locked_materials`, and a paid cell with no unit of its block
left locked (the Place slipped since the start) is skipped at no cost, so nothing is
conjured (C3c: unless the cell already holds its block, which is settled). A free stamp makes no Built row for the starter, as a free hand placement makes none. A resumed build runs
the same decision for each cell it has left, and `cancel_build` refunds exactly what is still locked. Nothing is saved
for the decision (§11.2). A build saved before this step locked every cell, so it resumes with every cell backed.
Tests: `plan_paid_cells.rs`.

**As built (S3, step C3c): the review of C3b.** Every rule below is [D] (S3, review of C3b, 2026-11-18). *Settling.*
`plan::tick_build_reporting` settles a cell that already holds the planned block (or its lit twin, `block::unlit_base`,
`plan::settles_as`) by the standing block's own free bit (`settle_by_standing_bit`: free consumes nothing, paid
consumes one locked unit if one remains); the Works and container settlements read the same function, and a plain
exact match is settled after every guard instead of being re-stamped, so the reviewer's case (two free cells and one
paid, one plank locked, a save cut, a replay with `--no-lend`) leaves exactly one paid plank and no unit refunded
twice. (C3q: a settlement makes no Built row and touches no seen set.) The "paid with nothing locked" skip no longer
applies to a cell that already stands. *UI.* `plan_ui::inspect_place_enabled` is always true, Inspect labels the
counts "Plan contents", and `plan::ghost_price`, `plan::ghost_confirm` and `plan_ui::ghost_price_line` carry the
destination's list. *Plaque, anchor, cancel.* See the bullets above (`BuildUnderway` is a new `PlacementCheck`;
`cancel_build` returns the remainder). *Order and credit.* Material verification and locking run in block-id order
(`lock_materials_for_mode`; a refusal names the lowest short id). A completed build credits the design only if a
cell of it holds its planned block at completion, read from the world (`build_skips` is gone: nothing is added to
the save). *Stores.* `places::protect::holds_stored_items` names every block that holds a player's items (the C2h
list, and a furnace in any lit state, a dispenser, a dropper, a grave, a campfire and a vendor); it is not "what a
blast spills": a blast still deletes the contents of most of them, which predates S3 and is not changed here
(§15). Tests: `plan_review_c3c.rs`, `plan_paid_cells.rs`, `plan_review_c2h.rs`.

**As built (S3, step C3q): the live-play findings of the review of C3c.** Every rule is [D] (S3, review of C3c,
2026-11-19) and is named in the bullets above (the plaque, the ghost's price, the guide, the settlement, the commission's
claim, refund and free match, determinism). *Compatibility exception (Tier 2).* A Plan with NO cells still counts for its
design when completed (`plan::complete_build` counts an empty Plan), though the rule is "only if a cell of the Plan holds its
planned block"; an empty Plan was credited in Tier 2 and is left so, as a documented exception, not an oversight. Tests:
`plan_review_c3q.rs`, with the changed tests in `plan_review_c3c.rs`, `plan_review_c2h.rs`, `use_edits/author.rs` and `power.rs`.

**As built (S3, step C3r): the restore's reconciliation.** Every rule is [D] (S3, review of C3c, 2026-11-19).
`plan::presettle_on_restore` runs last in `save::apply_world_save_state`, which every restore passes (`save::load_world`
and its Keep variant, `save::load_autosave`, the dedicated server's open, the web build's unpack), so the native load,
the dedicated load and a handover's or Keep's import all presettle. It walks the anchors in key order and the cells in
stamp order, skips a build started in Creative and a commission (`builder_credit`: their materials are not in the
anchor, and a commission keeps C3q's free-match report at stamp time), and reads only the standing block
(`settles_as`) and its free bit, never `free_here`. Each presettled cell is a `plan::Presettled { planned, free,
debited }` in `World::presettled` (keyed by the anchor; cleared by `start_build`, `cancel_build`, `complete_build`,
`World::clear` and the next restore). `ConstructionAnchorData` gains no field; no save, wire or protocol number moves.
`plan::tick_build_reporting` looks a cell up in the set first, before the Works and container settlements and every
guard: one still standing as presettled (its block or the lit twin, with the same bit) is settled with no debit (a
Works block still gets `ensure_device_and_record`), and the cell leaves the set either way. Every save builder writes
its anchors through `plan::anchor_for_save` (`save::build_world_save`, which the handover pack uses, `save::save_world`,
`save::autosave_world_with` and `GameServer::encode_world_dat`), which adds back one unit for each debited cell still
standing as presettled. (C3r read "broken or replaced" lazily, at the stamp and at a save, and claimed an identical
replacement costs nothing across saves. That was wrong, review of C3r BLOCKER 2: a mined cell refilled by a different
paid plank looked untouched at the next clean save, so its unit was added back beside the mined item. C3s retires on
write, below.) Tests: `plan_cut_matrix.rs` (120 combinations on real files (C3s: every unit conserved or lost, eight losses named in §15, none made); the review's finding 2, a foreign Plot restored by the cut; every restore site and the
add-back; the finding 11 pin, §15), C4's mixed-cut replay in `chunk_records.rs` (no longer ignored), and the two
replay tests of `plan_review_c3c.rs` and `plan_review_c2h.rs`, which now read the lock after the first two cells and
every destination's block and bit.

**As built (S3, step C3s): the review of C3r.** Every rule is [D] (S3, review of C3r, 2026-11-19).
- *Retire-on-write.* `World::set_block` (the one funnel: no writer outside world generation and the whole-section
  inserts of a load or a stream-in puts a block in a held chunk any other way) retires a presettled entry whose
  destination it changes to anything but the planned block's lit twin, and `World::set_free_cell` /
  `clear_free_cell` retire one whose bit changes (`World::retire_presettled`; the check is one `is_empty` on the set
  unless a build has presettled cells). Writers left uncovered, all of them read by `presettled_stands` instead: a
  whole section replaced at once (`insert_chunk`, `insert_chunk_with_free`, a column generated or streamed in), and a
  section dropped (`remove_chunk`, `retain_sections`, `discard_column`); none of them changes a held block of a
  presettled cell during play. Tests: `a_piston_pushed_replacement_cannot_revive_a_mined_cells_debit` and
  `a_replacement_placed_by_hand_cannot_revive_a_mined_cells_debit` (`plan_cut_matrix.rs`: the review's exact
  sequence, then the by-hand variant, on real files, counting the lock and the reopened bag).
- *Keep reconciles once.* `authority_checkpoint::restore` undoes the load's presettlement (`plan::unpresettle`),
  drops the chunk sections the checkpoint does not bind, puts the layout's empty ones back and presettles again
  (`plan::presettle_on_restore`) from the saved lock, so a paid plank in an unbound older file is never debited
  and then removed with its file. Test: `a_stale_chunk_file_under_a_live_empty_section_restores_empty`
  (`authority_checkpoint.rs`).
- *Profile export.* A size refusal of any listed world refuses the whole `.axeprofile` export, naming the world,
  before the download bridge is called (`world_archive::profile_repack_failure`, the one decision, with the Plan
  author refusal; any other re-pack failure still skips the world and says so). Test:
  `a_size_refusal_refuses_the_whole_profile_export_naming_the_world`.
- *Canonical anchor rows.* `save::build_world_save` (the manual save and a handover's capture), the web `save_world`
  and `autosave_world_with` call `WorldSave::sort_unordered_rows` as the server's `world.dat` already did. Test:
  `two_equivalent_worlds_with_their_anchors_inserted_in_opposite_orders_save_the_same_bytes`.
- *The matrix is the real thing.* The stamps and the completion run through the machine phase (`GameServer::tick`,
  so the plaque and the leftovers' spill are production's), the dedicated server opens with one local seat whose bag
  the save restores, and the units are counted from the reopened bag, the ground items and the cells. The 24 rows
  that select mining with an old outside chunk mine nothing and say so in their name. The restore-site test also runs a
  handover successor (`handover::checkpoint::tests::a_handed_over_plan_is_presettled_by_the_successor`) and a Keep
  restore (`a_successor_and_a_keep_restore_presettle_a_handed_over_plan`).
- *Two interrupted-save exceptions, no mechanism (the stop rule), listed in §15:* a piston-displaced paid plank
  (pinned by `a_piston_displaced_paid_plank_and_a_cut_save_make_two_from_one_known_limit`) and a failed chunk write
  beside one that succeeds.

**Every site that takes or checks a placed block** asks `places::free_here(world, cell, block) -> bool` (above), and passes the answer through reservation, prediction, execution and
recovery, not only to the final take, or the client, the joiner shadow and the Strict window disagree:
- client: `PlayerSlot::take_placeable_for`, `PlayerSlot::take_block_for`, `GameState::take_for_placement`
  (`strict_edits.rs`) and the refill layer (`Inventory::take_placeable_from_hotbar` and `take_block_from_hotbar`), with
  auto-refill, and the off-hand (`take_placeable_cell`, which never auto-refills); a free placement calls none of them;
- Mirror shadow: `joiner_inventory::check_placement` and `check_placement_hand` (log-only, as built) take nothing
  for an accepted free placement and one block for any other, exactly as the client did (§11.3);
- Strict: `strict_edits::place_window` on the client's staged copy and on its live window, and on the server in
  `serve_strict_edit`, which makes the decision before the boxed closure and moves it in; `place_window` and
  `joiner_inventory::check_placement(_hand)` take the decision as an argument; compound doors (`strict_doors::place_door_joined`, which runs `place_window` on a staged copy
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

**As built (S3).** Local seats and the authority decide free provenance at the destination. Mirror and Strict claims use §11.3. Plans lock paid cells and settle or stamp by the rules above; chunk records preserve the provenance of every standing free block.

### 6.3 From fear (`safe`: stage Hamlet or above)
- **No night spawns in the place.** `spawning::tick_mob_spawning` reads `world.places` and checks every candidate
  including each hyena pack member's own offset. The pure skip checks `places::boons::safe_at(&world.places, x, z)`.
  Raw player positions still anchor spawns. Day wildlife, the hideout replenisher, active raid waves, trial arenas,
  authored mobs, `/spawn` and `sim_mobs::population` keep their spawn rules. Hostiles already inside stay there.
  [D] (S4 spec check, 2026-11-18)
- **Hostiles leave bodies in the place alone.** `places::boons::targetable_pos` uses the body's floored column and
  returns `species_ai::ABSENT_PLAYER` for a protected body. The standalone brigand pre-pass and generic `mob_ai`
  use the filtered targets. `GameServer::mob_targets` composes the same check with spawn protection on lent and
  dedicated worlds. Prey flight reads raw positions. Hostile species such as bears, hyenas, polar bears and sharks
  use the protection flag in `MobBodies`, populated by both standalone and authority builders. A hostile loses a
  protected target at its next step. Bees, goats, wolves, pets and prey keep their behaviour. [D] (S4 spec check, 2026-11-18)
- **Striking a hostile opens the body to hostiles for 200 ticks.** Damage from melee or an owned projectile records
  `struck_hostile_tick` on the body. The same window applies to targeting and contact. The body's other place
  freedoms continue. [D] (S4 spec check, 2026-11-18)
- **Hostile contact is skipped for a protected body.** Check the body's current position at contact. Standalone
  checks `combat::tick_mob_attacks`. A lent server checks before building `HostileContacts` for each local seat.
  The joiner path checks before `hostile_melee_tick`. Species hits with Hostile causes check `land_hit_on_joiner`
  and the local seat's `SimEvent::Hit` arm. A skipped hit applies no damage, knockback, armour or shield wear or
  pet revenge. [D] (S4 spec check, 2026-11-18)
- **Raids skip a protected village.** `raid::tick_scheduler_daily` checks the Place covering the village anchor and
  records the roll day even when it skips. A `Warning` raid whose anchor is protected at its spawn tick becomes
  `RaidStatus::CalledOff`. That terminal state clears the warning smoke, refunds the drained treasury and leaves
  reputation alone. The toast says “The raiders turned back.” Active raids continue and their hostiles follow the
  same targeting and contact rules. Scheduling runs on standalone and lending hosts. `CalledOff` appends to the
  saved enum and is drained on its terminal tick. [D] (S4 spec check, 2026-11-18)
- **Dying in the place keeps everything.** The local seat’s death branch in `game_loop.rs` and
  `HostedServer::handle_joiner_deaths` ask `places::boons::safe_at` at the death position once for every cause.
  [D] (S4 spec check, 2026-11-18) Each keeps the answer, the source Place (§3.3: the place itself, or from S9 the Place whose halo
  covers the spot). If it is `Some`:
  - **the inventory and the off-hand are kept and no grave is made.** A safe death bypasses `death::bury` entirely,
    on both paths. Local seats: the death loop in `game_loop.rs` takes the branch it already takes in a
    `keep_inventory` world, which never calls `death::bury`. Joiners: `HostedServer::handle_joiner_deaths` settles
    terminal grants once (`settle_terminal_grants`, as now), skips `death::bury` (so neither the bag nor the off-hand
    is moved and no grave is made), and sends the replacement window (`send_inventory_sync`) carrying the copy's
    **current correction debt** through `effective_window_and_debt`. Keep-inventory and Creative deaths
    outside this rule carry the usual empty correction debt. [D] (S4 spec check, 2026-11-18) The old life's obligations survive the
    death, so a death in a safe place cannot clear them. The bag and the off-hand are both kept; the cursor, crafting
    grid and armour keep the treatment they have today. Outside a safe place an ordinary death is unchanged: since
    0.2.41 `death::bury` puts the bag and the off-hand into a grave of 37 slots (index 36 is the off-hand), and a
    joiner keeps a Plan wherever it is held. In-flight Strict actions are superseded and requests wait for the
    respawn, as on any death. A joiner save written afterwards carries the debt as built (v2).
  - **the body comes back at the source Place's Hearth, not at its bed.** The death sweep stores the destination on
    the body when it dies, `hearth_return: Option<HearthReturn { place: PlaceKey, incarnation: u32 }>` (on the
    `PlayerSlot` for a seat, on the `ServerPlayer` for a joiner; memory only), and the respawn uses that, whatever
    happens to the place during the respawn delay [P]. At respawn, if the Place with that key and incarnation still
    stands and has a Hearth (a village Place with no hearth gives its anchor), the respawn first tries
    `spawn_safety::hearth_respawn_point(ctx, cell) -> Option<Vec3>`, a new bounded search: steps 1 and 2 of
    `safe_respawn_point` round that cell (its 3 x 3 columns made to exist where the caller may load them; the cell's
    own column, then the cells beside it, then the column's top, then the nearest clear column within
    `SEARCH_RADIUS`), returning `Some` only when `is_dry_standing` and `can_stand_exactly` both hold [D] (S4 spec check, 2026-11-18) and `None` otherwise, never falling
    through to the world spawn. On `None`, or when the body died again within 200 ticks of last coming back at that
    Hearth, including a different one (`last_hearth_return_tick`, memory only, stamped at Hearth respawn) [D] (S4 spec check, 2026-11-18), or when the Place is gone, it respawns as today:
    `safe_respawn_point` from its stored spawn, its bed [P]. Both the local respawn and `GameServer::respawn_player`
    take this order. `hearth_return` is cleared at every respawn, on leaving the world and when a joiner's slot is
    released. Clear it and the anti-loop tick at world entry, world exit and joiner slot release. The respawn
    column gate checks the destination actually used. An owning server loads the columns it searches. A lent
    world's streamer keeps the 3×3 ring around the pending Hearth as well as the bed fallback. The dry standing
    search can reach one column past the dead body's anchor at the edge of a village Place.
    [D] (owner, 2026-11-20)
  - **What this means, plainly.** A death inside a safe place, or from S9 inside a Lighthouse's halo, brings the
    body back at that place's Hearth with everything it carried, from any depth (a mine under the place counts, since
    height does not matter, §3.3), and the respawn refills health, hunger and breath as every respawn does
    (`PlayerCombat::respawn`). That is a way home, confirmed by the owner [O] (owner, 2026-11-16; E8). It is what
    the internal name `safe` means here; player copy says "quiet nights" (§12).
  Fall, drowning, lava and starvation still kill. The death screen says “You kept everything you carried.”
  and the body has no grave marker when this rule applies. Pace zero leaves S4 inactive even when a save retains Places. The Place table is preserved [D] (owner, 2026-11-20). Creative reads the frozen Place
  table. The protection requires an alive Place until S9 introduces halos. [D] (S4 spec check, 2026-11-18)

**As built (S4, D1).** The pace guard in `places::boons::quiet_place_at` preserves saved Place rows at pace zero. The
standalone brigand pre-pass and generic AI and the server's target lists hide bodies through `targetable_pos`. Prey flight
reads positions with the existing joiner spawn-protection filter and no Place filter. Both species body builders pass the protection flag to bear, hyena and shark targeting.
Local and server melee and owned projectile hits record a strike only on actual damage to a Hostile. Both paths use
the 200-tick window for targeting and contact. Standalone checks before `tick_mob_attacks`; the lent server checks
before forming `HostileContacts`; joiners check before `hostile_melee_tick`; species hits check in
`land_hit_on_joiner` and the local `SimEvent::Hit` arm. Night spawning checks each candidate and each hyena offset.
The current village anchor governs the daily raid roll and warning call-off. The explicit `CalledOff` settlement refunds
the treasury and shows its note. The terminal drain clears smoke around the anchor recorded at the warning. A
shared campfire stays red while another Warning or Active raid covers it.

**As built (S4, D2).** The local death loop and `HostedServer::handle_joiner_deaths` use the pace-guarded
Place read at the death position. A local `/kill` and a reported joiner death sample the Place immediately.
The seat physics step skips dead seats, and a server caches deaths that precede the Places beat before
stepping it. Local seats skip burial and the death marker. A joiner's replacement uses the folded window
and debt after terminal grants settle. The joined death screen reads its own Place view.
A joined death marker comes from the server's `GraveAt` and marks that cell. A joined death without a grave
has no marker, including an ordinary death with nothing to scatter or with scattered items. [D] (owner, 2026-11-20)
`HearthReturn` records the Place and incarnation at death. The local and server respawn paths check each
Hearth candidate for dry standing and physical clearance before advancing the search or using the bed rule. The lent streamer anchors the Hearth ring while
a return is pending, and `GameServer::respawn_player` checks the column it will use before reviving the body.
A successful respawn consumes the choice and stamps the anti-loop clock only for a Hearth return.
`world_exit::leave_world`, `reset_for_world_change`, `HostedServer::release_slot` and
`ServerPlayer::enter_world` clear the choice and clock. The cached death decision and return fields are left out of the authority checkpoint.

### 6.4 To build big (`crews` at Village, `air` at Town)
`crews` is §8. `air` (the blimp) and the Great Work are the companion spec. Until S8b or S9 reads it, `air` at Town
is a flag only: S8a makes Town reachable (two working Gas Works) but nothing yet acts on it.
**The Great Work acts at Town (Tier 3 S9-3).** A Great Work can be chosen only in a Place at Town, by one of its
people, at a local seat (companion spec §3.3). The blimp does not read `air` yet.

### 6.5 Guests and the freedoms
A guest has the first three freedoms in full (J15). `crews` and `air` are for people of the place (§7).

## 7. Standing: guests and people of the place

### 7.1 What it is
For each Place the world keeps its **members**: rows keyed by `AuthorKey` (a verified npub, or a local seat), each
with the lived day it joined on, the last name the world saw for it (§11.2), and a reserved join number that no rule
or screen reads and that never gates admission or ordering. A player whose key has a row is **of this place**;
everyone else there is a **guest**. It is a yes or no. It has no level and no score, it is held by this world only,
and it is never sent to any other world or service (J21).

A player with no verified key exists only on the local network (a guest sign-in on a guest-open server there) and on
local split-screen seats; play on the local network is the rule in the safeguarding spec, B §7.5 (J26 [O]). A
guest-open server can
be reached only on the local network, or by a signed-in player whose contact operates it (B §7.5), so no player
joins a stranger's server with no key. A player with no verified key and no seat has no key to record, so stays a
guest everywhere. Local seats use their seat key, `AuthorKey::Local(seat)`, in single-player, on a lending host and
`--solo-hosted`, split-screen seats after seat 0 included (they have no verified identity of their own, and need
none here). This standing key is the one §11.3 uses for the guest list and Welcome.

**As built (S2, step B4a and the Welcome, B5a).** The rows are `Member { joined_seq, joined_lived_day, last_name }` and
`Pending { earned, welcomed, gave_day, gave_net, last_deed_lived_day, last_name, seen }` in `places/state.rs`; `seen` is
runtime only (§7.2). `joined_seq` and `Place.next_seq` are written and read by nothing: no rule or screen orders or admits
by them. A standing key is made by `standing_key(Body)` (`places::standing`): a verified joiner's npub, or `Local(seat)` for
a local seat, split-screen seats after seat 0 included, standalone, on a lending host and in `--solo-hosted`. A joiner
with no verified key has none: it makes no row, is never a Welcome candidate, and is a guest of every place. The founder
is of the place at once (`is_founder`); in a village, or in a Hearth place an export left with no founder and no member,
the first player to reach standing is its first member and no founder is made.

### 7.2 How a guest becomes of the place
By **deeds** done in the place. A deed is one of five kinds; doing the same kind twice counts once. Deeds must last:
the two that count blocks are checked at the place's next day mark (§4.5), against what is standing then, with one
exception: a cell another player cleared by hand since it was seen counts as kept (below).

| Deed | Counts when |
|---|---|
| Built | at the day mark, at least 16 blocks stand in the place of which the player is the recorded author and which were paid for (no free provenance, §6.2) **and that this run of the world saw that player place** (below) |
| Tended | at the day mark, at least 8 crops or saplings stand in the place of which the player is the recorded author (planting records the author, as building does) **and that this run of the world saw that player plant** (below) |
| Gave | the player's gift to the Commons Shelves in the place in one day, net of what they took out of them that day, reached 4 items (a Works block filling a Shelf is nobody's gift: no deed hook runs on a machine insert, §5) |
| Feasted | the player held, or was a guest at, a Feast in the place (recorded when the Feast is held, from its shares) |
| Lent a hand | the player took part in a step of a Great Work in the place (companion spec, slice S9) |

Built and Tended count standing cells, afresh at each day mark from the authorship table and the provenance map,
plus the kept cells (below), so free blocks earn nothing, and pulling crops up and planting them again earns nothing
more than leaving them. Feasted and Lent a hand are recorded when they happen.

**Only what this run saw can earn a deed.** Authorship is kept by cell and does not say what block the author
placed, and a save cut short can bring a cell back under the wrong name (§11.2). So a standing cell counts towards
Built or Tended only if it is in that player's **seen set**: cells where `note_author` (below) accepted a
qualifying placement or planting by that player, in that place, since the world was last loaded. The seen set is
runtime state only: it is never saved, never checkpointed, never handed over, and starts empty at every load and
restore. It is kept per pending row, at most 32 cells for Built and 16 for Tended. When a set is full, `note_author`
first drops from it every cell that no longer qualifies (the same test the day mark uses; a kept cell, below, still
qualifies) and then adds the new
cell if there is room; if every cell still qualifies the new one is not added, which costs nothing, since the set
already holds more than the threshold. At the day mark a cell counts when it is marked kept (below), or it is
in the seen set, still holds a block of the kind seen (a paid, player-placed block for Built; a crop or sapling for
Tended), and its recorded author is still that player; a cell that fails is dropped from the set. A cell
in a column the world does not hold at that moment can be neither read nor judged: it stays in the set and counts for
nothing at that mark (and the full-set prune above leaves it too).

**People of a place cannot undo a guest's deed (J13).** Built and Tended count standing cells, with one exception.
Just before an accepted direct edit by an identified player other than the guest (one with a standing key, §7.1: a
break, a harvest or a replacement by hand, by a local seat or a joiner, in Mirror or Strict) changes a cell that is
in the guest's seen set and still qualifies (the day mark's test, above), the authority marks the cell **kept**. At
the next day mark a kept cell counts for that guest, once, whatever the cell then holds, and is then dropped from the
set. That includes a member clearing the guest's cells at the guest's own request, which is accepted: a member
helping a newcomer is the same in spirit as a Welcome (§7.3). A person of the place who clears the cell with a keg
they lit by hand, or sets it alight by hand (§7.5), is the identified actor too, and the cell is kept the same way
[P]. So kept credit covers direct teardown by another player and destruction by a person of the place's hand-lit
keg or flame, and no more: Plan stamps and movement are excluded. Because a member may clear cells at a guest's
request, help reused across different cells can earn a deed with nothing left standing (the same recovered materials
placed again in enough distinct cells, each cleared in turn); that is accepted as cooperation.

**A kept mark, once made, counts once at the next day mark whatever happens to the cell in between.** It is credit
already given, and people of the place cannot undo a guest's deed (J13): the day mark counts it "whatever the cell then
holds". So a piston head, a fall, a Plan stamp or an operator's command that writes into a kept cell afterwards
leaves the mark alone (`forget_cells` drops only unkept entries), and a member cannot take a guest's credit away by
pushing a piston head, landing a fall or stamping a Plan into the cell it cleared. The one thing that clears a kept
mark is the guest's own **paid** placement into that cell (the new block is what counts then, as `note_author` below says:
`Seen::insert` turns the mark into a plain entry). An unpaid placement, a break, a bucket or a use by the guest leaves a
kept mark alone.
Every other change ends the cell's **unkept** eligibility, with no kept credit (a mark already kept is not
eligibility, and stays):
- the guest clearing or changing it themselves (the hook below takes an unkept entry out of the set; a kept mark stays);
- anything with no identified actor: a piston or a fall moving it (the cell it leaves and the cell it lands in both
  leave every seen set at that moment as unkept entries, so movement gives no new eligibility either), fluids, fire spread and a blast
  with no lighter (these three never clear a player-built block in a place, §7.5), growth that turns a sapling into
  a tree (which clears its author, §5.2), a bear eating a crop, a Plan stamp over it (§7.5; a stamp is not a hand
  edit), and an operator's world-edit command (which also takes the cell out of every seen set).
A crop that only grows a stage, or takes bone meal, is still the guest's crop and keeps counting. A transformation
(§6.2) is no clearing and no placement: it calls neither `note_cleared` nor `note_author`, whoever makes it, so the
planter's own bone meal keeps the crop counting too. The hook is
`places::standing::note_cleared(world, cell, by: &AuthorKey)`, called just before the change at every site that
applies an accepted hand edit: the local break path and the other local edit sites `commons_blocks_local_edit`
guards in `game_loop.rs`, `HostedServer::apply_edit_world` for a joiner (Mirror and Strict), the derived removal of a door's other half
(`clear_door_pair`, which takes the accepted actor and calls `note_cleared` before it clears that half; the local door
break does the same for both halves), and the blast and hand-flame sites of §7.5. Pistons, falls, the Plan stamp and `worldedit::write_cell` call
`places::standing::forget_cells(world, cells)`, which runs in Creative too (invalidation is never harmful: a block a
sticky piston moves out and back during a Creative spell must not earn in Survival). `note_author` and
`note_cleared` judge nothing in Creative either, but they do forget the cell they are called for (`forget_cells`, unkept
entries only), so a hand planting there cannot revive a seen cell whose block failed since (a crop a bear ate, then two
free plantings in Creative and a switch back before the day mark: those cells no longer count). §7.5's table gives the outcome path by path. Kept marks are runtime
only, like the rest of the set: never saved, and lost at every load. The tests are
`a_member_cannot_undo_a_guests_deed_by_breaking_it`, `a_member_clearing_a_guests_build_at_their_request_still_counts`
and `machinery_a_guest_sets_off_earns_no_kept_credit`. What follows:
- the **earned** deeds (`earned` in the pending row) are in the save record and survive a save and load for as long
  as their row lasts (expiry and export still remove a row). **Every load discards all unearned Built and Tended
  eligibility, however old**: fifteen blocks placed over several days and still short of the threshold count for
  nothing after a restart, and the guest builds or plants afresh. So a load can delay admission by any amount. No
  progress towards a deed is shown to anyone (§7.4), so there is no figure for a restart to contradict;
- nothing a mismatch between chunk files and the save record leaves can earn a deed, in either direction, because
  after any load the seen set is empty: a cell that came back under a player's name is not one this run saw;
- blocks that stood before the place was founded, or that a piston or a fall brought in, are in no seen set and
  earn no deed. A deed is something done in the place.

**Gave** keeps one running net per pending row, for one day at a time: `gave_day` (the day, `tick_counter /
24,000`, as the day mark counts days) and `gave_net` (an `i32`, changed only by `saturating_add` and
`saturating_sub`). The Shelf hook sits where a Shelf's contents change by a body's window op, after the op has
committed: Mirror's `window_ops`, Strict's `strict_container`, and the local container window, so every inventory
mode and every seat type passes it. For a guest with a standing key (§7.1), each committed transfer:
1. **closes an older day first**: if the row's `gave_day` is not today and its `gave_net` is 4 or more, the Gave deed
   is recorded for that closed day (and `last_deed_lived_day` set); then `gave_day` becomes today and `gave_net` 0;
2. **applies the actual delta**: the number of items that really moved, plus into a Shelf and minus out of one. An op
   that moved nothing, or was refused, counts nothing;
3. a transfer by a guest with no pending row makes one [P] (withdrawals too, so that taking out and putting back
   the same items earns nothing).
The day mark closes every pending row's older day the same way, so a day's gift is judged once and never merged
with another day's, even when the place was empty, and so not stepped, for several days in between. At a day mark
the order is: close older Gave days, count Built and Tended, then admit every row that has reached standing, in key
order.

**The first placement makes the row.** The first accepted placement or planting by a guest with a
standing key that could count towards Built or Tended makes the guest's pending row in that place if it has none: a
paid placement (no free provenance) or a planting of a crop or sapling, inside the place, while the world is not in
Creative, that records the guest as its author. "Paid" is the accepted settlement's own decision, handed to the
hook by the site that made it, never re-derived from the block id: a Mirror placement whose placement check took an
item from the server's copy of the hand, or a planting or a hung print that copy paid for (a sowing tag, a papyrus
reed, the top half of a door whose bottom half paid: the server checks that its own record of the guest's seen set holds
the bottom's cell as an unkept entry, which `note_author` makes only for a paid placement), any Strict placement (both halves of a door), a Plan stamp
whose cell took its block from the locked materials (a commission's held materials count; a build started in
Creative spends nothing and never earns, even after a switch to Survival), and a seat's own placement as the local
arm pays it. An untagged write, bone meal growth, a bucket's emptying, a block the copy did not hold and anything else
place no paid block and plant nothing: they make no row and add nothing to a seen set, though a block a joiner puts
into a cell is still recorded as its. The row starts with no deed earned, `last_deed_lived_day` the lived
day it is made, and `last_name` the guest's current sanitised roster name; the deeds themselves are still earned
only at the day mark. The hook, `places::standing::note_author(world, cell, key, name, free)`, sits beside every
`World::record_author` call that names its actor (it also adds the cell to the row's seen set): the local placement and planting arms in `game_loop.rs`,
`HostedServer::apply_edit_world` for a joiner (Mirror and Strict), and the Plan stamp for the build's starter
(`plan::tick_build_reporting`). Its `free` argument is the placement's own free decision: S2 passes `false`, S3 the
decision it has just made at that site (§6.2), so a free placement makes no row.

A pending row's `last_name` is the guest's sanitised roster name, written when the row is made if the guest is
connected, and refreshed on every Places step at which the guest's body is present in the place (only when it
changed). A row made by a Plan's stamp takes the name the roster shows for its starter at that moment, if the starter is
connected (even standing outside the place; the last Places step's roster, `Places.roster`, runtime only), and an empty
name for a starter who is away or a seat with no roster name; the row is made while its guest is away only by a Plan
cell that lands after its starter has left. An empty name gets one the next time they are seen. Blocks that stood in the place before it was
founded, or came in by a piston or a fall, make no row, since they can earn no deed. When a pending row becomes a member row, the
member row takes its `last_name`.

A guest becomes of the place on reaching `standing_deeds` different kinds. Default **2**. An operator may set 1 to 4
[D] (delegated to this spec by the owner, 2026-11-16) (`--standing-deeds`, `AXENSTAX_STANDING_DEEDS`, or the hosting
panel); it is a server policy, not world state. The
founder is of the place at once. In a village place, and in a Hearth place whose founder and members an export
dropped (§11.2), the first player to reach standing there is its first member; nobody becomes its founder. Standing
can be reached at a day mark while the guest is away (Built and Tended are counted from what stands and what this run saw): the new member
row then carries the name the pending row last saw.

The world keeps, per place, a pending row for each guest who has done a deed, a Shelf transfer, or a placement or
planting that could count towards Built or Tended there, or been welcomed (§7.3) (§11.2): the kinds earned, whether they were welcomed, the
Shelf day and net, the lived day of their last deed and the last name seen. A row is removed when the player becomes
a member, and dropped when 30 lived days pass with no new deed (`lived_day.saturating_sub(last_deed_lived_day) >=
30`; a row made by a transfer, a placement or a planting alone counts from the day it was made).

**As built (S2, step B4a): Built and Tended.** The pure core is `places/standing.rs`: `Seen` (the seen set and
its kept marks, on `Pending.seen`; its `PartialEq` is always true, so a table that was saved and loaded still equals
the live one), `DeedKind`, `CellFacts`, `note_placed`, `cell_cleared`, `forget_cell`, `refresh_name` and
`day_mark_deeds`. The hooks that read the world, `note_author`, `note_cleared`, `forget_cells` and `refresh_names`, are
in `places/hooks.rs` and re-exported from `places::standing`, so the spec's path holds. `Pending.earned` holds the kinds
as bits in the table's order: Built 1, Tended 2, Gave 4, Feasted 8, Lent a hand 16 (Gave and Feasted are B4b's, Lent a hand S9's).
`step_place` runs `day_mark_deeds` right after `take_day_mark`, with `StepCtx.standing_deeds` from
`places_phase::standing_deeds` (the operator's setting, below). A cell is read through
`StepReads::cell_facts` (its recorded author, and whether its block is a paid player-placed block, a crop or a
sapling); a kept cell counts before anything is read. A kind already earned takes no more cells. A guest who makes a
paid placement into a cell that is marked kept clears the mark (the new block is what counts). `note_author` writes a name only into a row
it makes (never blanks one); `places::hooks::refresh_names`, called at the end of every `places_phase::run` with the present bodies'
standing keys and roster names, refreshes member rows as well as pending rows. The hooks do nothing with no pace or in
Creative (except that `note_author` and `note_cleared` forget the cell in Creative), and `note_author` makes no row in a Removed Place. Free provenance is S3's, built in C3: `cell_is_free` reads `World::free_cells`. The sites: the local placement, planting, hang-print and door arms (`note_local_author`),
the local break arm, a door break's other half, the bucket fill and empty arms, the Latent Print lift and the eraser
(`note_local_cleared`), `apply_edit_world` (before `set_block` for `note_cleared`, after `record_author` for
`note_author`; both skipped when `keeps_author` holds, and `note_cleared` needs a standing key), `clear_door_pair` (now
told the accepted actor), the Plan stamp (`forget_cells` for a cell it stamps, `note_author` for the build's starter with
no name; the plaque only forgets), `FireSystem::ignite`, `explosion::resolve_blast`, the piston, falls and
`worldedit::write_cell`. The hand strike clears the struck block in `ignite` itself, with the striker's key in hand, so
one `note_cleared` there covers a seat's strike and a joiner's; the flame that burns out later calls nothing. In a
blast, each cell it clears calls `note_cleared` when the lighter is of that cell's Place (the keg's own `spares` test)
and `forget_cells` otherwise, a consumed centre keg of a guest's or an unlit-by-hand blast included.

**As built (S2, step B4b): Gave, Feasted and `standing_deeds`.** The pure rules are in `places/standing.rs`
(`note_gave`, `note_feasted`, `close_older_gave_days`); the world hooks, in `places/hooks.rs` and re-exported from
`places::standing`, are `note_shelf_transfer(world, cell, key, name, day, delta)`, `shelf_delta(kind, before, after)` and
`note_feast(world, cell, guests)`. The Shelf hook is called after the op has committed: Mirror's `window_ops::serve_container`
(delta from the real container before and after, over `real_pre` and `r_after`), Strict's `serve_strict_container_click`
(after `replace_with`, so a contested op that commits nothing counts nothing) and the local chest arm in `game_loop.rs`
(the Shelf's item count before and after each click of the frame, inside the click loop, through
`GameState::note_local_shelf`: two one-item transfers in a frame are two, and a frame whose transfers cancel still makes the
row and closes the older day). The delta is the
change in the Shelf's item count, so a move of nothing, a refused op or a swap of two equal stacks is 0 and makes no row. A
delta of 0 returns before anything else, so no row is made and no day is closed. Only a guest with a standing key is
noted (a founder, a member, a Removed Place, Creative and no pace do nothing). The day mark's older-day step closes every
pending row's `gave_day` the same way (`gave_day` becomes the day, `gave_net` 0). Recording Gave, or Feasted, for a kind
already earned changes nothing, `last_deed_lived_day` included: a kind counts once. Feasted is recorded when the Feast is
held, on the holder and on every player in `Feast::shares` (a guest who received nothing, because the stack was too small
to go round, is not recorded): `hosted_server/feast.rs` for a joiner's feast (the holder's slot and each share's slot,
through `HostedServer::standing_of_slot`) and `GameState::use_feast_table` for a local seat's (a seat by its key and
roster name; a joiner by its server slot). A local Feast's joiners, for the shares and for these keys alike, are the one
list `HostedServer::feast_joiners` gives: the server's own living bodies in the world now (`is_present_and_alive`, the
test the hosted Feast filters on), never the host client's render snapshot, which can still list a joiner who left in
the tick; a joiner who left has neither a share nor the deed. `standing_deeds` is `Places.standing_deeds`, a runtime field of the Place
table that is never saved and starts at the default 2 on every load: the authority writes it into its world at the start of
every tick, as it does `creative` (which `GameState::set_play_mode` and the `/gamemode` built-in also set at once, so a frame action between a switch to
Creative and the next fixed tick, a Feast or a Shelf transfer, judges its deed in the new mode) (`GameServer::sync_places_creative` for an owning server, from `GameServer.standing_deeds`;
`GameState`'s tick for a standalone game, a lent world and a `--solo-hosted` world, from `GameState.standing_deeds`, and into
a `--no-lend` host's own server). `places_phase::standing_deeds` reads it, 2 for any value outside 1 to 4. Every native entry
point starts its policy from `--standing-deeds N`, else `AXENSTAX_STANDING_DEEDS` (the command line wins; an empty
environment value is unset, as `AXENSTAX_PACE`'s is), through the one parser `server_main::standing_deeds_from`; a value
that is not a whole number from 1 to 4 is an error naming the flag, handled as each entry point handles its other bad
launch values. The dedicated server (`--server`, `server_main::standing_deeds_choice`) refuses to start, as a bad `--pace`
does. The desktop client, which is the standalone game, a lending host, a `--no-lend` host and an online host, has no `--pace`;
it handles a bad value as it does a bad `--solo-hosted` launch: logged, printed, exit code 2, before a window opens
(`launch_standing_deeds`, handed to the `GameState` by `App`). A Keep (`keep_world.rs`) refuses to open its world
(`EXIT_WORLD`), as a bad `AXENSTAX_PACE` does, before anything is read or written. Android has no command line or
environment to read: it starts at 2.
The hosting panel (`lan_ui::draw_host_panel`; an online host, which has no room code and so no such panel, gets a one-row
panel of the same control, `draw_online_host_panel`) holds the host's choice as a number with a step down and a step up, and
is a runtime override of what the launch asked for. The panel has no other choices and nothing it shows is saved, so the choice
is runtime only: it starts from the flag or the environment (else 2) in every session.
An export and a save carry none of it.

**As built (S2, review of B4a): the deed accounting.** `apply_edit_world` takes `deed: bool`, the accepted
settlement's decision, and calls `note_author` only when it is true (the block is recorded as the joiner's either way).
Mirror makes the decision before the world half: `settle_joiner_placement` (the placement check took an item) and
`settle_joiner_use` (a Sow, PlantPapyrus, HangPrint or DoorUpper use that the copy paid, `Settled.paid`, with a `Legal` or
`Drift` verdict); Strict passes true for a placement and both halves of a door. The Plan stamp calls `note_author`
after taking its block from the locked materials (`paid`), or for a commission (`builder_credit`), and passes the
starter's name from `Places.roster`. `Seen::forget` (used by `forget_cell`) drops an unkept entry only; `forget_cells`
guards on the Place table alone, so it runs in Creative. Construction anchors (`sim_machines::tick_construction`) and
the piston pass (`piston::collect_piston_positions`) run in cell order. Both break arms of the local door cleanup
read the preflight's `door_other`. Tests: `forgetting_a_cell_drops_an_unkept_entry_and_leaves_a_kept_mark`,
`plans_that_stamp_on_the_same_tick_do_so_in_anchor_order`, `pistons_are_collected_in_cell_order`, and the Mirror, Strict,
Plan, Creative and kept-mark tests of `test_integration/places_deeds.rs` and `use_edits/author.rs`.

**As built (S2, review of the B4 fix steps).** A Mirror door's top half earns its deed only when the cell below it is in
the same guest's seen set as an unkept entry (`places::hooks::seen_unkept_by`, read in `settle_joiner_use` after the
use's own settlement): that entry exists only because the bottom half's placement was paid, so a bottom placed from a
slot the copy does not hold, or another player's lone bottom, gives its top half no deed (the half still lands and is
authored). `/gamemode` sets `world.places.creative` itself, as `GameState::set_play_mode` does. In Creative `note_author`
and `note_cleared` call `forget_cells` for their cell. `Seen::forget`, not `remove`, is what the guest's own clearing of a
cell does (`cell_cleared`): a kept mark is left alone, and only a paid placement into the cell clears it. Tests:
`a_door_top_half_earns_only_through_a_paid_bottom`, `gamemode_sets_the_places_creative_flag_at_once`,
`a_creative_planting_does_not_revive_a_failed_seen_cell`,
`a_guests_own_break_or_bucket_leaves_a_kept_mark_and_only_a_paid_placement_clears_it`,
`the_places_step_fills_the_roster_for_a_starter_outside_every_place`, the two owed-protection gate branches in
`hosted_server/c3d_owed_protection_tests.rs`, and `a_local_feasts_guest_list_is_the_servers_living_joiners_offset_past_the_seats`.

### 7.3 Welcome (J13)
A person of the place may **welcome** a guest who is present: the Hearth window (§11.3) lists the present guests by
name, each with a Welcome button. A welcomed guest needs **one deed fewer** (never fewer than one). One welcome per
guest per place, recorded in the guest's pending row; any member may give it; it cannot be taken back; there is no
way to un-welcome, vote, block or remove. Removing a player is the operator's job (kick and ban, as built). The
authority decides every welcome; the client never predicts one (§11.3).

A guest already welcomed in a place is **not listed** there, so every listed guest has a working button. A welcome
makes the guest's pending row if it has none: nothing earned, `gave_net` 0, `gave_day` today, `last_deed_lived_day`
today's lived day (the 30-day drop counts from the day the row was made, as for a row a transfer makes) and
`last_name` the guest's sanitised roster name; an existing row keeps its timestamps and its earned kinds, and only
`welcomed` changes. **A welcome never admits by itself:** it makes one deed enough, never none (`deeds_needed` is
never below 1), and admission stays at the day mark (§7.2). With standing off (no pace, or Creative) no welcome
lands and the window's `may_welcome` is false.

**As built (S2, steps B5a and B5b): the Welcome.** One decision, `places::hooks::welcome` (§11.3 gives its path, wire and
window). `deeds_needed(standing_deeds, welcomed)` is `standing_deeds` less one when welcomed and never below 1, so the usual
two become one and an operator's 1 stays 1. The row a Welcome makes and the rule that a welcomed guest is not listed are as
written above; a second Welcome for the same guest in the same place is refused with the one note, "That traveller isn't
here now.", the same note as for a guest who has gone. A Welcome changes nothing about admission except the number of kinds
needed, and admission is still made only by the day mark's step.

### 7.4 How it shows (J10)
- **The Hearth's roll.** The Hearth window (a village's hearth's too) has a page "People of this place" listing
  members alphabetically by the name shown (never by seniority), with no numbers: by their current roster name when
  they are present, else by the last name the world saw for them, else "a traveller" (a member the world has never
  seen by name) [P]. Guests are not listed on the roll. A local seat with no roster name takes its seat label where
  more than one seat shares the screen (see the greeting bullet's As-built paragraph, "Split-screen names").
- **Villagers greet.** Where villagers exist, a villager within 6 blocks of a member, at most once per villager per
  world day, shows a speech line "Good to see you, <name>."; a guest gets "Welcome, traveller." No such line exists
  today: the lines, the cooldown and drawing them over the villager are new client presentation, run from the member
  bit the client is told (§11.3). It needs no villager on a dedicated server (J20).
- **The player's own sign.** On becoming of a place: one toast, "You are of this place now.", and the Hearth lights.
- Nothing floats over a player's head, nothing is shown on the roster or the inspect view, and a guest carries no
  mark.
- No progress towards a deed is shown to anyone: no count, no bar, no hint of how near a guest is.

Every surface in this tier that shows a name against a person is this list, and none of them carries a number:
1. the Hearth roll (above);
2. the present-guest list in the Hearth window (§7.3, §11.3) [O];
3. the villager greeting, "Good to see you, <name>." (above) [O];
4. a Work's plaque, the deed list (W §4.2);
5. the keepsake Ribbon's "from <name>" (W §4.3) [O].
The owner approved names on the roll and the plaque, and approved the other three (owner, 2026-11-16). The roll
is a membership list of a place, the same kind of fact as a name on a door; none of these is a score. §12 records
them as a revision of "never shown per person".

**As built (S2, step B5b): how it shows.** The rules are pure in `standing_show.rs`; the client's passes and its drawing
are in `standing_show_game.rs`. All of it is client presentation: it changes nothing in the simulation, saves nothing and
sends nothing (`PlaceView.you_are_member` was already on the wire, §11.3).
- **The greeting.** `greetings(seats, villagers, place_of, member_of, greeted, day)`. The villagers are
  `crew_mood::crew_villagers` (the real ones, or a joiner's mirrored ones), under crew mood's cap (the nearest 24), looked at
  every 10 ticks. A villager greets a living local seat's body within 6 blocks (3-D distance, 6.0 counts as in), at most four
  greetings a pass. The villager's Place is the one whose footprint holds it: the authority's table for a local seat
  (`places::boons::live_place_at`), the `PlaceState` views for a joined one (`places_client::standing_view_at`). A villager in
  no Place, or in a world with no pace or in Creative, says nothing and spends no cooldown. The line is "Good to see you,
  <name>." when the seat has a member row in that Place (the table for a local seat, `you_are_member` for a joined one) and
  "Welcome, traveller." otherwise (a guest, a keyless joiner, anyone not a member). The name is the seat's own shown name,
  sanitised (`display_text::sanitise`, 32 characters): a local seat's roster name when the game holds a `HostedServer`, a
  joined seat's own signed handle (`RemoteClient::own_handle`, read from its join credential); a local seat with no
  roster name on a screen shared by several seats goes by its seat label, "Player N" with N the seat's index plus one
  (the label the pause menu already shows; `places::standing::local_seat_name`); any other name nobody knows reads
  "friend". Once per villager per world day (`shelf::day_of_tick(tick_counter)`), keyed by the entity (a joiner's mirror
  entity), runtime only, at most 512 villagers, emptied when the day changes; a full one greets no one new until the day
  changes. In split-screen the first seat to come near is greeted (the lowest-numbered one in range, so two seats near one
  villager get one greeting). The line is drawn by `draw_villager_greetings` in each seat's own viewport, over the villager's
  head (`project_to_viewport` through the seat's camera), small and in the colours of Satoshi's speech card, for four seconds,
  only for a villager within 24 blocks of that seat; nothing floats over a player. A dedicated server spawns no villager, so
  nothing happens there.
- **The player's own sign.** `SignMemory::observe` keeps, per seat, what the seat last saw of each Place (its incarnation
  and whether it was a member) and fires only for a Place it already knew, under the same incarnation, where it was no member
  and now is. What the seat does not see on a look is forgotten, so a Place newly in interest, a Place at a new incarnation,
  the first snapshot after a connect and a Place met after a load are all a first look and never fire: a founder founding, a
  reconnect and a load stay quiet. A local seat reads the authority's table every 10 ticks, so the admission of the day mark
  shows within half a second; a joined seat's memory lives in its `RemoteClient` (the connection's, so a reconnect starts it
  empty), reads `RemotePlaces` and takes no look before the first snapshot. It shows two things: one toast, "You are of this
  place now.", through the one toast field every toast shares (in split-screen it is the one toast, on whichever screen shows
  toasts), and the Hearth lighting, a one-off flame (`ParticleSystem::flame` and embers, every third tick for 3 seconds) at the
  top of that Place's Hearth: the table's `Place.hearth` for a local seat; for a joined seat the cell `find_hearth` finds in the
  client's own copy of the world from the view's key and `hearth_y` (the Place's own column first, then the footprint). A
  Hearth in a chunk the client does not hold gets the toast and no flame. It is not a block change or a texture change: one
  world mesh serves every split-screen seat, so a lasting per-viewer look is impossible.
- **The guest list follow-up (B5a).** An accepted Welcome now hides that guest from the Hearth window at once
  (`WelcomeState::on_outcome`, `WelcomeView.hidden`) until the next body, which no longer lists it, arrives (or five seconds);
  a refused one leaves the guest listed with its note. The wait and the hiding are kept per guest, in lists bounded by the
  guest cap (16): a second press while the first is in flight leaves the first's button waiting, and an answer clears only
  the wait of the guest it answers and hides only that guest, so pressing Welcome beside two guests in a row never brings the
  first back or makes the second's button live early. `GameState::hearth_guest_candidates` is
  `hearth_game::guest_candidates_for(hosted, seats)`, so both of its branches are tested without a window.
- **Split-screen names (review of B5a, B4fd and B5b).** A standalone seat has no roster name, so with two guest seats a
  member's window listed two rows of "a traveller" and a welcomed seat's row kept no name. When more than one seat shares
  the screen, a local seat with no roster name now takes its seat label, "Player N" (N = seat index + 1, the label the pause
  menu uses), through `places::standing::local_seat_name`, in each place standing shows a name: the guest list
  (`hearth_game::guest_candidates_for`, and `HostedServer::guest_candidates` for a lending host's local seats), the name a
  row keeps (a welcomed row's `last_name`, and the present-names the day mark refreshes rows with, so the roll shows it) and
  the villager's greeting (`standing_show_game::seat_shown_name_for`). A lone seat has no label (it reads "a traveller" in a
  list and "friend" in a greeting, as before); a roster name always wins; a joiner with no handle keeps "a traveller" and
  "friend".
- **Export and handover.** `places_save::scrub_for_export` and `places_save::neutralise` (S1) already covered every row S2
  fills; the tests now fill them: `an_exported_world_keeps_the_turn_and_drops_the_members` (members with names and joined
  days, pending rows with every field and a Welcome, lighters, runtime seen sets, none of them nor any name or key in the
  decoded archive; Life, the food rung, capacity and the stage kept) and
  `handover_neutralise_carries_the_standing_rows_and_keeps_one_row_when_two_keys_become_one`. When seat 0 and the source's own
  npub both hold a row, `neutralise` keeps one row per key: for members the earlier joiner's (the lower `joined_lived_day`),
  for pending rows the first in key order, which is the seat's (a `Local` key sorts before an `Npub`), so the npub's own
  pending row is dropped, not merged. Pinned by `standing_show::tests`, `test_integration::standing_show`,
  `places_state_joined::a_joined_seat_gets_its_sign_only_when_a_known_place_names_it_a_member` and the `hearth_ui` tests.
- **Four calls accepted at B5b.** (a) A seat whose own name nobody knows is greeted "Good to see you, friend.": a joiner
  learns its own name only from its signed handle credential (the server never echoes `Joined` to the joiner itself), so a
  joiner with no handle stays "friend" and "a traveller"; a standalone seat has no name at all, so on a screen shared by
  several seats it takes its seat label instead (**Split-screen names**, below), and a lone seat stays "friend". (b) The "You are of this place now." toast goes through the one shared toast field, so in
  split-screen it is one toast on whichever screen shows toasts, not one per seat (also §15). (c) On a handover, when a
  seat's key and the source's own npub both hold a pending row in one Place, the seat's row is kept and the npub's is
  dropped, its deeds and Welcome with it, not merged (a rare double-row case; for members the earlier joiner's row is
  kept). (d) Villagers stay silent when standing is off (pace 0 or Creative): they say nothing and spend no cooldown.

### 7.5 What standing gates, and what a place protects
Standing gates:
- `crews` and `air` (§6.4), and starting or picking a Great Work.
- **Breaking a Hearth or a Works block** inside the place: only the founder, or a member who has been of the place for
  at least 3 lived days (the member row's `joined_lived_day` against the world's lived-day counter, and nothing
  else in the row); a Hearth only while the place is Wild or Camp (§3.1). Becoming a member does not at once allow
  demolition. A refused break gets the new
  `EditRefusal::NotOfThisPlace` (a joiner) or the toast (a seat): "Only people of this place can change that." for a
  guest, and "Not yet. New people of a place wait three days." for a member of fewer than 3 lived days.
- **The guest rule [O, J24].** "Inside a place, in Survival, a guest may place blocks but may not break, harvest,
  blast or burn a block another player placed; people of the place may." A detonating keg always consumes itself,
  including when a guest sets it off indirectly, as by a chain (below). Here "placed" means a block with a recorded
  author, whoever the author is, so another guest's block and a crop a member planted are covered alike. This is the
  built Commons rule (`World::commons_protects`) applied place-wide to guests. "Harvest" covers taking a hive's
  product with a bucket (honey) or shears (honeycomb), a use that leaves the block standing, in the seat's arm and a
  joiner's `UseBlock` alike; a machine or container's use (composter, drying rack, campfire, item frame, chest) is
  not a harvest. For blasts and fire [O] (owner,
  2026-11-16; E2, E3): a keg that a person of the place (its founder or a member) lit by hand clears player-built
  blocks there as a blast does today, and a person of the place may set alight by hand the one player-built block
  they strike; every other blast and every other fire spares player-built blocks inside a place. A guest may light
  by hand a keg of their own (or one nobody placed): it goes off, used up by its own blast, and clears no other
  player-built block in a place where the guest is not of the place. A guest's strike on any other player-built block
  in a place, a keg another player placed included, is refused, with nothing lit and nothing worn. The Hearth and the
  Works blocks hold against every blast and every fire, for everyone.
Creative bypasses all of it, as with Commons protection. A guest may still place, plant, eat, feast, use every
freedom of §6.1 to §6.3, and break natural blocks and their own.

**What is protected, path by path.** The Hearth and the Works blocks hold against every way the engine destroys or
moves a block (blasts, pistons and fire everywhere, the break rule inside a place). Under the guest rule, authored
blocks in a place hold against a guest's hands, and inside a place a blast or a fire clears an authored block only
as the next paragraphs allow [O]. "In Survival" below reads `World::places.creative`, a runtime flag every path sets
at the start of its tick from its own play mode (the `World::trial_running` pattern; never saved), which `boons_at`
reads too.

**Hand lighting (E14 [P]).** As built, flint and steel and the Magnesium Firestarter light only a campfire. This was
verified unchanged after 0.2.41, and the figures below are the line numbers at that release. The local arms for a keg
(`is_fas && target_blk == block::BLASTING_KEG`, `game_loop.rs:15913`) and for a flammable block (`:15942`) sit inside
the campfire branch of `game_loop.rs` (`target_blk == block::CAMPFIRE || target_blk == block::CAMPFIRE_UNLIT`, about
line 15800), so they never run; `tool_uses::flint_lights` (`tool_uses.rs:49`) answers only an unlit campfire; and the
server has no keg or flame request (`UseKind::of_block`, `block_use.rs:48`, names no keg, so `judge_block_use`,
`hosted_server.rs:3777`, refuses one with `NotThatBlock` before its reach checks). The 0.2.41 campfire changes concern
fuel and smoke, not reachability. Today a keg's fuse starts
only from a fire event beside it (`FireSystem::tick`), a rising power edge (the `BlastingKeg` arm of the device
recompute in `power.rs`: a lever, button, plate or the Plunger Detonator) or another keg's blast (`resolve_blast`'s
chain arm, `CHAIN_FUSE_TICKS`). S2 makes the strike real, with no packet, wire field or note added, and with no new
bindable action: the click is the existing `Action::Use`, whatever it is bound to (§11.4):
- **Local seats.** The two arms move out of the campfire branch into arms of their own, and `tool_uses::flint_lights`
  answers a keg and a flammable block too, so the hand chooser (`hands.rs`) sends the click to them, with the hand it
  chose, off-hand included. Each arm first hands a joined client's strike to the request below, as the campfire arm
  does (`joined()`). The keg arm lights a keg whose fuse is not burning (`charge == 0`; it makes the device if there
  is none, as now), and refuses first when the keg `spares` the striker (below) and its recorded author is someone
  else. The flame arm calls `FireSystem::ignite` on the struck block itself, not on the cell in front of it. Each arm
  reads, claims and wears the lighter in the selected hand, never the main hotbar slot's by default. Flint and steel
  wears only when the strike took; the Firestarter never wears. A block whose Use opens or closes it (a door,
  trapdoor or fence gate) keeps that Use with a lighter in hand, as with any item: the strike does not answer it,
  locally or in `serve_strike`, so the two agree; fire reaches it only by spread, which spares it when it is authored.
  A local seat's arms pass the rules a joiner's strike passes: the play mode lets it edit, the cell is not in another
  player's plot, and, for a flame (a break of that block), the Commons rule (`commons_blocks_local_edit`).
- **A Mirror joiner.** Its client sends the strike as `ItemAction::UseBlock` at the cell, through the request path
  `send_light` already uses (`Asked::Light`, `game_loop.rs:23483`); it predicts nothing and changes nothing until the
  outcome. The selected hand is passed through `send_light`, the request's construction (`send_block_request`, which
  today fixes `Hand::Main` at `game_loop.rs:23501` and `:23508`) and the dispatch to `serve_block_use` and
  `serve_strike` (the dispatch at `hosted_server.rs:2903`, which today drops it), so the claimed item, its claim and
  its wear are those of that hand's lighter. The authority serves it in `HostedServer::serve_strike`, a new function
  that is proposed here and does not exist yet: a branch at the top of `serve_block_use` (`hosted_server.rs:3527`,
  which takes no hand today; as the Feast's branch is), taken when the claimed item is flint and steel or the Firestarter
  (`block_use::lighter_of`, not a stick) and the cell holds a keg or a flammable block. It is judged as a block use is
  (alive, reach, `remote_may_touch`, and for a flame the Commons rule, `remote_authored_allows`), with the believed-tool
  bound the campfire lighting uses, and lights as the local
  arms do; flint and steel wears through the outcome only when the strike took, and a lit fire reaches everyone as a
  block change. A refused strike takes and wears nothing and answers with the existing `ItemNote::NotHere`.
- **A Strict seat.** A block use is not one of its typed item actions, and a legacy `ItemAction` from it closes its
  session (`reject_legacy_inventory`, `StrictTeardown::Untyped`), which is what its campfire click does as built.
  So the two new arms send nothing from a Strict seat (they check `strict_requests::shot_goes_typed`, as the shot
  does, and do nothing), and the wider `flint_lights` puts no new click on that path. A Strict seat lights no keg or
  flame until Strict block uses land; they then reach `serve_strike` the same way (§15).
  **This is an explicit exception.** S2's hand strike is Mirror and local only, and so is not held to the build
  plan's rule that Mirror and Strict must agree. A Mirror strike has validation and an outcome but no retained
  terminal replay result, since its legacy dispatcher keeps none, so unlike the Hearth's request it has no complete
  lifecycle in both modes. A Strict client test proves that no request, prediction, wear or disconnect happens.
  Typed routing, validation against the tool the server holds and terminal replay stay deferred with Strict block
  uses (§15).

**The lighter of a keg.** `World::places.lighters`, a `BTreeMap<(i32, i32, i32), AuthorKey>`, holds, for a keg whose
fuse burns, the standing key (§7.1) of the player whose strike lit it. Every site that starts a fuse (sets `charge`
from 0) writes or clears the keg's row in the same step:
- the local keg arm writes the seat's key, `AuthorKey::Local(seat)`: every local seat has one, so no seat is
  keyless, and a seat counts as a person of the place exactly when that key is the founder or has a member row there;
- `serve_strike` writes the joiner's verified npub; a joiner with no verified key has no key and writes no row, so
  its keg spares as a guest's does;
- `resolve_blast`'s chain arm gives a keg it lights the blast's own lighter, or no row when the blast has none [P];
  a keg whose fuse already burns keeps its own row;
- the power edge in `power.rs` and the fire event in `fire.rs` remove any row at the cell: nobody's hand lit those
  fuses, so they have no lighter, whoever pressed the plunger or lit the first flame.
The row is taken (read and removed) in `sim_machines::step` for each keg `tick_keg_fuses_bounded` returns, whether or
not the keg then goes off (`can_detonate`), and handed to `explosion::detonate_keg_core(..., by)`, which passes it to
`resolve_blast(world, centre, radius, power, by)`; a keg held at 1 because the machine batch is full keeps its row
for the next tick. When one tick returns several kegs, `sim_machines::step` orders them by cell (x, then y, then
z; the sweep walks an unordered map, so `tick_keg_fuses_bounded` itself goes in cell order and the keg a full batch holds
back is the highest cell) and takes every one's row before any of them goes off, and `resolve_blast`'s
chain arm leaves alone a keg of that batch (its fuse has run out, so it is not unlit and is not primed again; the batch is
a runtime-only set, `Places.due_kegs`, that `sim_machines::step` fills before its first detonation and empties after its
last, never saved or digested): each
goes off with its own lighter (correction from the early S2 review, 2026-11-17). A row is cleared in the same step as its keg is removed (broken, blasted or written over
mid-fuse). As a fallback, a row whose cell does not hold a `BLASTING_KEG` whose fuse burns is dropped at the start of
every Places step and at every restore (`save::apply_world_save_state`).
The rows are saved in field 64 (`SavedPlaces.lighters`, §11.2), a new list in the Places carrier that changes no
existing record's layout, so a fuse that survives a save and a restart keeps its lighter; the fuse itself is the
device's `charge` in field 41, as built. At pace 0 the turn is off and no lighter row is written. A lighter who has
left is judged by the Place's rows as they stand when the blast resolves; nobody needs to be present.

**One predicate.** `places::protect::spares(world, cell, by: Option<&AuthorKey>) -> bool` is true when the world is
in Survival and the cell lies inside a Place (of any kind: a Place whose Hearth was broken keeps its footprint, and what
it spares, until it is forgotten), holds a block with a recorded author, and `by` is neither that Place's
founder nor one of its members (`None` is never of a place). It is asked per affected cell, of that cell's own Place,
at the moment the blast or flame resolves. Every blast and every ignition calls it, and nothing else decides:
- **Blasts.** `resolve_blast` handles the kegs in its radius before it asks `spares` of any cell: each is chain-lit
  as built (not cleared). It then leaves standing, with its contents (nothing spills), every cell but its centre that
  `spares(world, p, by)`. The centre, the keg that went off, is always consumed: a keg is used up by its own blast,
  whoever or whatever set it off, and a guest's chain can consume another player's keg that way. Before clearing a
  cell, a blast with a lighter calls `note_cleared(world, p, by)` (§7.2), and kept credit is awarded only when that
  lighter is currently of the cleared cell's Place. A consumed centre keg whose blast's lighter is not of its Place
  (a guest's, or none) loses its eligibility through `forget_cells` and earns its author no credit.
- **Flames.** `FireSystem::ignite(world, x, y, z, now, by)` returns `false` without writing when its target is a
  flammable block that `spares(world, cell, by)`; an air target is lit as before. The hand strike passes the
  striker's key; the dispenser's ignite arm in `dispenser::realise_order`, lava's `ignite_from_lava` and lightning's
  `sim_clock::ignite_strike` pass `None`. The spread step of `FireSystem::tick` leaves out of its fuel list every
  cell that `spares(world, cell, None)`, so it neither picks them nor counts them as fuel (a fire with only spared
  fuel round it burns out as a starving fire does): fire that has spread never consumes a player-built block in a
  place, whoever lit the first flame. A person of the place striking a player-built block sets that one block
  alight (after `note_cleared`, §7.2); it burns, and spreads only into what the spread step may take. A guest's
  strike on one is refused before anything is paid: a seat sees "Only people of this place can change that.", a
  joiner gets `NotHere`. A dispenser's igniter, like flint and steel, wears only when the fire took.
- **A joiner's `FIRE` edit.** A strike is a request now, so an honest client never sends a block change whose new
  block is `FIRE`. `HostedServer::validate_block_edit`, which Mirror's `process_one_edit` and Strict's
  `serve_strict_edit` both reach, refuses one with the existing `EditRefusal::Protected` when the cell it replaces
  `spares(world, cell, None)`, for members and guests alike; the block is sent back as for any refused edit (Strict:
  its stale-world refusal and window correction).

| Path | Where | Hearth, Works blocks | An authored block in a place | A cell in a guest's seen set (§7.2) |
|---|---|---|---|---|
| Network edit, Mirror and Strict | `HostedServer::validate_block_edit`, which `serve_strict_edit` and `strict_door` also reach | refused, `EditRefusal::NotOfThisPlace` | a guest's break refused through `remote_authored_allows` (`EditRefusal::SomeoneElsesBuild`) | another identified player's accepted break or replacement marks it kept just before (`note_cleared` in `apply_edit_world`); the guest's own ends its eligibility |
| Local edit (standalone and host seats) | the local break path in `game_loop.rs` beside its Plot and Commons checks, and `commons_blocks_local_edit` at the other local edit sites | refused, toast as above | a guest seat's break refused, toast "Someone else built this." (the line a guest joiner's `SomeoneElsesBuild` gets; the Hearth and the Works blocks keep "Only people of this place can change that.") | as the row above, for a seat's key, at the same local sites |
| Explosion | `explosion::resolve_blast`, given the keg's lighter by `detonate_keg_core` | immune (added beside the economy blocks in `blast_resistance`) | cleared only by a blast whose lighter is a person of that cell's Place; left standing by every other blast (a guest's keg, a keg lit by power, fire or a dispenser, a chain from such a blast, anything with no lighter). The keg that goes off is always used up | a blast lit by a person of the place that clears it marks it kept first; no other blast clears it |
| Piston | `piston::extend`, `piston::retract` | never moved | moved, keeping its author and provenance | moving it ends its unkept eligibility: the cell it leaves and the cell it lands in leave every seen set as unkept entries (`forget_cells`); a kept mark already made stays and counts once |
| Fire | `FireSystem::ignite` (the hand strike with the striker's key; the dispenser, lava and lightning with `None`), the spread step of `FireSystem::tick` (`None`), and a joiner's `FIRE` edit in `validate_block_edit` | not flammable: never ignited, never fuel | set alight only by a person of that cell's Place striking it by hand; never lit by a dispenser, lava or lightning, never chosen by spread, a guest's strike refused, a joiner's `FIRE` edit over it refused (`EditRefusal::Protected`) | a person of the place's strike on it marks it kept first; nothing else burns it |
| Fluids | `water`, `lava`, `fluids::place_source` | untouched: fluids flow into air only | untouched | untouched |
| Falling | `falling_blocks::tick_falling_blocks` | not a falling block | falls keeping its author and provenance; it never displaces a water cell that `spares(world, cell, None)`, but lands on top of it | as the piston row |
| Plan stamp, cells already standing | `plan::tick_build_reporting` | skipped, as a Commons-protected cell is | skipped unless the build's starter is its author or a member | a stamp over it ends its unkept eligibility, with no kept credit (`forget_cells`); a kept mark already made stays |
| Plan stamp, a cell of the Plan that is one of these blocks | `plan::tick_build_reporting` | a Hearth cell is always skipped (founding is by hand only), and so is a cell already holding any Hearth block, whether or not a standing Place names it (a pace-0 or operator-placed Hearth too, C2g); a cell holding a container the Plan would NOT stamp there (a chest of any tier, a Shelf, a furnace and the other item-holding block entities) is skipped too, so a stamp never destroys stored items (C2g); a cell holding exactly the block the Plan would stamp (a container, a Works block or any other block, a lit twin counting as its unlit block) is SETTLED, not skipped: nothing is written, and what it consumed is read off the standing block's own free bit (a free block takes nothing, a paid one takes one locked unit when one remains; C3c, C3q; §11.2); a Works cell is placed only if its placement rule holds (the Stone Mill's natural stone, §5.3), and then gets its power device and machine record as a hand placement does (a Plan stamp makes a power device for every power block it places, §5.6), before any material is taken; otherwise skipped (`places::protect::plan_skips` holds the Stone Mill's natural-stone rule). Skipped cells cost nothing and their items come back with the leftovers. Every other cell is decided for its cost as it is stamped (§6.2, C3b): free now, written free and taking nothing; paid now, from the locked materials; paid now with none locked, skipped at no cost | not applicable | not applicable |
| Growth, leaf decay, path wear, a bear eating a crop | `growth`, `LeafDecay::tick`, `path_wear::tick_wear`, `sim_mobs` | untouched: each writes only into air, leaves, grass or crops | a bear may still eat a crop | a sapling grown into a tree, or a crop a bear eats, ends its eligibility (the day mark's test fails); a crop growing a stage keeps counting |
| Dispensers | `dispenser::realise_order` | untouched: water and lava go into air (the fluids row), bone meal onto a crop, and ignition through `FireSystem::ignite` (the fire row) | as those rows | as those rows; bone meal on a crop keeps it counting |
| Operator region commands | `worldedit::write_cell` (`/fill` and the rest) | not protected: an operator's cheat, flagged in the World Integrity Ledger; a Hearth written over is a broken Hearth (§3.1: its Place is removed, or a village's hearth cleared, at once), and a Works block written over loses its device and its machine record (§5.6) | not covered | ends its unkept eligibility (`forget_cells`); a kept mark stays |

**As built (S1, step 3): the Hearth rows.** Network edit and local edit: `places_edit::judge`, reached from
`validate_block_edit` (`judge_hearth_edit`) and from the local placement and break arms (`hearth_break_blocked`, and
`commons_blocks_local_edit` at the other local sites), refuse a Hearth edit with `EditRefusal::NotOfThisPlace` for the break
rule and a `FIRE` edit over any Hearth with `EditRefusal::Protected`. Explosion: `explosion::blast_resistance` treats every
`places::protect::is_place_block` as immune. Piston: `piston::is_pushable` excludes it. Fire and falling: not flammable and not a
falling block (tests pin both). Plan stamp: `places::protect::plan_skips` skips a Plan's Hearth cell and a cell over a Hearth block (any: C2g) at no
cost, and the plaque never replaces a place block. Operator commands: `worldedit::write_cell` over a Hearth
clears the cell through `World::set_block`, whose hearth-cleared hook removes the Place on that call. The guest rule, the
hand-lighting rows, the Works-block rows and the seen set are not in S1.

**As built (S2, step B3): the guest rule.** One predicate, `places::protect::guest_may_not_break(world, cell, by,
creative)`: the world has a pace and is in Survival, the cell lies in a Place of any kind (as `spares`), holds a block
with a recorded author who is not `by`, and `by` is neither the founder nor a member. The Hearth and the Works blocks are
left to their own rule (`places_edit::judge`, so a guest's Hearth break keeps `NotOfThisPlace`). A guest's own block and a
natural block are free, which is the sentence's "a block another player placed". Sites: a joiner's edit,
`remote_authored_allows` (Mirror and Strict; `SomeoneElsesBuild`; in Strict a stale-world refusal, since the client holds no
author table); a seat's break path and `commons_blocks_local_edit` (toast "Someone else built this."); the Plan stamp, for each cell and
for the plaque's cell, with the build's starter as `by` (a build with no starter is a guest). A transformation (§6.2) is no
break: a Mirror use judged `Legal` or `Drift` as `UseKind::transforms_in_place`, and only when the cell holds what the kind
works on and the new block is its output (`use_edits::keeps_author`: tilled dirt or grass, salted grass, dirt or snow, a
tapped tappable log, a crop on its own ladder), and a seat's hoe, bone meal, salt or tap arm (which call
`commons_blocks_local_edit_as(.., true)` after the same input test), is not refused by the guest rule, though the Commons
rule above it still refuses it; any other tagged edit, a `Drift` verdict over a block the kind does not work on included, is
an ordinary edit and the break it may be. Pistons and falls carry the author with the placed bit. A door's two halves are
asked together before either is cleared, for a seat, Mirror and Strict, so a break cannot clear a half it could not break;
the Strict refusals for a protected block (this rule, a Commons, `Protected`, `NotOfThisPlace`) still send the block undo and
the `Refused` row, but their whole-window corrections do not count towards the correction bound that ends in `FellBehind` and
go to a seat at most once per 20 ticks, whatever the client sends in between: the rest are owed, and the owed one goes at
the first tick the interval allows (checked at the top of every tick, after such a refusal and when a waiting action reaches
the head; nothing sends it earlier), so an honest guest who keeps trying a member's torch stays connected. A correction is
owed from the refusal until it goes, or until any whole-window `Replace` goes after the refusal (a death sync, an ordinary
correction), which carries the server's window and settles it. While one is owed, an action judged on what the client's
window holds waits at the head of the seat's queue, with the seat's later actions behind it, until the owed correction goes
(never more than 20 ticks); its base then predates that `Replace`, so it is superseded and corrected as an action behind any
other correction is, never judged on the old window, refused or torn down. These wait: a window click, a container open or
click (a digest), an attack, an interaction, a shot, an eat and a drop (a full held-item claim), a Pack or Quest action,
an edit whose claimed hand (item kind and id), or whose mined tool (kind and tier, not wear), is not what the server's copy
of that slot holds, and a door placement whose slot holds no door on the server's copy (the client's predicted wear broke
the tool there, or a grant landed there on one copy only). These are served: a toggle, a cancelled no-op, a device's
right-click, a creative give, a sleep and a Welcome, which read no window; the configuration ops (`OpenPlayer`, `OpenTable`,
`SetAutoRefill`), valid whatever the window, served without comparing their digest (the stale-configuration path); and an
edit or door placement whose slot both copies agree on, judged on the server's copy, so a protected retry meets the
protection rule and coalesces and an own-block break is served. Every other refusal keeps its counted correction. The held
queue is bounded by the action queue's own limits; water and lava quenching and a falling block leave a cell that
`spares(world, cell, None)` untouched.

**A joined client simulates no fire (B2 review).** It holds no author table, so its own spread would burn planks a place
spares on the authority. While joined, the client's `FireSystem` neither ignites (lava), spreads nor burns out; every FIRE
and AIR it shows arrives as an ordinary block change from the authority's fire tick (which broadcasts its writes), and the
client only forgets (`FireSystem::forget_stale`) the fire cells those changes have since removed, so smoke and embers
follow the fires still standing. A flame lit and put out on the authority therefore reaches a joiner as FIRE then AIR.

Pistons and falling blocks carrying the author revises Tier 2's "a block that moves lands anonymous" (the comment on
`World::set_placed` and the authorship tests that assert it change with S2). **Not protected**: animals (anyone may
still harm them), natural blocks and trees, the Commons Shelf (lockless by design: a guest may take from it, which is
what makes "looted" strain), a block a piston or a fall carries out of the place, which leaves its protection at
the edge, and a Blasting Keg itself, which its own blast always uses up however it was set off: a lever, a fire
beside it or another keg's blast sets off anyone's keg, whoever caused it, and unless a person of the place lit it
by hand (or lit the blast that chained it) that keg is the only player-built block it takes. This tier does not
promise that a place cannot be harmed; it protects what this table says.

**As built (S2, steps B1 and B2): hand lighting, lighters, blasts and fire.** The strike's shared rules are in
`hand_strike.rs`: `hand_lighter` (the selected hand's lighter), `would_take`, `guest_refused` and `strike`, which writes the
keg's lighter row and passes `by` to `ignite`. A seat's keg and flame arms (`strike_keg` and `strike_flame` in `game_loop.rs`,
through `strike_by_hand`, which reads, claims and wears that hand's lighter, reached by Use through
`tool_uses::flint_lights` and the hand chooser) and a Mirror joiner's request (`strike_request` on the client,
`hosted_server/strike.rs` `serve_strike` at the top of `serve_block_use` on the authority) all end in `strike`, so the
three agree; a lending host's seat takes the seat arms. A flame is a break of the struck block, so the Commons rule (`commons_blocks_local_edit`, and
`remote_authored_allows` for a joiner) and the play-mode and plot checks of any edit apply to it as well, and a keg
already burning is left alone (a seat's click does nothing; a joiner gets `NotHere`). `serve_strike` answers every refusal
with `NotHere`, a dead body's included. A Strict seat sends no strike (the stated exception above). The lighters,
`places::protect::spares` and the rest follow the text above, with these as-built points: `spares` asks the Place of any
kind, a Removed Place included, so a broken Hearth lifts no protection until its Place is forgotten; the batch of kegs due
in one machine step is `Places.due_kegs`, a runtime set (never saved or digested) that `sim_machines::step` fills before
its first detonation and empties after its last; `tick_keg_fuses_bounded` sweeps in cell order; a guest's strike on
planks the guest built itself is refused as well (`spares` does not look at the author; only the keg arm compares the
author with the striker); `water` and `lava` orphan retraction skip a cell `spares` holds, so lava a place spares that
meets water keeps flowing; and a Strict window's FIRE edit over a spared block is a stale-world refusal, since the client
holds no author table. Machine passes run every fourth tick, so a hand-lit fuse of 80 is 320 ticks. The guest rule is
`places::protect::guest_may_not_break` (above); the carry of the author by pistons and falls and the transformation
exemption (`use_edits::keeps_author`) are as in the B3 paragraph. `World::set_placed`'s comment and the Tier 2 notes are
revised (§12). Player copy: `docs/player-guide/guests-and-people-of-a-place.md`.

**As built (S3).** Mills hold against blasts, pistons and fire through the cell-keyed guard. A founder or member of
three lived days may break one in a Place subject to building permissions. Plan stamping checks the Works rule and
skips a blocked cell without consuming any locked material.

### 7.6 Richer, not faster (J7)
No rule in this tier gives a bonus for the number of players. What more people bring is variety, through rules that
already count kinds and not heads:
- **Life** counts distinct builders in a column (the built Tier 2 `b` term, which saturates at 8; that cap is Tier 2's
  and not a rule of this tier) and the kinds of living thing, so a place built and planted by several hands is
  more alive, and a more alive place rises and resists slip.
- **Capacity** counts kinds (crop families, tree species, animal species), which a group covers more easily.
- **Great Works**: the full Work needs different people for keystones and for the raising (companion spec).
- **Plans**: each person's folio brings designs the place did not have (between-worlds spec).
More hands also get the building done sooner, in the ordinary way, with no rule helping.

## 8. Crews

As built (S7, local seats, 2026-12-03). In a place at Village stage, a member's own Plan build is raised by the
place's crew [D] (delegated to this spec by the owner, 2026-11-16; the S7 session's rulings, 2026-12-03):
- **Pace**: the construction anchor stamps `places::crews::CREW_CELLS_PER_BEAT` = 4 cells per machine beat
  (built: `plan::BLOCKS_PER_BUILD_TICK` = 2). The loop bound is the only change: each cell's §6.2 decision, the lock,
  the presettle and the settle are untouched. The pace never reads a player, seat or villager count (J7, J20).
- **The grant** (`places::crews::grant_after_start`): made once, when a local seat's Auto start succeeds
  (`GameState::choose_auto_build`, in the same call and world, after the starter key is written), if the anchor's own
  column has `boons_at(..).crews` (a standing, alive Place at Village or above, the world out of Creative, the pace not
  0), the seat has a member row there (`standing::is_member` of `AuthorKey::Local(seat)`: the founder has one, a guest
  none), and the build is the seat's own Survival build. The anchor's column decides, whichever side of a footprint
  edge the player stands on. A refused start writes and removes nothing.
- **Fixed at the start.** A running build keeps its crew when its Place drops below Village (slip). Each beat still asks
  (`places::crews::boosted`): the row, the build's own Survival anchor (no `builder_credit`, not
  `is_creative_build`), the world out of Creative, the pace not 0. While Creative is on or the pace is 0 the row stays
  saved and the build stamps 2; it stamps 4 again in Survival.
- **Materials**: per §6.2's Plan-build rule; cells outside the free classes are still locked from the builder's
  inventory.
- **No fee.** The sats-fee Builder commission (`builder.rs`) is untouched and never has a crew (its anchor insert
  clears any row there). Crews are a rule on the ordinary construction anchor, recorded as the anchor's cell in field
  64's `crews` list (§11.2). `ConstructionAnchorData` does not grow, and nothing new is saved or sent.
- **What it shows** (local seats): the Plan Build panel says "The place's crew will raise it." to a member at an
  eligible anchor and "People of this place get a crew here." to a guest there (computed when it is drawn; nothing
  elsewhere); the start toast (seat 0, as today) reads "Building «name» with the place's crew…" when the start was
  granted. Each crew beat that stamped a new cell puts a `CrewVisual { anchor, cell }` in the machine outbox (at most
  8 a phase, local delivery only, charged to its byte cap; dropped when full, never holding up a stamp). The client
  shows dust and chips at the cell, and a hammer mote over each of the four nearest villagers within 24 blocks of the
  anchor (`crew_visuals.rs`); no villager is moved and no villager AI changes. With no villagers there (a dedicated
  server's world, J20) it is dust only, and a dedicated server's outbox is empty.

**Joined Crews (as built, after S6b-2).** A joiner's Plan build (S6b-2, `ItemAction::PlanBuild`, served in
`hosted_server/plan_build.rs`) gets the crew by the same rule: after the start, in the same call and world, the
authority calls `places::crews::grant_after_start` with the joiner's `AuthorKey::Npub` (the key just written as the
anchor's starter), so the member row is looked up by its npub, the anchor's own column decides, and only its own
Survival build qualifies (a Creative joined build gets no row). Pinned by `hosted_server/plan_build_tests.rs`
(`a_member_joiners_plan_build_gets_the_crew`: a member's build is granted and stamps 4 a beat;
`a_guest_joiners_plan_build_gets_no_crew`: a guest gets no row and stamps 2). The panel line, the crew toast and the
dust and hammer visuals stay local-only: a joined panel shows no crew line, no joined toast says crew, and the
`CrewVisual` outbox is delivered to local seats only. A dedicated server grants by the same rule and raises the build
at 4 with no villagers shown and an empty visual outbox.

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

Every path also sets `World::places.creative` from its own play mode at the start of every tick (not only on Places
steps), so `boons_at`, the guest rule and `places::protect::spares` (§7.5) see Creative on the tick it starts.

Each run: first remove any standing Place whose Hearth cell holds no Hearth, and clear a village's `hearth` the
same way (§11.2, "Interrupted saves"), and drop every keg-lighter row whose keg no longer burns (§7.5); add to
`lived_ticks` (§4.4); make village Places and expire removed ones (§3.1, §3.2); spend the step's 3 scan slots
(§3.4, in the shared order from `scan_after`); then, for each active Place (§3.5) in key order, ease Life, take the
day mark (§4.5), recount when due (§4.2), and step the rungs (§4.3). All maps are `BTreeMap`. All
saved and digested Place state is integers (§3.4, §4.3): no `f32` is saved, digested or carried from one step to the
next. `tick_determinism_lint` (`test_integration/tick_determinism_lint.rs`) reads literal file names and does not
recurse into directories, so every production file of `places/` and `bloom/scan.rs`, `bloom/eco.rs` and
`bloom/natural.rs` are added to its file list by name.

**As built (S1, the system, step 4a).** One function, `places_phase::run` (`places_phase.rs`), is the system on every
path; `places_reads::WorldReads` is its `ScanSource` and `StepReads` over the authority's own world, ECS and living
bodies. Standalone calls it from `GameState::tick` next to the use-record phase; a lending host and `--solo-hosted`,
a dedicated server and a Keep's world call it from `GameServer::tick` at the use-record phase (a lent world's tick
is the authority window; the host client's `sim_runs` never runs it); all gated by `world.pace != 0`, the tick
counter's every-20th beat and `SimSystem::Places`. The call order is the spec's with one reading: the Hearth and keg
sweeps, then village Places, then the pure step, which adds `lived_ticks`, expires removed Places and scans, so a
village whose anchor overlaps a removed Place that expires on this very step is founded on the next. The Hearth and
keg sweeps judge a cell only in a loaded column (an unloaded column reads as air, which is no evidence); the restore-time check of §11.2 is the one exception, as every saved chunk is in by then. Creative
returns before any of it, the sweeps and village founding included. Every path sets `places.creative` at the start
of its tick, except a lent server, whose host client sets it: a lent server's own play mode is only as fresh as
the host's last `align_local_rules`. A column's crop counts are every `blight::crop_kind` cell at any height; a
kitchen is a Campfire, Oven or Furnace (lit or not) with a chest holding any food item within 8 blocks on each
axis, in any column; the animals counted are living cows, sheep, pigs and chickens (`Health` above 0) by the
position of the authority's own ECS. The census and the Feast and Commons lists are read once per step.
Step 4b: an owning server's flag is also set by `GameServer::sync_places_creative` before `HostedServer::tick`
takes in a joiner's packets (a lent world's is its host client's, left alone), so an inbound edit is judged in the
mode that is current; Shelf enumeration and the Commons list read evicted columns too (`chunk_for_block_read`,
`World::commons_areas_held`), and every heat source counts (no cap). The restore check of §11.2 is
`places_save::restore` calling the same `sweep_hearths` and `sweep_lighters` the step starts with: it judges a cell
only in a column the world holds (live or evicted). Every load reads all saved chunk files before it applies the
record (a file that fails to decode is set aside and its chunk regenerates), so an unheld column there is one no chunk
file was written for (or a Keep restore's stale file it dropped); the first Places step's sweep then makes the same
check once that column is loaded (the sweep does not run in Creative, so it waits for Survival).

**Restore must not change the future.** An uninterrupted run and a run that is saved and restored, or Keep
checkpointed and restored through the `authority_checkpoint` API, make identical later decisions: the same columns
scanned at the same steps, the same Life, progress, states and asks at every later step. What makes that hold: the
scan order is saved (`scan_after` and each Place's cursor); every scan reads its column against a natural top it
generates when its memo lacks one, so the memo never decides anything (§3.4); everything else the step reads is
saved, including each Commons Shelf's day and starting fill (`shelf::DayMark`, runtime only as built, saved from S1
in `shelf_days`, §11.2), which decides whether a Shelf turns looted and so a later scan's aim and `strain2`. Five
inputs are not world state, and the promise holds only while they are equal in both runs, which the test makes so
(a fifth, by design, is never carried over: unearned progress towards Built and Tended, §7.2, is lost at every
load, so the moment a guest is admitted may differ between the two runs. Cells that came back from a save earn no
deed by themselves in either run. The restore-equivalence tests leave pending block-deed progress out and keep the
other conditions):
- which columns are loaded (both runs keep every footprint column loaded, as a server does round a body standing in
  the place once streaming settles);
- the wildlife census (the test runs with mobs off, because the save does not keep untamed animals and they
  re-scatter on load);
- partial path wear (`PathWear`'s footfall counts and each body's last cell, never saved; `sim_digest` leaves them
  out): after a restore a part-worn grass cell needs its 24 footfalls again, so a Worn Path, which a scan reads as a
  road (`TopClass::Path`), can form later than in the uninterrupted run. The test's bodies stand still, which makes no
  footfall. Leaving it unsaved is safe: a path moves only its own column's top out of the cover average, the next
  scan of that column reads whatever stands, and no item, permission or membership hangs on when a path forms;
- the once-a-day Feast gate (`World::feast_days`, transient as built): after a restore a column may hold a second
  Feast on the same world day. The test holds no Feast on the day it saves. Safe for the same reason: every Feast
  shares real food (a stack of four or more), the column already holds a Feast Marker, so neither its kitchen mark nor
  the `f` floor changes, and a Feasted deed counts once per guest, so at most a Feast happens that would otherwise
  have waited a day;
- fire timing (each burning cell's age and next event) on an ordinary save: a load registers each fire afresh (age 0,
  next event 30 ticks on, `fire.rs`), while a Keep checkpoint keeps the real timing. The test burns no fire when it
  saves. Accepted (early S2 review, 2026-11-17): after an ordinary load a fire beside an unlit keg may prime it later
  than in the uninterrupted run, so a blast lit by a person of the place can chain that keg first and give it that
  person's lighter where the other run gave it none. Only a keg beside a fire and inside such a blast is affected,
  and only towards that person's own blast (§15).
Crop and sapling growth keeps no random state of its own (`growth::tick_growth`: the tick cadence, light, and a hash
of tick and cell). The test has three active Places with touched columns, one of them holding a Shelf that began its
day at fill 127 and holds 80 when the run saves, then falls to 60 in both runs; it warms the memo in the
uninterrupted run, and saves on the step before a recount and again on the step before a day mark.

**As built (S5): closed-ask ticks are session-only.** `Place.closed_asks` (§4.7) is never saved, checkpointed, handed
over or exported; `saved.rs` builds a restored Place through `Place::new`, which leaves it 0. The promise above, that a
restored world gives the same later asks and the same progression as an uninterrupted one, therefore holds for the
asks (`Place.asks` is saved) and for every rung's progress, and is qualified for these ticks only: after a restore a Site
Board shows no ticked rows until the next recount closes one, where the uninterrupted run would still show the ticks of
the recount before. Nothing the authority decides reads them. Pinned by
`a_save_taken_between_recounts_restores_the_same_asks_without_the_ticks_and_matches_again_at_the_next_recount`, for an ordinary
reopen and a Keep checkpoint restore.

### 11.2 Save
One appended field, **`WorldSave` field 64, `places: Option<SavedPlaces>`**. Its whole layout lands in S1, empty where
a later slice fills it, so S2 moves no save number and S3 moves the layout revision only for its new block ids (that
same move is what keeps a build from before S3 from reading S3's chunk records, below):

```
SavedPlaces {
  pace: u8,                                    // the world's pace (§2.2); restores a torn meta
  lived_ticks: u64,                            // §4.4
  next_incarnation: u32,                       // §11.3: the next newly founded Place's; starts at 1
  scan_after: Option<(i32, i32)>,              // §3.4: the key of the Place that scanned last; None: lowest first
  places: Vec<SavedPlace>,                     // sorted by key
  machines: Vec<SavedMachine>,                 // §5.6, sorted by cell; S3 fills it
  crews: Vec<(i32, i32, i32)>,                 // anchors a crew raises (§8, S7); empty until then
  shelf_days: Vec<SavedShelfDay>,              // §11.1: each Commons Shelf's day baseline, sorted by cell
  lighters: Vec<SavedLighter>,                 // §7.5: who lit each burning keg by hand, sorted by cell; S2 fills it
}
SavedShelfDay { cell: (i32, i32, i32), day: u32, start_fill: u8 }   // shelf::DayMark: day = tick_counter / 24,000
SavedLighter { cell: (i32, i32, i32), key: AuthorKey }              // a keg whose fuse burns, and its lighter's key
SavedMachine {                                 // a Works machine's record (§5.6); not W's Great Works (field 67)
  cell: (i32, i32, i32), kind: u8,             // 0 Sawmill, 1 Stone Mill, 2 Bloomery, 3 Gas Works
  last_output_tick: Option<u64>,               // None: it has never put out an item
  timer: u32,                                  // ticks towards the next cycle
  grove: u8,                                   // Sawmill: species bitmask at its last beat (§5.2), bits 0 to 6
}
SavedPlace {
  key: (i32, i32),
  kind: u8,                                    // 0 Hearth, 1 Village, 2 Removed
  incarnation: u32,                            // §11.3: given at founding, kept by a restore, never reused
  founder: Option<AuthorKey>,                  // §3.1: the Hearth's founder; None for a village and after export
  hearth: Option<(i32, i32, i32)>,             // the Hearth block; a village's hearth, if it has one
  removed_lived_day: u32,                      // kind Removed: the lived day its Hearth was broken
  land: u8,                                    // §4.7: 0 to 5; 255 = not yet decided
  life: u16, life_rem: i16, life_known: bool,  // §3.4
  was_alive: bool,                             // §4.6: Life has reached 450 since founding; set once, never cleared
  cursor: u8, wrapped: bool,                   // §3.4: next column to scan, 0 to 80
  columns: Vec<SavedColumn>,                   // exactly 81: x, then z, from the footprint's low corner
  rungs: [SavedRung; 5],                       // SavedRung { progress: u32 (billionths), plentiful: bool }
  capacity: [u16; 5], counted_tick: Option<u64>, asks: [u8; 3],   // counted_tick None: recount due; asks 0: none
  day_marked: u32, eco_mark: u16, eco_mark_prev: u16, strain2: u8, ballast15: u8,
  members: Vec<SavedMember>,                   // sorted by key
  next_seq: u32,                               // reserved with joined_seq: read by no rule or screen, gates nothing
  pending: Vec<SavedPending>,                  // sorted by key
}
SavedColumn { eco: u8, aim: u8, crops: [u8; 10], marks: u8 }  // eco 255 = never scanned; each crops count 0 to 16
                                                               // (§5.1); marks: kitchen 1, Feast 2
SavedMember { key: AuthorKey, joined_seq: u32, joined_lived_day: u32, last_name: String }  // name: at most 32
                                                                                           // bytes, sanitised;
                                                                                           // joined_seq reserved:
                                                                                           // the 3-day rule reads
                                                                                           // joined_lived_day
SavedPending { key: AuthorKey, earned: u8, welcomed: bool, gave_day: u32, gave_net: i32,
               last_deed_lived_day: u32, last_name: String }   // name as members'; empty: never seen (§7.2)
                                                               // the seen sets of §7.2 are runtime only
                                                               // gave_net, earned and the seen sets are the working
                                                               // figures of J25
```

- **Encoding**: serde derives for arrays of at most 32 elements, so the 81 columns are a `Vec` whose length the
  reader checks; a row with the wrong length is a warned drop. Every other array in the schema is 10 elements or
  fewer. Free provenance is not in this field: it is in the chunk records (below).
- **Shelf baselines** (S1): `shelf_days` is `World::shelf_days` as it stands at the save, one row per Shelf with a
  baseline. The restore puts back each row whose cell holds a Commons Shelf and whose `start_fill` is at most 127,
  and drops any other (warned); a row for
  an earlier day changes nothing, because `shelf::observe` starts a new day from the current fill as built. The day is
  the world day of the saved `tick_counter` (`shelf::day_of_tick`, the tick `sim_machines` passes), so it means the
  same after a restore. In a world with no carrier (below) the baselines stay runtime only, as built: no Place reads
  them there.
- **Arithmetic on these values.** Every elapsed-time test on a saved tick or day is written with `checked_sub`
  (`tick_counter.checked_sub(stamp)`), and a stamp ahead of the clock (only a hand-edited save or the load clamp on
  `tick_counter`, `sim_clock`'s `MAX_SAVED_TICK`, can make one) counts as due for a recount and as not working for a
  machine. Lived-day differences use `saturating_sub` (the lived-day counter never goes back). Counters that only
  grow (`next_incarnation`, `next_seq`) stop at `u32::MAX`: a world whose `next_incarnation` reaches it founds no
  more Places (the `MAX_PLACES` toast), which play cannot reach. `joined_seq` and `next_seq` stay in the encoding as
  reservations: a new member row takes the Place's `next_seq` as its `joined_seq` and `next_seq` moves on with
  `saturating_add(1)`, and neither ever gates admission or ordering. Demolition eligibility (§7.5) reads
  `joined_lived_day` only.
- **Numbers**: `WORLD_SAVE_FIELD_COUNT` 63 to 64; the layout revision and `SAVE_FORMAT_VERSION` move with it and again
  with each slice's new block ids (381 to 385 across the slices); the Spec 02 sentence and footer table move per the
  built procedure.
- **Present when it matters**: `places` is `Some` in every save of a world whose pace is not 0 (even one with no
  Place yet, because it carries the pace) **and** whenever `places`, `machines` or `crews` holds a row, including
  at pace 0. Pace 0 switches the turn off and keeps those records. It is `None` only when pace is 0 and all three
  lists are empty. `shelf_days` alone never makes it present, and `lighters` is written only where the pace is not 0 (§7.5).
  [D] (S4 D1 review, 2026-11-20)
  `save::recovered_meta` reads `pace` from it when it rebuilds
  a torn `world_meta.json`; a carrier with pace 0 restores pace 0, the same as no carrier.
- **Identity**: `founder`, `members`, `pending` and `lighters` name players (every `AuthorKey`, every `last_name`),
  so **world export sets every `founder` to `None` and empties the three lists**
  (`world_archive::pack_world_for_export`), as it drops `plot_succession`; a keg still burning in the archive goes off
  with no lighter. The turn state, the incarnations, the Shelf baselines, the machine records and `crews` are kept,
  and so is free provenance, in the archive's chunk records: they name nobody. A Hearth place arrives with no founder
  and no members and behaves as a village place does: the first player to reach standing is its first member. A
  handover's transfer copy keeps the founder and the rows, with
  every seat key in them (founder, member, pending and lighter keys alike) turned into the source's npub as
  `SavedAuthorship::neutralise` does (and refused for a split-screen seat, as there). An invalid row is a warned drop,
  never a refusal.
- **Identity in the Great Works (field 69, `works`, Tier 3 S9-2; Spec W §4.4, Spec 02).** A Work row names a person
  only by a `WorkKey`: `Npub` (checked as a bech32 npub at every decode), `Home` (one shared credit for every local
  seat of this machine that has no verified persona of its own: one participant, never a seat index, bound to an npub
  by `home_as` once a verified persona acts there: S9-2 builds the saved form and the rewrite, `rewrite_home`; the
  participant rule and the binding are wired in S9-3: a pick on an owned world binds it to the owner's npub, and on an
  unowned world the first verified persona to pick or act at a local seat binds it, once, never a joiner; companion
  spec §3.5) or `Someone` (a home credit carried through a handover); no name and
  no runtime key. Socket setters are `Person(key)`, `Hand` or `Washed`.

  | Boundary | Person setter | deeds, thanks, Ribbons | `home_as`, starter | `laid`, `planted`, `grown` | Work, progress, sizes, days, raisings |
  |---|---|---|---|---|---|
  | Owner's save and autosave | kept | kept | kept | kept | kept |
  | Fork (both files), export, archive import | `Washed` | dropped (an export also writes a Ribbon block as AIR) | dropped | dropped | kept |
  | Handover copy | kept, `Home` becomes `Someone` | kept, `Home` becomes `Someone` | dropped | dropped | kept |

  The handover receiver refuses a copy that still holds a `Home`, a `home_as`, a starter or a working figure. The
  working figures are never shown or sent to any client and are not a score.
- **Machine runtime state lives here, keyed by cell, not in the power-device record.** `PowerDeviceData` is nested
  inside `WorldSave` field 41 (`power_devices`), and growing it would shift every later byte of every save that holds
  a power device. `PowerDeviceKind` only gains appended variants (`Sawmill`, `StoneMill` in S3; `Bloomery` in S5, bincode tag 17;
  `GasWorks`, `Winch` later), which old saves never contain. **One exception (S5): a Bloomery's burn time lives in its power
  device**, in the device's existing `fuel: Option<FurnaceData>` as `fuel_ticks_remaining` (its item slots stay empty), which
  `WorldSave` field 41 already carries, not in field 64: the 400-tick timer and the output stamp are the Works record's
  (`SavedMachine.timer`, `last_output_tick`, `kind` 2). Nothing new is saved. The device keeps only the burn time of the
  unit now burning, never a store, so a break or an operator write loses at most that one unit and spills nothing. A test loads a save written before field 64 that holds
  power devices and checks every device and every later field.
- **Sites the built procedure touches** (named so none is missed): the exhaustive destructure in
  `WorldSave::sort_unordered_rows`; the tail reader (`read_tail`, `TailReader`) and the tail-size table
  (`absent_tail_encoded_len`, a new arm 64); the field-count tripwire and footer row (`save_format.rs`); the Spec 02
  sentence its test checks; for S3's blocks (layout revision 10 to 11, save format 74 to 75) the block pins in
  `block.rs` (`!is_known(HEARTH + 1)` and `LANTERN + 1 == HEARTH` gain `HEARTH + 1 == SAWMILL`,
  `SAWMILL + 1 == STONE_MILL` and `!is_known(STONE_MILL + 1)`), `test_integration/feast.rs`'s `SAVE_LAYOUT_REVISION`
  and the `save_format.rs` footer row and tripwire, and the registry-length assertion in `test_integration/building_variants.rs` (C1 updated it; it fails if left alone); the checkpoint mutation row (`save_fields!` in
  `test_integration/authority_checkpoint_mutation.rs`); `sim_digest`; the export rule (`world_archive`); the handover
  rule (`handover/live/eligibility.rs`, `neutralise`).
- **Lifetime.** All of this is world state held on `World` (`World::places`: the Place table, `lived_ticks`,
  `next_incarnation`, `scan_after`, the machine records, `crews`, the keg lighters) and `World::free_cells`.
- **Crews (S7, §8).** A `crews` row is an anchor's cell. It is written by a granted Auto start, and removed by every
  new build at that anchor (`plan::start_build`, the commission insert), by `plan::cancel_build` and by
  `plan::complete_build`. A restore filters the list while field 64 is copied, before the table is built
  (`places::crews::filter_restored`, after the anchors are restored): a row is kept only where its anchor exists, has
  no `builder_credit` and is not `is_creative_build`, each anchor once, so the kept list is never longer than the anchor
  table. What it drops is one warning line naming the count and at most four cells. The intakes are bounded before
  that: field 64's remaining-input decode limit, the file length (12 bytes a row) at the native and autosave reads, the
  archive's size cap and the handover's bounded decode.
  `World::clear` empties every one of them beside the authorship table, so a world reset or a world change starts
  with none; a generation twin (`World::generation_twin`) starts from `World::new` and inherits configuration only,
  never Place, machine or provenance state. Per-body state that is not saved is cleared when its owner leaves: each
  player's open Hearth view and its chosen Hearth return (§6.3) when a joiner's slot is released or a seat leaves
  the world. A joined client's `RemotePlaces` map lives on its `RemoteClient` beside `region_people` and goes with
  the connection; its open Hearth window and edge-toast state are cleared by `world_exit::leave_world`. A test
  leaves a world with free cells, a machine and a Place and enters another at the same coordinates: none of it is
  there.
- **Chunk records** (S3). Free provenance is saved in each chunk's own file, not in this field, so a chunk's blocks,
  placed bits and free bits are one unit on disk. A chunk file is `Chunk::wire_bytes()` (named `as_bytes` before S3; 8,704 bytes: the
  blocks, then the placed mask), followed, only when the chunk has at least one free cell, by its free mask: 64
  little-endian `u64`, 512 bytes, 9,216 in all. One small codec on every target, `chunk_record` (new, beside
  `chunk.rs`), writes and reads it: `chunk_record::encode(chunk, free)` and `chunk_record::decode(bytes) ->
  Option<(Chunk, Option<[u64; 64]>)>`. It accepts 8,192 bytes (blocks only), 8,704 and 9,216, keeps only free bits on
  placed cells, reads an all-zero section as none, and rejects any other length, which each reader handles as it
  handles a damaged chunk today (`load_chunk_dir` sets the file aside and the chunk regenerates; `unpack_world` skips
  it, or refuses it on the web's play path; a handover import refuses it). The section goes in the same write
  as the chunk's blocks (`write_atomic_nosync`: a temporary file, then a rename), so the write is atomic against a
  process interruption: whatever an interrupted save leaves on disk, each chunk file's free bits are the ones
  written with its blocks. It is not durable against a power loss (§15) [D] (S3, review of C4, 2026-11-19): chunk
  files are written without a sync of each file, by design, with one directory sync per save. The wire codec does not change and carries no free
  bits: S3 renames `Chunk::as_bytes`, `Chunk::from_bytes` and `Chunk::feed_bytes` to `wire_bytes`, `from_wire_bytes`
  and `feed_wire_bytes` (a mechanical rename; the bytes are the same), which the chunk push, the pushed-chunk intake
  and the column hashes keep using. Every site that writes, reads, binds or digests a chunk file uses the codec:
  - writers: `save::write_first_save`, `save::write_world_folder_at`, `save::autosave_world_with`, the server's save
    (`GameServer::commit_world_files`), `world_archive::pack_world` (export and the web save) and the handover
    checkpoint pack (`handover/checkpoint/pack.rs`: every chunk it takes from memory, its owned snapshot and
    `Input::Chunk`; a file it takes from disk carries its section as it is);
  - readers: `save::load_chunk_dir` (a world, its autosave and a Keep restore) and `world_archive::unpack_world`; the
    handover member checks (`handover/manifest.rs`, `handover/checkpoint/pack.rs` and `import.rs`) accept the third
    length;
  - binders and digests: the Keep checkpoint manifest (`authority_checkpoint::manifest::entries`, whose digests
    `verify_stored` compares with the files on disk) and its stored records (`authority_checkpoint/record_set.rs`)
    take the record, not the wire bytes, so both bind the mask. `sim_digest` keeps hashing the wire bytes plus its existing
    separate `free_cells` line (built in S1), which already binds the mask, so it does not take the record [D] (S3 spec check, 2026-11-18).
  A lint, `chunk_files_use_the_record_codec`, scans production code recursively (it separates test code the way the
  pace lint does) and fails on `wire_bytes`, `from_wire_bytes` or `feed_wire_bytes` in any file but an allow-list of the
  wire sites the builder finds (`chunk.rs`, `chunk_record.rs`, `chunk_push.rs`, `chunk_intake.rs`,
  `chunk_verdict.rs`, `sim_digest.rs` and the column-hash site), each with a one-line reason in the lint and no disk
  site on it, so a new disk site cannot quietly write a chunk without its free bits. The writers get chunk and mask
  through one accessor beside `persistable_chunks` that also covers evicted chunks, and the loaders insert through a
  mask-taking variant of `insert_chunk`. The handover manifest keeps member `schema` 1 and accepts the lengths 8,192,
  8,704 and 9,216.
  A build from before S3 never reads the third length from a whole save: it refuses the newer `world.dat` before it
  reads any chunk. Only an S3 save cut short over a world whose `world.dat` is still from before S3, then opened by a
  build from before S3, can show it one; that build sets the file aside as damaged and regenerates the chunk, as it
  does for any wrong length, and never reads a free block as paid.
- **Interrupted saves.** Every native save writes its chunk files first and `world.dat` last, as its commit point
  (`save::write_world_folder_at`: "a crash before it leaves the old world.dat with new-or-old chunks"), the autosave
  likewise, and the server's save commits `world.dat` even when some, but not all, of its chunk writes failed. So
  after a crash or a failed write the save record can be older than some chunk files, or newer. As built, that
  already lets a block placed since the last commit come back both in its chunk and in the old record's inventory,
  and a block broken since be lost; this tier changes none of that (§15). What this tier promises is narrower, and
  is exactly what holds. First, without exception, against a process interruption: a surviving free block is never read as
  paid (a power loss is the limit named in §15). Second: for the rest
  of its state, what a mismatch leaves never gives a cell more than the last commit gave it, with seven named
  exceptions (the first six give more than the save that was cut short would have; the seventh gives less, a power
  block with no device), and none of which closes without a link between a chunk and the record, or staged saves (§15):
  1. a cell someone else re-built since the commit keeps its earlier author, who may then break it under the guest
     rule. It earns that author no deed: Built and Tended count only cells this run saw the player place (§7.2),
     and that set is empty after every load, so a mismatch can never admit anyone or give demolition rights;
  2. a member's block placed since the commit comes back with no author, so a guest may break it;
  3. a Hearth placed since the commit comes back with no Place, so anyone may break it;
  4. a Works block re-placed at the same cell since the commit keeps the old record, and with it capacity; a Bloomery
     re-placed over a Bloomery in the same way can also inherit the committed burn time with the old timer and stamp (the
     device and the record both follow a same-kind replace), which is no more than the last commit gave that cell;
  5. a keg broken and replaced at the same cell since the commit can inherit the last committed fuse and lighter,
     because restore reinstates a device's fuse by coordinate and the check reads only the block and the fuse. The
     replacement resumes the fuse the commit held, with the lighter the commit held, which is no more than the last
     commit's permission;
  6. a felling and its chest output commit together in memory but are saved in different places (the chunk files and
     `world.dat`): after a save cut short, the tree can be gone with its planks missing, and after a failed dedicated
     chunk write the planks can be kept while the tree stands, to be felled again. That is at most one tree's planks
     more than the last commit, the same class as a block that comes back both in its chunk and in the record's
     inventory (§15). The exception applies per affected felling: two trees felled in one chunk before a save whose
     write of that chunk fails can both keep their planks, each tree's planks being at most one tree more than the
     last commit [D] (S3, review of C2, 2026-11-18).
  7. a save cut between a chunk write and the world file can restore an old container's data under a power block
     placed since (a stocked chest broken, a lever put at its cell, the next save cut after the chunk write): the
     block gets no device (the reconcile finds the cell's entity slot taken and leaves it, §11.2 machine row), so
     it does nothing until it is broken and placed again, and the container's items are not reachable behind it.
     It gives the cell no more than the last commit gave it (a function is lost, and no item is made); same class as
     the interrupted-save exceptions above; trigger: atomic saves (§15) [D] (S3, review of C2, 2026-11-18).
  Each piece, after a save cut short or partly failed:

  | State | Lives in | What a mismatch can leave | The rule |
  |---|---|---|---|
  | Free provenance (S3) | each chunk's own file | nothing: each chunk file comes back whole. A free block a piston or a fall moved across a chunk border can come back in both chunks, or in neither | none needed: both copies of a moved free block drop nothing. No paid block stops dropping and no free bit is lost |
  | A Place's Hearth cell (S1, `SavedPlace.hearth`) | the record; the block in a chunk | a Hearth broken since the commit: the record names a cell that holds no Hearth | at every restore, after every saved chunk file is in (`save::apply_world_save_state`; a cell whose chunk is not in memory then has no chunk file, so it regenerates from worldgen, which places no Hearth: it counts as missing, though the ordinary Places step's sweep keeps its unloaded-column guard), a Hearth Place whose `hearth` cell holds no Hearth is made Removed on the record's lived day, restorable for 3 lived days as any removed Place; a village Place's `hearth` that names no Hearth becomes `None`. In play no Place stands without its Hearth either: every path that can clear a Hearth's cell removes the Place at once (a break, §3.1, and an operator's `worldedit::write_cell`, §7.5), and the first thing every Places step does is the same check over every standing Place, a sweep for any route nobody has found, as the machine step sweeps orphaned records. So after a whole save the restore check finds nothing |
  | A Hearth no standing Place names (S1) | a chunk | a Hearth placed since the commit (its founding is not in the record), or, after a failed chunk write, one whose Place the record already holds as Removed; also, with no save cut short at all, a Hearth in a pace-0 world and one an operator's world-edit command wrote | it founds nothing, opens no window and counts in no rule; it is broken by hand as an ordinary placed block and drops itself; placed again, it is judged as any placement (§3.1) |
  | Machine records (S3, `SavedMachine`; its device in field 41) | the record; the block in a chunk | a record whose cell no longer holds its Works block, or holds one of another kind; a Works block with no record | at every restore, in the restore function that runs the Hearth sweep (`SweepScope::AfterRestore`, after chunks and devices are in), every power device whose kind is not `power::device_kind_for_block` of the block now at its cell is dropped, then every power block with no device gets a fresh one of its kind (`power::reconcile_devices_with_blocks`; this generalises the Works-only rule of C2, and only a cell whose column is in memory is checked: a device in a chunk that is not loaded is left as it is), and then power is seeded ONCE from the devices that survived (`power::reseed_on_load`, at the end of the device check in `places::works::restore`; nothing seeds power before it, so a device the check dropped is never enqueued itself and nothing is seeded twice) [D] (S3, review of C2, 2026-11-18). **The consumers beside every device the check dropped are enqueued in that one seed** [D] (S3, review of C2g, 2026-11-18): a powered rail saved lit beside a lever that is no longer there reads its lit state from its own saved metadata, and a seed that enqueued only the surviving devices would leave it powered for good, accelerating carts; the neighbours of the dropped device (a rail, a lamp, a gate, a cable, a keg) are recomputed by the next power tick from the devices that are left. So a lamp's device left under a Sawmill by a cut save never turns it back into a lamp; then a record whose cell holds no Works block of its kind is dropped (a stale Sawmill record at a Stone Mill with its matching device drops the record and keeps the device, and the Stone Mill then gets a fresh record), and a Works block with no record gets a fresh one (§5.6); `capacity::count` counts only a record whose cell holds its kind. A mill of the same kind re-placed at the same cell since the commit keeps the old record and counts as working until that record's last output is 24,000 ticks old, as the last commit counted it: capacity only, never an item, a permission or membership (§15) |
  | Scan bytes, Life, capacity, rungs, asks, the day mark (S1) | the record | they describe the chunks as last scanned and counted | they roll back with the record to what the last commit held, and the next sweep and recount (§3.4, §4.2) measure the chunks as they stand |
  | Founder, members, pending rows and Welcomes, incarnations, `lived_ticks`, `scan_after` (S1, S2) | the record | none: they describe no cell | they roll back whole, so an admission or a Welcome since the commit is lost, never gained |
  | Keg lighters (S2, `SavedPlaces.lighters`) | the record, with each keg's fuse (`charge`, field 41) in the same commit; the keg block in a chunk | a keg broken since the commit: a row and a fuse for a cell that holds no keg | a row is cleared when its keg is removed in play, and at every restore a row whose cell holds no `BLASTING_KEG` whose fuse burns is dropped as the fallback (§7.5). So no row outlives its keg except by exception 5: a same-cell replacement keg inherits the last committed fuse and lighter, which restores no more than the last commit's permission. No row is otherwise given to a keg the commit did not hold burning |
  | Shelf baselines (S1) | the record, with the Shelf's contents and meta byte | none: one commit holds both | a baseline whose cell holds no Commons Shelf is dropped at restore; a Shelf placed since the commit has no contents, so its byte is 0, as built |
  | Authorship (Tier 2; S2 reads it for Built, Tended and the guest rule) | the record | a block placed since the commit comes back with no author; a cell re-placed since keeps its earlier author | as built, `World::reconcile_authors` drops an entry whose cell is no longer placed. A block with no author counts for no deed and is anonymous under the guest rule, as a block from before Tier 2 is. A re-placed cell's earlier author is read as the last commit recorded it (§15) |
  | Plan builds (Tier 2; S3 decides each cell) | the record (the anchor's cursor and `locked_materials`); the cells in chunks | cells placed since the commit stand beyond the saved cursor | as built, the build resumes from its saved cursor. First, at the restore itself and before anything can tick, edit or cancel, every remaining cell that already stands exactly as designed is presettled (§6.2) [D] (S3, review of C3c, 2026-11-19): a paid one debits its unit from the lock there and then, before any guard is asked, a free one debits nothing, and a save adds the debits of those still standing back, so a mixed cut (the paid block's chunk new, an earlier cell's chunk old) cannot let an earlier air cell spend that unit, and a guard cannot refund a paid block that stands. A cell that already stands when the stamp reaches it is otherwise settled by its own free bit (below), and any other cell is decided again, so a paid cell takes from what is still locked and a free cell takes nothing: nothing is paid or refunded twice. A cell that already holds exactly the Works block the Plan would stamp there (the mill's chunk reached disk, the cursor did not) is settled as stamped, before any guard for a new write is asked [D] (S3, review of C2, 2026-11-18): the placement rule (a Stone Mill whose natural stone was mined away since), the Commons check, the guest rule and the foreign-Plot check protect a write, and none happens there. Its locked material is consumed, never refunded, and the cell gets its device and record if missing; another Works block or a Hearth there is still skipped at no cost. A stamp also never destroys stored items [D] (S3, review of C2, 2026-11-18): a cell that holds a container (a chest of any tier, opened or not, a Shelf, or a block entity that holds items: a furnace, a vendor's stock, an auction lot, a grave, a dispenser or dropper, a composter, a campfire's food, an item frame) or any other store the blast's spill code is written for (a Steam Generator that holds fuel, a Drying Rack that holds a log, a saved Latent Print) is skipped at no cost, as a Hearth is (`places::protect::holds_stored_items`, the one recogniser, which names every block that holds a player's items [D] (S3, review of C3b, 2026-11-18); a test pins its list and records beside it what `explosion::spill_block_contents` does today), and `plan::release_power_device` removes a power device only, never a container's data. **An exact container match is settled too** [D] (S3, review of C2g, 2026-11-18): a cell that already holds exactly the block the Plan would stamp and that `holds_stored_items` names (the chest's chunk reached disk, the cursor did not) is settled as stamped BEFORE the container guard skips it: nothing is written, its contents are untouched, and it is settled by the standing block's own free bit (a paid chest consumes one locked unit when one remains, a free one consumes nothing; never the decision made now), so no second chest comes back with the leftovers. A plain block that matches is settled too [D] (S3, review of C3b, 2026-11-18): every exact match (a Works block, a container, any other block, a lit twin counting as its unlit block) is settled by the standing block's own free bit and never written again: a free block consumes nothing, a paid one consumes one locked unit when a unit remains, whatever the Place says today, so a replay pays each paid cell once and refunds nothing for a block that stands; a different container is still skipped. Accepted consequence: a player who places by hand the very mill the Plan would stamp at that cell, or the very chest, loses that Plan's locked mill or chest, which is a loss, never a gain; and the same holds for an ordinary block [D] (S3, review of C3c, 2026-11-19): in a self-build, a matching PAID block placed by hand ahead of the stamp consumes a locked unit without adding a block, while a matching FREE one consumes nothing. In a commission, which holds its materials outside the anchor, a matching FREE block standing at a commissioned cell is reported once to the commission's refund path and its unit comes back, and a matching paid one keeps the unit. A settlement writes nothing, notes no author and leaves the seen set alone. The plaque is written paid (§6.2) |
  | A mined-out chunk's file | deleted by the save before its commit | nothing this table reads | an all-air chunk holds no Hearth and no Works block, and no free cell, since writing air clears the bit |
  | Hearth views, the Hearth return (S1, S4) | memory only | nothing | not saved |

  After a whole save every rule above changes nothing, so restore-equivalence (§11.1) and a Keep restore's check
  that it rebuilt the server its checkpoint binds both still hold, with one accepted exception on the Plan row
  [D] (S3, review of C3r, 2026-11-19): a matching PAID plank placed by hand ahead of a build's cursor, then a clean
  save, then a cancel. Cancelled at once, the build refunds its full lock; reopened first, the restore presettles
  the plank and debits one unit, so the cancel refunds one unit less. That is a loss, never a gain, and it is
  accepted (the hand-placed plank stands for the unit). Tests cut a save after any number of chunk writes
  and before `world.dat`, through a test-only cut in `write_world_folder_at`, `autosave_world_with` and
  `commit_world_files`, as `save::first_save_cut` and `joiner_stage::Cut` already do for the first save and the
  joiner sidecars.

**As built (S1).** Field 64 is written with its whole layout, every later slice's row present and empty, by
`places_save::capture`, and restored by `places_save::restore` after the chunks are in (Spec 02, "Tier 3 S1: the Places table
and field 64" and "Layout revision 10 and the Hearth"). The save is present when the pace is not 0, or `machines` or `crews`
is not empty; `shelf_days` alone never. Export (`world_export::scrub_for_export`, and again on an unpacked hand-made archive)
sets founders to `None` and empties members, pending rows and lighters; a handover maps the keys and refuses a copy that still
names a split-screen seat. An invalid row is a warned drop, never a refusal. The interrupted-save check is the restore-time
Hearth and lighter sweep (`SweepScope::AfterRestore`: a cell whose chunk is not in memory is missing) and the in-step sweep
(`LoadedColumns`: an unloaded column is no evidence); the test-only `save::save_cut` stops a save after any number of chunk
writes at all three save sites. Pinned by `test_integration/places_save.rs`, `places_interrupted.rs` and `places_restore.rs`
(the restore-equivalence test).

**As built (S2).** No save number moves: the format stays at 64 fields and layout revision 10, and field 64's layout was
already whole from S1. S2 fills `members` (with each member's `last_name`), `pending` (every field but `seen`) and
`lighters`, all in `places_save::capture`, and restores them in `places_save::restore`, where a pending row's `seen` is
empty and a lighter whose cell holds no burning keg is dropped (`save::apply_world_save_state`, and at every Places step).
The seen set, its kept marks, `Places.due_kegs`, `Places.roster` and `Places.standing_deeds` are runtime only and never
reach a save, a checkpoint, a handover or an export. The operator's `standing_deeds` is never saved either: it starts from
the launch flag or the environment at every start (§7.2). An export empties founders, members, pending rows and lighters
(`an_exported_world_keeps_the_turn_and_drops_the_members`), and a handover maps seat keys to the source's npub, keeping one
row per key (§7.4). A world saved before S2 holds none of these rows and loads as before.

**As built (S3, step C4): chunk records.** `chunk_record.rs` (beside `chunk.rs`, every target): `encode(chunk, free:
Option<&FreeMask>) -> Vec<u8>`, `decode(bytes) -> Option<(Chunk, Option<FreeMask>)>` (`FreeMask = [u64; 64]`) and
`is_record_len(u64)`; the three lengths are `BLOCKS_LEN` 8,192, `WIRE_LEN` 8,704 and `FREE_LEN` 9,216. `Chunk::as_bytes`,
`from_bytes` and `feed_bytes` are now `wire_bytes`, `from_wire_bytes` and `feed_wire_bytes` (the bytes are the same; the
unrelated `RecoveryBundle::wire_bytes` byte count became `packet_bytes`, so the lint can read the name whole). `World` has the
one accessor `persistable_free_mask(key)` (the mask of a chunk held live or evicted, so eviction keeps a chunk's free bits in its
file), `chunk_record_bytes(key, chunk)` (the record the saves, the export and web save, the Keep manifest and records and the snapshot's owned copy call; the borrowed handover input calls `chunk_record::encode` directly, for its digest and its payload) and `insert_chunk_with_free(cx, cy, cz,
chunk, free)` (the mask-taking insert: a loaded chunk with no section leaves the cell with no mask; a section the evicted
store holds is left as it is). Every site, by name:
- writers: `save::write_first_save` (the staged first save), `save::write_world_folder_at` (the manual save and an import),
  `save::autosave_world_with`, `GameServer::commit_world_files` (the server's save; its first save is `write_first_save`),
  `world_archive::pack_world` (export, the web save, `strip_secret_from_archive`), and the handover pack
  (`handover/checkpoint/pack.rs`: `Snapshot::take`'s owned copy, `Input::Chunk(chunk, mask)` and the digest of it; a file taken
  from disk is carried as it is);
- readers: `save::load_chunk_dir` (a world, its autosave and a Keep restore), `world_archive::unpack_world` (lenient, and the
  strict `unpack_world_to_play`), and the handover member checks (`handover/manifest.rs`, `check_member` in `pack.rs` and
  `validate_member` in `import.rs`, all through `chunk_record::is_record_len` and `decode`); a received handover chunk file is
  read by `load_chunk_dir` once the world is opened;
- binders: `authority_checkpoint::manifest::entries` and `GameServer::record_set_of` (each chunk's record);
- wire sites, which keep the wire codec and are the lint's allow-list: `chunk.rs`, `chunk_record.rs`, `chunk_push.rs`,
  `chunk_intake.rs`, `chunk_verdict.rs` (the column hash) and `sim_digest.rs` (a test-only module today, so the lint never
  reads it; it is listed so that it stays a wire site if it ships).
No site the spec's list missed was found: the console's archive check reads member names only, and
`handover/live/personal_adapter.rs` only syncs the chunk files it already wrote. Tests: `chunk_record::tests`, the lint
`test_integration/chunk_record_lint.rs` (`chunk_files_use_the_record_codec`) and `test_integration/chunk_records.rs` (every
writer and reader, every cut point of the three save sites for a free block, a block moved across a chunk border, three
cut autosaves, a broken mill and a newly placed one, a pre-S3 folder, a world left behind, and a resumed Plan from real files,
with and without `--no-lend`). The fall case of the border test is the pure carry test, since no classed block falls. Review of C4 (C4f, [D] (S3, review of C4, 2026-11-19)): `pack_world` refuses a tar larger than the reader's
`MAX_IMPORT_DECOMPRESSED_BYTES`, counting headers, padding and the trailer (a counting writer under the tar builder; the
inner `pack_world_within` takes the limit), so a blob the reader would refuse never replaces the last playable copy: the web
save and the web import re-pack return the error before any IndexedDB write, and the export funnel (native export, the web
backup and `.axeprofile`) returns it before any file is written. `pack_world` appends chunks in coordinate order, so equal worlds
pack to equal bytes. Decoding and encoding drop a free bit on an air cell as on an unplaced one (`Chunk::placed_solid_words`).
The lint also pins the number of wire-name references in each allowed file and fails a production
`chunk_record::encode(.., None)`. [D] (S3, review of C3r, 2026-11-19): the pins are now per FUNCTION (each wire
reference must sit in the function the list names, and the one production call of `chunk_record::encode` in
`World::chunk_record_bytes`), so a call moved into a wrapper in an allowed file fails, and an import that renames the
module or the encoder (`use crate::chunk_record as ..`, `chunk_record::{encode as ..}`, `{self as ..}`, a glob) fails
outright. The mixed-cut replay under `--no-lend` is no longer pinned or ignored: C3r's restore-time reconciliation
fixed it, and `a_plan_build_resumed_after_an_interrupted_save_pays_nothing_twice` runs it.

**As built (S3).** A chunk record carries the free mask when required. Wire chunks use the original bytes and keep the provenance on the authority. Mill records are in field 64. The cut-save limits are recorded in §15.

**As built (S5).** Block 384, `BLOOMERY`, takes the next id, so `SAVE_LAYOUT_REVISION` moves 11 to 12 and the footer is 76
(64 `WorldSave` fields + 12; `FOOTER_FIELD_COUNTS` gains `(76, [64])`); no field was added (Spec 02, "Layout revision 12
and the Bloomery"). A footer-75 save still loads and a footer-77 save is refused as newer. Nothing new is saved: the burn
time is `fuel_ticks_remaining` in the device's `fuel` (field 41), the production timer is `SavedMachine.timer` and `kind` 2
was already read by `works::restore`, which clamps a Bloomery's timer to at most 399 and its burn time left to one coal's
4,800 for any save, and drops a Bloomery
record at a cell that holds no Bloomery, as for every kind. `closed_asks` is not saved (§11.1). Pinned by a
Bloomery saved at timer 396, reopened and checkpoint-restored, which puts out one ingot exactly as the uninterrupted run
does (`a_bloomery_restored_one_step_before_output_puts_out_one_ingot_as_the_uninterrupted_run_does`).

### 11.3 Wire
`PROTOCOL_VERSION` bumps once per slice that adds ids or wire fields.

**Packet 80, `PlaceState`**, authority to joiner:

```
PlaceStatePacket { seq: u32, full: bool, places: Vec<PlaceView>, gone: Vec<PlaceGone> }   // at most 64 of each
PlaceView { cx: i32, cz: i32, incarnation: u32, hearth_y: i16, stage: u8, village: bool, alive: bool, plentiful: u8 (bits),
            free: u8 (bits), safe: bool, fed: bool, turning: u8 (rung or 255), step: u8 (0 to 3),
            you_are_member: bool,
            asks: [u8; 3], closed_asks: u16,    // asks and closed_asks appended in S5 (protocol 105); 29 bincode bytes
            works: [Option<WorkView>; 4] }      // appended in Tier 3 S9-9 (protocol 111): 33 bytes with no Work, 47 with one
WorkView { stone: [i32; 3], state: u8, flags: u8 }   // `works_wire`; slot = Work id - 1 (ids 1 to 4)
PlaceGone { cx: i32, cz: i32, incarnation: u32 }
// `plentiful` is the rung bits (`Rung::index()`): Food 1, Wood 2, Stone 4, Iron 8, Air 16. Only `free` is `Material::bit`:
// Wood 1, Stone 2, Iron 4.
```

- **Interest**: the Places with at least one column the joiner has been pushed (`ClientChunkPush::sent_columns`, as
  `region_people` uses). Since Tier 3 S9-9 also the source Place of every Great Work halo over a held column
  (`places::boons::halo_sources_at_column`, one bucket per column), so a joiner standing in a Lighthouse's halo
  outside every footprint hears of the Place whose gift covers it.
- **`works`** (S9-9): one slot per Work id (1 to 4) of this Place's incarnation: the Foundation Stone's cell, a state
  (Under way 0, Raising 1, Raised lesser 2, Raised full 3) and per-viewer flags (thanks waiting for you 1, has
  garlands 2, you left a garland 4, a villager hand ready 8). No name, key, count or progress. The joined client
  draws from it the Site Board's Work row, the waiting-thanks light, a raised Work's halo for its own quiet-nights
  reading, the raising confetti and the raising-day plaque window. The private windows are packet 85, `WorkView`
  (Spec W §8, Spec 04 v111).
- **Incarnation** (saved, `SavedPlace.incarnation`): every newly founded Place, a Hearth's or a village's, takes
  `SavedPlaces.next_incarnation`, and the counter moves on by one. A removed Place restored within its 3 lived days
  (§3.1) keeps its incarnation: it is the same Place. A Place founded at a key whose earlier Place was forgotten gets
  a new, larger one, so the two can never be mistaken for each other.
- **Sequence** (per connection, never saved): every `PlaceState` packet sent to one joiner carries `seq`, that
  joiner's delivery number: 1 for the first packet of its connection and one more for each packet after, whatever it
  carries (views, a change to `you_are_member` alone, `gone` entries, a part of a full snapshot). The server keeps it
  in the joiner's `PlaceSent` (the `PeopleSent` pattern) and never resets it while the connection lasts (it cannot
  wrap: at a few packets a step a connection would need decades).
- **What the client keeps**, in `RemotePlaces`: for each key the incarnation and the `seq` of the delivery that last
  set it, and whether that was a view or a `gone` (a tombstone); and one `floor`, the `seq` of the last full
  snapshot's first packet. On receipt: a packet whose `seq` is below `floor` is ignored whole (it was sent before
  that snapshot). Otherwise each entry, a view or a `gone` for a key, is compared with what the client holds for that
  key: a higher incarnation replaces it; a lower one is ignored; the same incarnation replaces it only when the
  packet's `seq` is higher than the stored one. A `gone` that is taken turns the entry into a tombstone (the place
  stops answering `boons_at`); a view that is taken makes it live again. So a delayed packet never undoes a newer
  one, a place that left interest and came back is shown again, and a Place founded again at the same key replaces
  the old one.
- **Tombstones** are kept until a newer delivery for the key replaces them, the map is cleared, or the map would
  pass its cap of 2,048 entries (live views and tombstones together; live views are bounded by interest, far below
  it). Then the tombstones with the lowest `seq` go first, and `floor` rises to the highest `seq` dropped, so an old
  packet for a dropped key is still ignored by the floor rule [P].
- **Full snapshot**: the first thing on every connection (a join, a reconnect, a different world) is a full
  snapshot of the Places in interest, sent in one Places step: its first packet has `full: true` and the next ones
  `full: false`, at most 64 views each, with consecutive `seq`. The server sends one per connection. Until the client
  has taken it, the client is *waiting*: it applies nothing and holds every `PlaceState` packet it receives, the
  snapshot's own `full: false` packets included, at most 256 [P]; past that the oldest held packet is dropped with a
  warning (both shipped transports deliver in order, one reliable QUIC stream and WebSocket, and the snapshot is sent
  first, so this bound only guards memory). When the `full: true` packet arrives the client takes it: it drops every
  entry, view or tombstone, whose stored `seq` is below the packet's (while waiting, none), sets `floor` to the
  packet's `seq`, applies it, then applies the held packets in `seq` order by the rules above, so those below `floor`
  are ignored and the newer ones land after it. Once the client has taken a snapshot, a `full: true` packet whose
  `seq` is not above `floor` (a duplicate, or an older one) is ignored whole, before anything is dropped; one above
  `floor` is taken as above, dropping only the entries older than it.
- **Changes**: after that, changed-only. The server keeps per joiner the last view it sent for each key in interest,
  with its incarnation (`PlaceSent.told`, as `PeopleSent.told`), and sends a view when it differs. A change to
  `stage`, `alive`, `plentiful`, `free`, `safe`, `fed` or `you_are_member` goes out on the next Places step (20
  ticks); a change to `step` and `turning` alone (which rung is Turning goes with its step) at most once per 200 ticks.
- **Gone**: when a told key's Place is removed or forgotten, or leaves the joiner's interest, a `gone` with the
  incarnation it was told under is sent once and the key leaves `told`. If the Place comes back into interest, or a
  removed one is restored, it is told afresh as a new view with a higher `seq`.

`step` is the one coarse step of the Turning rung (never a bar and never a number). One authority helper,
`places::state::step_of(rung) -> u8`, builds it for both `PlaceView` and the Hearth view (`HearthViewBody.materials`):
a rung whose state is not `Turning` has step 0, whatever its progress (a Plentiful rung on the way down sits in the
same range of progress and still has step 0); a `Turning` rung has `min(3, (progress - 500,000,000) / 125,000,000)`
(the rung is Turning only from 500,000,000 and below 10^9, §4.3). Clients only map the step to words, 0 "just
begun", 1 "under way", 2 "well on", 3 "nearly there", and never work one out. `PlaceView.step` is the step of the
rung `turning` names, and 0 whenever no rung is Turning; the wire carries the step and never the progress value, so
a player cannot work out a time to plenty (J5). The pure test
`a_rungs_step_is_zero_unless_turning_and_rises_at_each_eighth` checks 499,999,999 (Scarce, 0), 500,000,000 (0),
624,999,999 (0), 625,000,000 (1), 749,999,999 (1), 750,000,000 (2), 874,999,999 (2), 875,000,000 (3), 999,999,999
(3), Plentiful at 1,000,000,000 (0) and a Plentiful rung fallen to 700,000,000 (0).

No name and no key is in it. A test destructures `PlaceView` exhaustively and pins its serialised size at **24
bincode bytes** (`bincode::serialize`, as the `RegionPeople` test pins its own 10; not `size_of`): `cx`, `cz` and
`incarnation` 4 each, `hearth_y` 2, and ten fields of 1 (`stage`, `village`, `alive`, `plentiful`, `free`, `safe`,
`fed`, `turning`, `step`, `you_are_member`). `village` is true for a village Place and false for one a player
founded with a Hearth; with `hearth_y` it is what lets a client tell a village with no hearth from a village with
one and from a Hearth-founded Place (§3.1, "The client's prediction"); it is constant for a Place's life, so it
adds no change class.

**Prediction, and how a wrong one is corrected.** The joined client answers `boons_at` from its `RemotePlaces` map
(live views only) to predict: placement without a take, the eat animation. The authority alone decides whether an
edit was free, when it applies it. From S3 each placement carries the client's claim, a `free: bool` captured when
the client predicts the edit (the game loop keeps it beside the edit, as it keeps a use tag) and carried with that
edit wherever it waits:
- **Mirror**: `InputPacket.edit_free: Vec<bool>`, appended, index-aligned to `block_changes`. On the client the claim
  is a member of `PairedEdit` (`remote_client.rs`), so an edit trimmed from one packet, or held back for a later one,
  keeps its own claim, and `set_input_edits` writes `edit_free` from the same list it writes `block_changes` from. On
  the server `InputHand` gains `edit_free` beside `edit_hands`, and each edit of an `EditGroup` keeps its claim beside
  its hand (`edit_queue.rs`), so a deferred edit is judged with the claim it was made with. An input whose
  `edit_free` length differs from its `block_changes` length is malformed: every edit in it is refused and sent back
  (`send_back_refused_edit`), with its use tags refused, as for any refused edit [P]. The claim for any non-placement
  edit (a break or a use) is `false`, and a `true` on one is ignored: the server reads the claim only for a placement
  (no break, no use it explains, a block that is not air), never refusing a break or a use for it [D] (S3, C5 brief,
  2026-11-18). The pack-flight branch of the intake, which clears `edit_hands`, clears
  `edit_free` too, and every `InputPacket` literal gains the field [D] (S3 spec check, 2026-11-18). The client's claim is `free_here` on
  its own view: `class_of(block)`, the Place's `free` bits from `RemotePlaces`, and false in Creative. The client queue
  sites: `window_ops::PendingEdits` carries the claim beside each edit; `PairedEdit` gains a fifth member;
  `serialize_input_within_cap` counts its byte; `edit_queue`'s `(BlockChange, Hand)` becomes a claim-carrying pair
  and its memory-bound test is updated with the new size; the Strict journal recipes keep the claim.
- **Strict**: `ActionIntent::Edit` gains an appended `free: bool`, and so does `ActionIntent::DoorPlace`. The
  client's journal recipe for each keeps the claim, so a replay sends the same one. `serve_strict_door_place`
  decides once, from the bottom cell, for both halves, and both cells get the same provenance bit; a free claim found
  not free refuses the door through `refuse_door` with `RefusalKind::StaleWorld`.
- **A Mirror door** is a bottom half placed as an ordinary edit (with its claim) and a `DoorUpper` use edit. The top
  half takes the provenance of the bottom half's cell when it lands, so the two halves never differ, and a top half
  over a refused bottom is refused as built.

One rule in both modes: **a placement may always be paid; it is free only when the client claimed free and the
authority finds the cell free.** So:
- **Claimed paid, found free** (the place rose before the client heard): accepted as a paid placement. The client
  took one block; the server's copy takes one too (Mirror's shadow through `check_placement`, Strict's staged
  `place_window`); the cell gets no free provenance and drops as a paid block. Both copies agree and nothing needs
  correcting; the player paid one block they need not have.
- **Claimed free, found not free** (the place slipped, or a modified client): refused, whenever `free_here` is false at
  the server, a block outside every class included; it is never converted to paid. `NotFree` is a separate check in
  `process_one_edit`, made before `validate_block_edit`. Mirror: the edit is refused with the new `EditRefusal::NotFree`
  (it costs the shadow nothing) and the real block is sent back
  (`send_back_refused_edit`); the client took nothing and the shadow takes nothing, so no inventory needs
  correcting. Strict: `refuse_strict_edit` with `RefusalKind::StaleWorld`: the block is put back, a `Refused` row is
  recorded and `queue_live_correction_replace` sends the whole window; later in-flight actions become
  `Superseded`, as for any refused Strict edit. Either way the client predicts again from its newer `PlaceState`.
- **Local seats** (standalone, and a lending host's seats) read the authority's own Place table and never mispredict.
This adds no correction path: both outcomes use the acceptance and refusal paths each mode already has.

**As built (S3, step C5: the free claim on the wire, protocol 104).** One decision, made once at each end, and one
refusal, in both modes.
- *The client's capture.* The game loop's placement arm decides `free_here` on its own view once, at prediction, before
  any taker runs: a local seat reads the authority's table (`places::hooks::free_placement`), a joined seat the Place
  views it was told of (`places_client::free_placement`: `class_of(block)` against `PlaceView.free`, the `Material::bit`
  bits Wood 1, Stone 2, Iron 4; false in Creative, in a world with no pace and under `--no-lend`). A free placement runs
  no taker (`places_client::decide_then_take`), so the client takes nothing for it, hotbar auto-refill included. The
  answer is the edit's claim. A joined client's own world gets no free bit (only the server holds provenance).
  Browser guests on dedicated servers use local block edits and mining drops (Spec 04 §4.2). Their placements use
  inventory and their Hearth window shows no free classes. The native joiner checks that its hand still has a
  pattern available after outstanding item requests before it claims a placement as free. Mirror waits for the
  authority's block update before a free placement is visible or interactable. A match on the existing authoritative
  voxel needs no extra acknowledgement.
- *Where a claim waits.* Mirror: `window_ops::PendingEdits.frees` (`push_claimed`, `push_stamped`; `take` returns a fifth
  list) into `InputPacket.edit_free`; `remote_client::PairedEdit`'s fifth member keeps it through trimming and hold-back;
  `serialize_input_within_cap` counts its byte; on the server `InputHand.edit_free`, and each `EditGroup` edit is
  `(BlockChange, Hand, bool)` (`edit_queue.rs`), so a deferred edit is judged with its own claim. The high bit of a valid
  `EditHand` slot marks a hand placement and its item and slot are stamped before the take. This distinguishes a paid
  placement racing a write to the same cell from an unrelated world edit. Strict:
  `ActionIntent::Edit` and `ActionIntent::DoorPlace` carry `free` as their LAST field (`strict_edits::place_joined`,
  `strict_doors::place_door_joined`), and the journal's `EditRecipe` keeps it (`EditRecipe.free`, after `slot`), and resend transmits the retained intent bytes with the original claim. A Strict seat places with its main hand. Neither journal nor action is saved across a restart, so the
  appended field changes only how a peer from before 104 decodes, which the protocol bump already refuses at join.
- *Every server read.* Mirror: `HostedServer::judge_free_claim` in `process_one_edit`, before `validate_block_edit`.
  Strict: `serve_strict_edit` decides in its `StrictEdit::Place` arm and `serve_strict_door_place` after the room check,
  each before its boxed closure (the decision is moved into `place_window`); a mined break reads no claim. The decision
  is `places::free_here` on the server's own world: **claimed free and free here, free** (nothing taken from the shadow
  through `check_placement(_hand)` or from Strict's staged window through `place_window`, the free bit set after the
  placed bit and the author, no Built row); **claimed paid, paid**, even where the cell is free (the client took one,
  the copy takes one, both windows agree); **claimed free where it is not free here, refused, never paid**, a block
  outside every class and open land included. A door is one claim: Strict decides once from the bottom cell and
  both halves get the one bit; Mirror's bottom half is an ordinary edit with the claim and the `DoorUpper` top takes the
  bottom's bit as it lands. The server remembers a refused free bottom for the immediately following matching
  upper edit from the same joiner and life, even across a tick or packet boundary.
- *The refusals.* Mirror: `EditRefusal::NotFree` (host-internal, no wire), the real block sent back, nothing taken.
  Strict: `refuse_strict_edit` (or `refuse_door` for the whole door) with `RefusalKind::StaleWorld`; the block (both
  halves of a door) is put back, one `Refused` row and one window correction as for any refused Strict edit. A length
  mismatch between `edit_free` and `block_changes` refuses every edit of the input with its use tags (after the Strict
  fail-closed guard, which an input with edits on a Strict seat still trips). The pack-flight branch clears `edit_free`
  with the edits. Refusals of malformed claims and edits during a pack flight run after the freshness check and
  emit one undo per paired use. No correction path was added; the owed-correction code is unchanged.
- *`--no-lend`* (BRIDGE, §15): a joiner there never claims free (`PlaceView.free` is sent as 0), and a claim of true from a
  modified client is refused like any stale one, `NotFree` in Mirror and stale-world in Strict.

**Packet 82, `HearthView`**, request and reply (voice is parked and no longer holds 82). The Hearth window is a
private view, asked for by the player who opens it and sent to nobody else; it is never one of the block views
streamed to everyone holding a chunk (`block_views`).

```
client to server: HearthRequest { hearth: [i32; 3], op: Open | Refresh | Close, incarnation: u64 }
server to client: HearthReply   { hearth: [i32; 3], incarnation: u64, view: Option<HearthViewBody> }  // None: closed
HearthViewBody {
  stage: u8, alive: bool, quiet_line: bool,
  materials: [(state: u8, step: u8); 5],       // Short, Turning, Plentiful; step from step_of, 0 unless Turning
  asks: [u8; 3], free: u8 (bits),
  members: Vec<Text<32>>, more_members: bool,  // at most 64 names, alphabetical, then "and others"
  guests: Vec<(token: GuestToken, name: Text<32>)>,  // at most 16
  you_are_member: bool, may_welcome: bool,
  stocked: bool, waiting_for_time: bool,       // v120, §11.4
}
GuestToken = Seat { seat: u8 } | Joiner { slot: u8, generation: u32 }
```

- `Text<32>` is the bounded text type `quest_wire` uses; every name is sanitised (`display_text::sanitise`, §11.4)
  before it is bounded. A full body is about 3 KiB.
- **Outside the action queue.** Quest and pack views are asked for through typed actions (`ActionIntent::Quest`,
  `ActionIntent::Pack`). A `HearthRequest` is not: it changes no window, block or standing, so it needs no place in
  the typed order and is served on arrival in both inventory modes, like a chat line. Only the Welcome below, which
  changes standing, is a typed action.
- **Who can hold standing.** A body's standing key is `AuthorKey::Local(seat)` for a local seat (seat 0 and every
  split-screen seat after it, standalone, on a lending host and `--solo-hosted`) and `AuthorKey::Npub` of the
  verified key for a joiner. A joiner with no verified key has none, can never reach standing and is never listed.
- **Guests** are the present, living bodies standing in the footprint that have a standing key and are not members.
  Each is named by a token. A joiner's is `Joiner { slot, generation }`, the slot's connection generation
  (`ServerPlayer.attach_gen`), valid while `GameServer::is_joiner_of_gen(slot, generation)` holds; a reconnect gives
  the slot a new generation, so every token from before is stale. A local seat's is `Seat { seat }`, valid while that
  seat is present and alive (in standalone, a seat of `GameState`; on a hosted world, a slot whose `server_simulated`
  is false). The two kinds are told apart by the variant, never by a reserved generation number. **One rule lists them**
  (`places::standing::guests_of(place, candidates)`): a candidate is a body with its standing key, token, roster name,
  position and whether it is alive; a guest is a living candidate standing in the Place's footprint with a standing
  key who is not a member and is **not already welcomed in this Place**, at most 16, sorted as the window sorts them
  (lower-cased name, then token). The window's list and the Welcome's token check both come from it, each fed by
  the one candidate source of its authority (`HostedServer::guest_candidates`: its players, a local slot as `Seat`
  under `AuthorKey::Local`, a joiner with a verified key as `Joiner` under its npub, a keyless joiner never; a
  standalone `GameState`: its seats). A lending host's own window and its local Welcome use the server's source, so a
  host seat sees, and can welcome, joiner guests. A welcomed guest leaves the list, so every listed guest has a
  working button; `HearthViewBody` is unchanged by it.
- **Incarnation of a view**: the client allocates it [P]. Each `Open` carries a new number from the client's own counter
  for that connection (1 for the first `Open`, one more for each after; `u64`, never reused while the connection
  lasts); its `Refresh` and `Close` carry the same number. The server keeps, per joiner slot, the hearth and
  incarnation of the one open view and the highest `Open` incarnation it has taken, all cleared when the slot is
  released (so a new connection starts again from 1), and ignores a `Refresh` or `Close` whose incarnation is not the
  open view's and an `Open` whose incarnation is not above the highest taken. Every `HearthReply` carries the
  incarnation it answers, and the client drops a reply that does not match its own open view (a reply to a view it
  closed or replaced, or one that arrives after it died). The client closes its window on its own death and on
  leaving the world; after a respawn or a reconnect a new `Open` is a new view.
- **Reach and life of the view**: `Open` is answered only when the requester's body is within the reach a container
  open uses and the Hearth stands; otherwise `None`. While it is open the server sends a fresh body when anything in
  it changes, at most once per 20 ticks, and `None` when the body leaves reach, the Hearth is broken, or the player
  dies or disconnects; the client's `Close` ends it. A `Refresh` is answered at most once per 20 ticks. One open view
  per player; a new `Open` closes the old one. S1 sends `members` (the founder) and an empty `guests`; S2 fills both.
- **Local seats** (standalone, a lending host's and `--solo-hosted` seats, split-screen included) open the same window
  from the authority's own table, with no packet: `hearth_ui` builds the same `HearthViewBody` through the same
  function the server uses (`places::standing::view_body`), with the same reach, guest and token rules.
- **Welcome** (S2) is `ItemAction::Hearth { cell, op: HearthOp::Welcome { token } }` for a joiner, and a direct call to
  `places::standing::welcome(world, cell, actor, token, candidates, today)` for a local seat: one function decides
  every welcome for every path. It refuses unless standing is on (a pace, not Creative: the gate of `hooks.rs`),
  a standing Place's Hearth stands at `cell`, the actor's key is a member, the actor is within reach (a joiner's is
  the reach a container open uses on the server, `container_in_server_reach`; a local seat's is the one the Hearth
  window uses, `container_in_reach`), and the token names a guest in the list above, built now; anything else is
  refused with the one note "That traveller isn't here now." (`ItemNote::NoSuchGuest`, shown in the window). One
  refusal comes first and is a different note: a Mirror member whose requests are blocked (dead, a death correction
  unacknowledged, or its window not yet initialised) is answered `ItemNote::NotNow` before the Welcome is judged. Every
  other refusal is `NoSuchGuest`; the client shows the same note for both. On
  success it sets `welcomed` on the guest's pending row (§7.3). Membership is never predicted: a joined client
  shows the result when the outcome and the next `HearthReply` arrive; a local seat sees it at once.
  - Mirror: the `ItemAction` packet (62) and its `ItemActionOutcome` (63), served by `item_actions` on the
    authority.
  - Strict: `ItemAction::Hearth` joins the typed item actions the server recognises (`hosted_server/actions.rs`,
    beside `Eat`, `CreativeGive`, `Drop`, `Sleep` and `Shoot`, so it no longer pauses the session as untyped) and the
    client's `strict_requests::route_item`, with `predicts_nothing`. It is served by `serve_strict_hearth`, on the
    pattern of `serve_strict_sleep`: judge, then a terminal `Accepted` or `Refused` row through
    `prepare_typed_result` and `complete_typed_result`, and an `ItemActionOutcome`. A replayed request gets the same
    terminal result through `receive_typed_action`'s duplicate path (`ActionResults::repeat`).

**As built (S1, packet 80, step 5a).** `places_wire.rs` holds `PlaceView`, `PlaceGone`, `PlaceStatePacket` and
`PlaceSent::plan`, the pure per-joiner plan; `places_client::RemotePlaces` is the client's map. The first packet of a
connection is one full snapshot, sent on the first tick the joiner holds any column (an empty one if no Place is in
interest); after it, changed-only on the 20-tick beat, a change to `step` or `turning` alone at most once per 200 ticks per key;
a joiner that lets go of every pushed column is told `gone`. `PlaceView.village` marks a village Place. Lists over 64 are
split into consecutive packets, and a client reads at most 64 of each. The size of `PlaceView` was 24 bincode bytes then and is 29 since v105 (S5). Spec 04
carries the wire detail under v102 and v105. A joined client reads `you_are_member` of its `RemotePlaces` for the villager's greeting
and its own sign (§7.4, B5b).

**As built (S1, the Hearth window, step 5b).** Packet 82 is tag 82 in both directions (`PacketType::HearthView`; tag 81 is
held for the Plan upload, S6): the request is `hearth_wire::HearthRequest`, the reply `HearthReply`, and the body's lists
are the bounded types (`BoundedList<Text<32>, 64>` and `BoundedList<(GuestToken, Text<32>), 16>`, so a hostile length is
refused before anything is allocated). The authority is `hosted_server/hearth_view.rs`; its per-joiner state
(`hearth_wire::HearthSlot`) is reset at every site that resets `place_sent`, so a released slot drops its view and a new
connection starts from incarnation 1. A request is served on arrival in both inventory modes (a plain arm of the inbound
loop, no typed action). An `Open` below or at the highest taken is ignored with no reply; one that is taken is answered at
once, with a body or with `None` (a Hearth no standing Place names, out of reach, a dead body), and closes the old view.
While a view is open, the server checks every tick whether it can still look (alive, in the world, within
`container_in_server_reach`, the Hearth standing under a standing Place) and sends `None` once when it cannot; it builds a
body at most once per 20 ticks and sends it only when it differs from the last one sent. A joined client sends a `Refresh`
of an open view it has not heard of for 200 ticks. The one body builder is `places::standing::view_body`: the roll is each
member by the roster name the authority holds for them now (`HostedServer::roster_name`: a joiner's display handle while in
the world; a lending host's own window asks the same roster), else the last name the world saw, else "a traveller", every
name through `display_text::sanitise` (32 characters and 32 bytes), alphabetical by the name shown (lower-cased, then as
written), at most 64 with `more_members`; `quiet_line` is `life_known && !alive && was_alive`; `free` is the Place's
`place_boons(..).free` bits, which the window does not show before S3 places free blocks. A local seat opens the window in
`hearth_game.rs` / `hearth_ui.rs` with no packet. A joined seat opens only a Hearth that a `PlaceState` view names (its
column's key and `hearth_y`); the authority decides again. The refusal line for a joiner's refused Hearth break is shown when a
Hearth is sent back into the cell a seat tried to break within the last 5 seconds (`GameState::note_hearth_sent_back`): the
line is picked by `hearth_ui::break_refused_line` from the open view's, else the last Hearth view's, else the `PlaceState`
view's stage and `you_are_member`, and is "Only people of this place can change that." when nothing is known. Welcome was left
for S2 (its place is the window's guests section; `HearthViewBody.guests` and `may_welcome` were on the wire already): see the
S2 paragraph below.

**As built (S2, step B5a): the Welcome.** One guest rule and one decision. `places::standing` holds the pure half
(`Candidate`, `Guest`, `guests_of`, `welcome_row`) and `places::hooks` the world half (`welcome`, `Actor`, `standing_on`,
`WelcomeRefused`), re-exported from `places::standing`. `welcome` takes `today` (the day of the authority's
`tick_counter`, `shelf::day_of_tick`) beside the spec's arguments, for the row's `gave_day`. `view_body` takes
`ViewInputs.standing_on`, so `may_welcome` is false whenever standing is off. The wire is `ItemAction::Hearth` (= 16) with
`HearthOp::Welcome { token }` appended (= 3), `ItemNote::NoSuchGuest` (33), and `PROTOCOL_VERSION` 102 to 103 (Spec 04
v103); a `HearthRequest` carrying `Welcome` is ignored. Mirror serves it through `item_actions` (`serve_hearth_item`) and,
because Mirror item actions keep no row per request, remembers the last 16 answers per connection by request number
(`HearthSlot::welcome_answered`), so a replay is answered as the first was and changes nothing more. Strict recognises it
beside `Eat`, `CreativeGive`, `Drop`, `Sleep` and `Shoot`, `predicts_nothing`, serves it with `serve_strict_hearth` (a terminal
`Accepted` or `Refused` row, uncorrected, and the same outcome), and a replay takes `receive_typed_action`'s duplicate path.
The owed-correction gate (§7.5) lets a Welcome through: it reads the Place table and the bodies, never the client's window.
A local seat's button calls `welcome` directly (`GameState::welcome_as_local_seat`) with the candidates of its authority
(`HostedServer::guest_candidates` when the game has a hosted server, else its own seats). The window (`hearth_ui`) draws a
Welcome button beside each listed guest when `may_welcome`; a pressed button shows as waiting (`WelcomeState`, five
seconds at most, or until the guest is no longer listed) until the outcome; a refusal shows its note under the list for four
seconds, in the window. Names go through `display_text::sanitise`. Pinned by `test_integration::places_welcome` and
`hosted_server::c3d_welcome_tests`.

**As built (S2, step B5b).** The wire is unchanged since B5a: the greeting and the sign read `PlaceView.you_are_member`,
which S1 already sent, so protocol 103 is S2's one bump. The window's accepted Welcome hides its guest at once (§7.4).

**As built (S5, protocol 105).** `PlaceView` appends `asks: [u8; 3]` (the Place's current asks as its last recount set them,
0 an empty slot) and `closed_asks: u16` (§4.7); `view_of` copies both from the Place, and the view is 29 bincode bytes, its
last five pinned as 4, 6, 7, 0x20, 0x10 for asks [4, 6, 7] and ticks on asks 5 and 12 (`a_place_view_destructures_exhaustively_and_is_29_bytes`).
`PlaceSent::plan` is unchanged: a view that differs in its asks falls to its "send" arm, not the step-only arm, so an
ask-only change and the expiry of a tick both reach a joiner on the next 20-tick beat as one more delivery, and the first
snapshot carries the ticks of the current recount. The `PlaceView` append is the slice's only wire change: `ItemAction` is
unchanged, and `places_client.rs` is untouched because `RemotePlaces` stores the whole view. A Place that has just been founded sends its
view again when its first recount sets its asks, so a joiner's second delivery for it is correct behaviour. A job added,
ticked or removed on a Site Board still reaches a joiner as the board's block view, not as a Place view. The park goldens
of the handover moved with the version (they hash `PROTOCOL_VERSION`). Spec 04 v105.

### 11.4 What the player sees
- Packet 82 (v120) appends `stocked` and `waiting_for_time` to `HearthViewBody`, built from the same authority
  facts for local and joined seats. Both are off when standing is inactive. Both flags start clear on load or
  revival. The first active step recomputes the wait from the current need and capacity. Stock is checked
  at a recount. Neither flag is saved or sent with packet 80.
- The **Hearth window** (packet 82): the place's stage, the five materials each as Short, Turning (one of four steps
  in words: "just begun", "under way", "well on", "nearly there"; never a bar or a number) or Plentiful, which
  classes are free (from S3), "This place has gone quiet." only when `quiet_line` is set (§4.6), what the place is
  short of (§4.7), the roll, and from S2 the present guests with a Welcome button for members. Every name shown
  passes the
  shared sanitiser S0 adds (`display_text::sanitise`: control and bidirectional characters removed, then cut at a
  character boundary to 32 characters and 32 bytes).
- **Opening it, and gesture hints.** Keys and buttons resolve through `keybindings::Bindings`, where the old
  right click is the Use action and may be bound to a keyboard key or a side mouse button. The Hearth therefore
  opens through the existing `Action::Use` path on the block, with no new key; Welcome stays an egui button in the
  window, and no panel or focus may be holding the seat's input: the complete per-seat dialog predicate
  (`PlayerSlot::hud_dialog_open`), the seat's modal panels and, for the keyboard seat, chat, a text field and the
  global focus gates (a controller seat's cursor always reads as captured, so the cursor flag alone is not the guard);
  each seat's window is placed and constrained inside that seat's own viewport (points converted at the real pixels-per-point), its body scrolls within the height left after its title, hint and Done (which stay laid out) and its width is capped to the seat, so split-screen windows never overlap and Done stays reachable down to the smallest supported seat, 320 x 180 points (four seats on 1280 x 720 at two pixels per point); a seat's back/inventory press (a controller's B, the Inventory key, or a mouse button Inventory is rebound to) closes its window and opens nothing;
  any hint that names a gesture reads `Bindings::hint(Action::Use)`; and the hand strike (§7.5) is reached
  by Use, whatever it is bound to. Opening and striking must work with Use on a keyboard key and on a side mouse
  button, and must be suppressed while a text field, chat or a modal has focus, as the binding contexts do for every
  other use. S1 to S4 add no new bindable action. A later slice that adds one lists its registration sites: the
  action table row with a stable id and the resized table and `Action::ALL` with the default-parity fixture, the
  exhaustive `press_action` in `input.rs`, the persisted overrides in `graphics_settings.rs`, the reference rows in
  `controls.rs`, the context synchronisation in `game_loop.rs`, capture and routing in `lib.rs`, and, for a toggled
  panel, the `OpenPanels` and `mouse_toggle_closes_panel` mapping. Esc and F1 to F12 stay fixed and Tab cannot be
  newly bound.
- **Before placing across an edge.** For a local Survival seat, the in-reach crosshair shows “Placing here
  uses no blocks” or “Placing here uses one block” on the two adjoining rows where the held material changes
  cost. Read the hit cell plus its face normal, just as the placement arm does. Compare the current
  `places::hooks::free_placement` at that destination with the cell across the chunk line on each applicable
  horizontal axis. At a corner compare at most two neighbours. A diagonal alone does not qualify.
  Show nothing when both sides agree, including when two Places both supply the material.
  The preview covers main-hand plank, log, stone, cobblestone and iron blocks aimed against these ordinary
  blocks or grass, dirt and worn paths. The destination must be loaded, in bounds and air, clear of local
  bodies and outside any foreign Plot. Omit special uses, multi-cell placements, off-hand patterns and
  joined seats. An accepted edit still decides its own cost. This is a conditional material reading and
  never promises that a click will place a block. It takes no input and leaves inventory, cell provenance
  and the edge and first-placement notices untouched. The mill and the preview share one hint position
  per viewport. Dialogs, the objective, Plan guidance and notices have priority.
- **A hotbar note**, once per seat per session and not saved: on the seat's first free placement, a toast names the
  class, "Wood is plentiful here: placing it uses none of yours." (Stone and Iron alike). It lives in a file `copy_lint`
  scans [D] (S3 spec check, 2026-11-18).
  **As built (S3, C6).** The Hearth reads the free mask from its view body and names Wood, Stone and Iron as applicable.
  The first free placement note draws inside its seat's viewport. Local placement records the note after the write.
  The authority sends the placing joiner an appended `PlayerEventType::FreePlacement` after acceptance, once per
  connection. This presentation event uses the v104 player-event packet and carries only the placed block id.
- **Satoshi** gains lines for the first Camp, the first slip, and the first walk out of a turned place into a
  scarce one.
- **Crossing a Place's edge**: a two-word toast at most once a minute, "Entering <stage>" / "Leaving <stage>", and
  the HUD hunger bar gains a small leaf while `fed` applies.
- The F3 Grown-up panel gains a "Places" block: count of Places by stage, the same four steps for any Turning
  material (no tide figure and no percentage), the pace. These are world figures, never a person's.
- **As built (S1, step 6a).** `places_edge.rs`: once a second (`LOOK_EVERY_TICKS` 20, never over another toast or in
  a trial) each living seat's standing is read (the live Place its column is in, quiet or not, as a `PlaceView`:
  `places_wire::view_of` for a local seat, the views told for a joined seat, none while a joined client awaits its
  snapshot). The first look only learns where the seat stands. A change of place is "Entering <stage>" or "Leaving
  <stage>" (`hearth_ui::stage_name`), at most once per 1,200 ticks per seat; a Place changing stage under a still seat
  is no edge. Satoshi's three lines (`satoshi::SATOSHI_FIRST_CAMP`, `_FIRST_SLIP`, `_FIRST_WALK_OUT`) are each said
  once per seat per world session (runtime only, like `gardener_lines`, so they repeat when a world is reopened: a
  known limit accepted for the first tester build, §15) and replace the toast of that moment:
  the first Camp is standing in an alive Place of Camp or better; the first slip is a Plentiful rung lost in the same
  place (same key and incarnation) between two looks; the first walk out is leaving an alive Place of Camp or better
  for no place or a Wild one. `leave_world` and `reset_for_world_change` clear it. The F3 Places block
  (`tally_ui::PlacesSummary`, `places_rows`) shows the pace in words, places by stage and, for any Turning material,
  a step word with a place count. The Grown-up panel is bounded to its seat (in points at the real pixels per point), never takes the pointer, and in a seat too short for its rows shows those that fit and the line "More figures than fit here."; its offset below the Reserve gauge shrinks to fit a short seat. `copy_lint` lists `places/`, `places_client.rs`, `places_edge.rs`, `places_fed.rs`,
  `places_wire.rs`, `hearth_game.rs`, `hearth_wire.rs` and `satoshi.rs`, and bans "abundance", "scarcity",
  "economy", "anonymous", "untraceable", "safe" and "harmed" in their literals.
- Every new string passes `copy_lint`. Its automatic scan covers only top-level `*_ui.rs` files and `menu.rs`, so the
  strings in `places/`, `places_client.rs` and `satoshi.rs` are added to its list by name.

## 12. Lines revised (every guard that must change, and its new wording)

The old hard line was "bloom output is presentation only". The new hard lines, binding on every slice:

1. **The turn belongs to a place, never a person.** Capacity, progress, Life and every freedom are properties of a
   Place. No player has a turn score, a contribution count or a rank. The game keeps, on the host's machine only, the
   working figures it needs to judge a deed (a day's net gift, which kinds are earned, the cells seen this run); they
   are never shown to anyone, never sent to any client, dropped on export and when a row expires, and are not a score
   (J25).
2. **Standing is a yes or no per place.** It is shown only as names, on the surfaces §7.4 lists, none with a number.
   It never leaves the world.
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
  (Done in S2, B6: the notes are in Tier 2's spec at its authorship rows.)
- With S2, Spec 05's fire section: "Ignition: flint & steel / Magnesium Firestarter right-click on a flammable block
  lights the clicked-face cell" becomes "sets the struck block alight", with the place rule of §7.5 and a joiner's
  strike as a request; and `docs/player-guide/explosives.md`, whose "By hand" line becomes true with S2, gains one
  sentence on what a place spares (§7.5), in the words of the guest rule.
  (Done in S2, B6: the Spec 05 ignition line and its §16.4, `explosives.md`, and the new guide page.)
- With S4, revise Spec 05’s death and grave rules, Spec 01’s mob targets and Spec 04’s spawn protection rules.
  Update the grave notes in `combat-and-mobs.md`, `tips-and-tricks.md`, `inventory-and-tools.md`,
  `off-hand-shield-lantern.md`, `tools-reference.md`, `blocks-and-mining.md` and `whats-coming.md`.
  Done in S4, D3. The new player guide is `quiet-nights.md`, linked from the wiki index and the Place and Hearth guides.
- Code comments: `bloom/mod.rs`, `bloom/field.rs`, `bloom/glue.rs`, `bloom/present.rs`, `bloom/terms.rs`,
  `crew_mood.rs`, the `game_loop.rs` bloom tick comment, `tally.rs`, `tally_ui.rs`: "presentation only" becomes
  "presentation; the rule is `places/`". With S2, the comment on `World::set_placed` about moved blocks. (Done in S2, B3.) With S1,
  the "runtime only, never serialised" notes on `shelf::DayMark` and `World::shelf_days` (saved in field 64 where the
  world has a carrier, §11.2). With S3, the notes on `Chunk::as_bytes` (renamed `wire_bytes`) and in the Keep
  manifest that a chunk file is exactly those bytes (a chunk record may carry its free section, §11.2), and Spec
  02's chunk file format.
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
  No copy, in the game or out of it, says a place cannot be harmed: it says what §7.5 protects. Player-facing words
  never call a place "safe" or "safe from" anything: the rules cover night spawns, chasing and melee contact only,
  so the copy says "quiet nights" (internal names such as `safe`, `safe_at` and `SafeNights` stay). Each
  slice's build brief names "safe" and "cannot be harmed" as banned player words.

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
`life_reaches_its_aim_from_a_gap_of_one_permille`, `life_rem_is_cleared_when_the_gap_changes_sign`,
`a_restored_place_state_steps_exactly_as_an_uninterrupted_one`,
`scan_slots_follow_the_saved_order_whether_or_not_a_column_is_loaded`,
`a_crop_count_past_255_is_saved_as_16_and_still_counts`, `the_fall_is_never_worked_where_half_the_need_is_met`,
`a_place_that_grew_greener_adds_no_strain`, `need_eff_at_saga_on_upland_does_not_overflow`,
`the_land_table_takes_the_first_matching_row`, `asks_put_life_first_then_the_current_rung_and_keep_three`,
`no_ask_names_a_block_the_build_does_not_have`, `a_place_view_is_taken_by_incarnation_then_sequence`,
`changes_before_the_first_full_snapshot_wait_for_it`, `a_duplicate_or_older_full_snapshot_drops_nothing`,
`tombstones_past_the_cap_raise_the_floor`, `no_command_can_write_the_pace`, `only_the_named_paths_write_the_pace`,
`an_unknown_pace_is_refused`, `a_rungs_step_is_zero_unless_turning_and_rises_at_each_eighth`; and from S3
`every_block_is_classed_or_explicitly_left_out`, `two_mills_over_one_wood_count_one_species`,
`transforms_in_place_names_tap_till_salt_and_grow_only`,
`chunk_records_of_three_lengths_decode_and_any_other_is_damaged`, `chunk_files_use_the_record_codec`.

Authority, lent, joined and client tests are listed slice by slice in the plan's done-when clauses. Together they
cover: the Places system on every path; an empty dedicated server whose spawn Place stays loaded neither rising nor
slipping; a save, a checkpoint and an export that change no later decision, with several active Places, touched
columns, a warm memo and a Shelf part way through a day; saves cut short between the chunk writes and `world.dat`,
with free blocks moved across a chunk border and repeated autosaves; delayed `PlaceState` with an edit in flight in
both directions and both inventory modes, a full snapshot that arrives late or twice,
a Place founded again at the same key, and a place that leaves interest and comes back unchanged; the private Hearth
view for joiners and local seats; the protection table of §7.5 with a member's and a guest's hand-lit keg, a keg lit
by a dispenser's fire and by power, a chained keg, a fuse burning across a restart, spread fire, a member's and a
guest's strike, a piston, a dispenser aimed at authored planks, a local seat and a joiner; kept credit only from
another player's hand (a member's teardown at a guest's request counts, machinery a guest sets off earns nothing, a
load resets it); the free-material routes (a slip, a piston push, a Plan over the edge, a
mill fed player-built logs, a free rubber log tapped, cooled and broken); machines in a pace-0 world; durable deeds
and a Shelf day closed after an empty spell; and safe death with debt owed and grants pending, across a restart.

## 15. Known limits at this tier
- **Great Works under `--no-lend` (S9-3, owner call 2).** A `--no-lend` process raises no Great Work: no works
  phase, no pick, and the Cornerstone's window says only "Great Works can't be raised while this world is hosted this
  way." Field 69 is written back as it was loaded.
- **Machine timing across a restore (S8a, inherited).** A reopen, a live-handover restore or an autosave may shift a
  powered machine's next output (a Gas Works charge, a Bloomery ingot, a mill beat) later, never earlier, and an output
  is never lost or doubled, its timer never reset and its working window never restarted. A machine powered by an
  adjacent source is late by at most two beats: an autosave can save the clock before a beat's machine phase
  (`a_reopen_shifts_a_charge_by_at_most_two_beats_and_never_loses_one`). A **cable-fed** machine is dark until the
  power rebuild reaches its grid: the restore clears the energised map and queues every power device and its six
  neighbours in cell order (`power::reseed_on_load`), and the power sweep drains `POWER_BUDGET` = 1,024 queued cells a
  tick, after the machine phase. So its output can be late by the rebuild's ticks (at most `ceil(queued / 1,024)`
  plus one), rounded up to a beat, plus two beats: unbounded in the number of power devices that sort before it, about
  one tick per 146 of them (fix round of the S8a diff review;
  `a_cable_fed_reopen_delays_a_charge_by_the_power_rebuild_and_never_loses_one`, 3,600 Levers ahead of the rig: an
  ordinary save, an autosave on the tick before the charge and a resting save). The runner authority checkpoint
  restores the energised map and is exact, tick for tick, for a cable-fed machine too
  (`an_authority_checkpoint_restores_a_gas_works_to_the_same_charge_tick`).
- **The Gas Works on a `--no-lend` host (S8a, BRIDGE).** The host's copy runs the machine and the Places; the server
  copy runs neither. The outcomes, stated for the Gas Works itself (fix round of the S8a diff review): it is **Mirror
  only** (Strict cannot be selected on an owning host with local players), and no Strict or conserving test counts as
  covering it. (1) The host-to-server mirror can erase a joiner's paid deposit into the fuel chest, or put fuel a
  joiner withdrew back into it. (2) A Gas Works a joiner places gets its record only in the server copy, where the
  machine phase is off; the host's copy gets the block and the device but no record, so it never charges until the
  world is reopened (the restore makes the missing record). (3) The host's Place can reach Town (or lose Air) while
  the joiner's `PlaceView`, from the server copy, says otherwise. Deleted with `--no-lend`.
- **A lent withdrawal can land after the same beat's draw (S8a).** On a lent host a joiner's take from the fuel chest is
  applied at its inbound slot; if the machine phase drew that slot first in the same tick, the joiner's take finds one
  unit fewer. No unit is made or lost (conservation tests in `shared_containers/gas_works_fuel.rs`).
- **A Gas Works burns whoever's chest stands on it (S8a).** As with a Bloomery, the chest above is not checked for its
  owner: a Gas Works placed under another player's chest burns its fuel.
- **Future stamps of the mills and Bloomery (follow-up).** The restore clears a Gas Works stamp that is ahead of the
  restored counter, but not a Sawmill's, Stone Mill's or Bloomery's.
- S4 keeps inventory for all deaths in a qualifying Place, including `/kill` and client-reported death. A dead body
  restored after restart, Keep restore or handover returns to its bed, since the Hearth and anti-loop fields are
  runtime only. The joined death screen may use a momentarily stale Place view. [D] (S4 spec check, 2026-11-18)


- A blast deletes what most stores hold [D] (S3, review of C3b, 2026-11-18). `explosion::spill_block_contents` calls
  `cleanup_chest` first, which removes whatever block entity stands at the cell, so a blast spills only a chest, a
  Steam Generator's fuel and a Drying Rack and deletes the contents of a furnace, a Latent Print, an item frame, a
  composter, a dispenser or dropper, a grave, a campfire and a vendor. This predates S3, is not changed in S3, and is
  recorded by the `spills_today` column of `the_stamp_predicate_recognises_every_item_holding_store`.
- A lit cable run saved beside a device that the restore drops stays lit [D] (S3, review of C3b, 2026-11-18). The
  restore wakes the cable (`power::reseed_on_load` enqueues the dropped device's neighbours), but `power::recompute`
  compares a cable's new state with the `energised` map the reseed has cleared, not with the block it stands as,
  so an undriven `CABLE_LIT` is not swapped back. It is not the consumers' one-line wake (the cable is already
  woken); the fix is a change to `recompute`'s comparison. Pinned by
  `a_lit_cable_run_beside_a_dropped_lever_stays_lit_after_a_restore_known_residual`.

- Satoshi's "first" lines about a Place (§11.4) are said once per seat per world session, so they repeat when a
  world is reopened; keeping them once per world needs a saved field (accepted for the first tester build).
- An ordinary save does not keep fire timing (§11.1): after a load, a keg beside a fire can be chained by a
  hand-lit blast of a person of the place before the fire primes it, and so carry that person's lighter.
- The authority's Life and each client's `BloomField` are two runs of one formula over different inputs, so the
  colour can lead or lag the rule, and in a patchy place can disagree for as long as the patch lasts (§12, line 4).
  Unifying them (clients drawing from the authority's Life) is a later slice.
- Every machine that draws bloom and holds the authority scans the same columns twice (§3.4).
- Restore-equivalence holds for the columns that are loaded. A column the restored authority has not yet streamed
  back in when its slot comes keeps its saved bytes until its next turn, a full sweep later (27 s with one active
  Place); with the
  default sim distance of 8, every column of a place a body stands in is loaded once streaming settles.
- Capacity is recounted once a minute, and a Works block counts for 24,000 ticks after its last output, so a mill
  that stops still counts for up to a world day.
- The save does not keep untamed animals, so a reload can change the Food rung's animal term at the next recount.
- A Place's edge is a chunk line and can cut through a build. The Hearth window shows the edge on request (a brief
  outline of particles). A block a piston or a fall carries over the edge leaves its protection behind (it keeps its
  free provenance).
- The Hearth return is held in memory. A body still dead after a restart, Keep restore or handover wakes at its bed.
  `/kill` and a client-reported death count as a way home. The joined death-screen line can lag behind the authority's
  Place state. A joined map marker requires the authority's grave report.
- Hideout brigands and active raid waves still spawn in a place. Hostile creatures leave bodies there alone unless
  those bodies recently struck a hostile (§6.3).
- Dedicated servers show no villagers, so greetings and crew figures are absent there until villager population
  reaches dedicated servers. They schedule no raids either.
- Joined Crews are built (§8, after S6b-2; no crew line, toast or visuals on a joined client); "Lent a hand" waits on its companion slice.
- A crew row survives a round trip through a build from before S7 [D] (S7 session, 2026-12-03, accepted). An older
  build neither clears nor removes `crews` rows, so a world opened in one keeps a completed build's row, and the next
  build at that anchor, whoever starts it, runs at 4 cells a beat once the world is back in this build. No item appears,
  nothing is disclosed and nothing about safety changes. Binding the grant to the build needs an instance id on
  `ConstructionAnchorData` (a layout change), so it is left. Pinned by
  `a_row_left_by_a_pre_s7_build_raises_a_guests_build_at_that_anchor`.
- In a split-screen seat too short for them, the Grown-up panel shows only the rows that fit.
- A player with no verified key (only on the local network, J26) can never hold standing, found a place or restore a
  removed one.
- A joiner's client is not told of Removed Places. A Hearth whose footprint overlaps a Removed Place the joiner cannot
  see is refused by the authority and, in Mirror, lost as any refused Mirror placement is (Strict gets its window
  correction back). The same holds for a Place that changed between the client's last `PlaceState` and its click.
- A Mirror joiner's refused-break line is a guess: Mirror has no refusal identity, so its client says why when the
  server sends a Hearth back into the cell of that seat's own most recent break within five seconds. The line can be
  wrong when another player restores a Hearth at the same cell within five seconds of the joiner's successful break.
  A Strict joiner's line comes from its action's `Refused` receipt for a typed break of a Hearth (the receipt carries
  no reason, but a Hearth break the client could make is refused only for standing).
- On a `--no-lend` host a joiner can neither place nor break a Hearth: that host's server keeps a second copy of the
  world whose Place table the host's rules never see. The host's own seats are unaffected (BRIDGE, deleted with
  `--no-lend`).
- On a `--no-lend` host the server's copy and the host's Place table are two tables. A Place founded during the session
  is absent from the server's copy (nothing copies a founding across): a joiner's paid placement, planting, Shelf
  transfer or Feast there makes no row and earns no deed, and the guest rule does not protect that place from the joiner.
  A Place loaded at hosting start exists on the copy as of that load: a joiner's deeds and admissions there go to the copy's
  own table, which is never saved and diverges from the host's, and the guest rule there follows that table (a member the
  host admitted this session can be refused as a guest, and a joiner admitted only on the copy may break members'
  blocks). A Welcome (§7.3) follows the same split: a local seat's writes the host's table, a joiner's writes the copy's.
  Works blocks follow it too (review of C2): the server's copy can see a support stone without its placed bit (a host
  seat's stone arrives there as a block id alone), so a joiner's Stone Mill above it can pass the copy's natural-stone
  check; the machine record a joiner's valid Works placement makes lives only in the server's copy, while the host's
  copy, which runs the machines, gets the block and its device but no record (the machine step makes none, and the
  restore does); and a joiner's Works break is not judged on that path (`judge_hearth_edit` returns before it asks
  `places_edit::judge`, as it does for a Hearth). All of it is BRIDGE behaviour, deleted with `--no-lend`; the Hearth half of this is the limit above.
- A Mirror joiner's refused placement is never given back: the client's predicted debit stays, whichever refusal
  (`NotOfThisPlace`, `SomeoneElsesBuild`, `NeedsNaturalStone`, a claim) the authority sends, and the block is sent back
  alone. A Stone Mill the joiner preflights as natural stone (the ordinary block delta carries no placed bit) and the
  authority refuses because another player placed that stone first therefore costs the joiner its Stone Mill. That is
  the Mirror limit as built, not a mill rule; a Strict seat gets its window corrected (§11.3).
- On a `--no-lend` host nothing is *placed* free (review of C3): one process-wide runtime flag (`hosted_server::is_no_lend`,
  set from the command line, never saved, never on the wire) makes `places::free_here` false and announces no free class
  (`PlaceView.free` and the Hearth window's body are 0), for the host's world and the owning server's copy alike, because
  those are two worlds that cannot share a free bit. Plentiful and every other boon are unchanged. Residual: a free bit
  already in the world from an earlier session (saved in its chunk files once C4 lands) can reach a `--no-lend` host, and
  the owning server's copy may not carry it, so a joiner breaking that block there is given it. That is BRIDGE behaviour,
  deleted together with the flag, which goes with the rest of `--no-lend`.
  A joiner never claims free there (C5: `PlaceView.free` is 0, so its client predicts paid), and a claim of true from a
  modified client is refused like any claim the server finds stale (`NotFree` in Mirror, stale-world in Strict), never
  paid.
- A Mirror joiner's client cannot see the free bit, so a tap on a free rubber log predicts Rubber until the refusal arrives.
  If the player drops that Rubber first, the server may spawn it within the existing believed Q-drop bound (64, then 4 a
  second): the same bounded belief as any Q-drop of an item the server's copy lacks. Trigger: possession enforcement (C3
  of the multiplayer epic).
- A Mirror tap on a cell that is no longer a log (a joiner taps the log it still sees after the host has broken it) is
  judged `Impossible` and still lands as a placed block, as S2 specified (Mirror use verdicts are log-only). That is the
  existing log-only possession rule (CLAUDE.md, "Possession check is log-only"), not a free-provenance gap. Same trigger.
- A mill's felling and the leaves it sets off: the log notes that feed leaf decay (`World::note_log_fall`) and the
  mill tags on queued leaves are session only. A checkpoint taken between a felling and the decay pass loses the
  notes, so a canopy can hang there, and it is not presentation only: the lost note can cost the saplings those leaves
  would have dropped (a real, small effect, §5.6) [D] (S3, review of C2g, 2026-11-18); a leaf a mill had queued when a checkpoint is restored
  comes back as an ordinary queued leaf, so it can decay although it fails the mill's rules (a placed or free leaf
  beside a natural trunk, or one across a Place's edge). The 4,096 cap on notes a pass is shared by every mill: one mill
  never reaches it, but a large batch of simultaneous fellings can, and a note over the cap is lost. A lost note means
  unqueued leaves, so a canopy can hang there, and it can cost the saplings those leaves would have dropped: a real, small
  effect (§5.6).
- A power device whose chunk column is not in memory at restore (a save whose chunk write failed, the dedicated server's
  partial save, over a `world.dat` that committed the device [D] (S3, review of C2, 2026-11-18)) is judged by nothing
  and is seeded like every other device. Seeding enqueues its cell, and the first power update at an Electric Lamp's
  cell reads the absent block as air and writes the lamp's block into the missing column (`World::set_block` conjures
  an empty chunk for an absent cell, a known limit of that function), so the streamer can then take the column for one that is loaded. This predates
  S3 (`reseed_on_load` and the lamp consumer are Spec 48's; a Sawmill or a Stone Mill writes nothing there, and the mill
  sweeps skip a column that is not present). It is left as it is: a skip at seed time would leave the device unseeded
  for good, because no column-load hook seeds a device when its column arrives, and none is added in this tier. Scenario:
  a save whose chunk write failed. Trigger: atomic saves, or column-load reconciliation (a hook that judges and seeds a
  column's devices when its chunk arrives).
- A save cut between a chunk write and the world file can restore an old container's data under a power block placed
  since (a stocked chest broken, a lever put at its cell, the next save cut after the chunk write): the block gets no
  device, so it does nothing until it is broken and placed again, and the container's items are not reachable. It is
  the seventh exception of §11.2, "Interrupted saves". Trigger: atomic saves.
- A hopper (`hopper::container_at`) reads a chest's stored contents alone, so it passes over a chest nobody has opened,
  as built; a mill resolves its destination from the chest block (§5) and does not.
- Mirror believes a window op's deposit within its believed-deposit bound, and serves a replayed op sequence (it keeps
  the highest sequence for diagnostics only), so a modified Mirror client can make a Gave it did not give, as it can
  already conjure believed items. A Strict seat cannot: its window is the server's own, and an action is judged
  against it. Mirror also counts a placement as paid only when the server's inventory copy took the item, so an
  honest Mirror joiner placing an item the copy does not hold (the shadow-inventory bridge, known debt in
  CLAUDE.md) lands the block, authored, but earns no Built for it (a door's top half earns none either, since its bottom half paid nothing). A Strict seat does not have this gap.
- A Strict seat has no block use as built (its campfire click closes its session), so it lights no keg or flame by
  hand until Strict block uses land, and S2's strike sends nothing from it (§7.5); a Mirror joiner and every local
  seat can. This is an explicit exception to the plan's Mirror and Strict parity rule: typed routing, validation
  against the tool the server holds and terminal replay of a strike all wait for Strict block uses.
- The "You are of this place now." toast shares the one toast field every toast uses, so in split-screen it is not per seat:
  one toast shows on whichever screen shows toasts, and a later toast replaces an earlier one. The "Entering" and "Leaving"
  edge toasts and Satoshi's place lines (§11.4) are chosen per seat but are shown through the same field, so they share
  that limit. A joiner whose name nobody knows is greeted by a villager as "friend" (a local seat on a shared screen goes by
  its seat label, §7.4), and villagers greet no one in a world with no pace or in Creative (§7.4).
- Welcome is a button in the Hearth window, and the window has no controller navigation of its own: a controller-only seat
  cannot press Welcome (it can still close the window with back). The one mouse pointer acts as the seat whose window it
  clicks: once the pointer-owning seat's own window has released it, a press on a button in another seat's window is run as
  that seat, so a guest seat at the keyboard can welcome itself through a member seat's open window. These are limits of
  split-screen on one machine, where every seat shares one pointer and one screen; they open no path for a joined player,
  whose Welcome is judged by the authority on its own key (§11.3).
- A handover that finds a seat's key and the source's own npub both holding a pending row in one Place keeps the seat's row
  and drops the npub's, deeds and Welcome included; for members it keeps the earlier joiner's. It needs seat 0 and the source
  to both have done deeds there, so it is rare (§7.4).
- A guest can still be delayed on the way to standing by a server restart (§7.2) or by an operator setting
  `standing_deeds` high; people of the place cannot stop it (J13).
- A save cut short, or a server save with a failed chunk write, leaves chunk files and the save record from different
  saves (§11.2, "Interrupted saves"). As built, a block placed since the last commit can then come back twice (in its
  chunk and in the old inventory), a block broken since can be lost or come back, and a mined-out chunk whose file
  was deleted before the commit regenerates. This tier keeps free provenance whole, never read as paid; six
  exceptions to "nothing more than the last commit gave" remain, listed in §11.2 ("Interrupted saves"): a re-built
  cell keeps its earlier author, a member's block placed since comes back with no author, a Hearth placed since comes
  back with no Place, a Works block re-placed at the same cell keeps its old record for up to a world day, a keg
  replaced at the same cell inherits the last committed fuse and lighter, and a felling and its chest output are saved
  in different places (the chunk files and `world.dat`): after a save cut short the tree can be gone with its planks
  missing, and after a failed dedicated chunk write the planks can be kept while the tree stands, which gives at most
  one tree's planks more than the last commit per felling, not one tree per save: two trees felled in one chunk before
  a save whose write of that chunk fails can each keep their planks [D] (S3, review of C2g, 2026-11-18) (the same
  class as a block that comes back both in its chunk and in the record's inventory).
  Staging every save's chunk files against the `world.dat` they belong to, as the first save and the joiner sidecars
  already do, would remove all of these; it is an engine change outside this tier and needs the owner.
- A server save whose chunk write fails while another succeeds still commits `world.dat`, so it can lose a paid unit
  of a Plan build: the record's cursor has moved past a paid cell and its lock no longer holds the unit, but the
  chunk that held the stamped block is the old one, so the reload finds air behind the cursor and never revisits it.
  Scanning back and filling the holes would bring back blocks a player mined during the build. Same class as the
  interrupted-save exceptions of §11.2 [D] (S3, review of C3c, 2026-11-19). **It is not only a loss** [D] (S3,
  review of C3r, 2026-11-19): when the failed chunk is one that held a MINED Plan plank (the plank restore debited
  was mined and its item kept, in a chest the same save committed), `world.dat` commits the new chest and the empty
  lock while the old chunk still holds the paid plank, so the reload finds a plank to presettle with no unit left to
  debit, and the player holds the chest's plank AND the standing one: two from one. No failure-injection seam exists
  for one failing chunk write beside one that succeeds (the cut seam stops before `world.dat`, which a commit with a
  failed write needs), so it is not pinned by a test. Referred to the owner. Trigger: atomic saves (withholding
  `world.dat` when a build's chunk write fails).
- A completed build's plaque overrides its centre cell, and a replay can have paid that cell [D] (S3, review of C3r,
  2026-11-19): a one-paid row (three cells, one unit) completes in the session's second machine phase, the plaque
  taking the free centre cell, and the next save is cut after the chunk files. If the replay then has nothing free (a
  `--no-lend` host, or the Place removed since) and the outside chunk is the old one, the centre cell (holding the
  plaque) is stamped PAID with the one unit and the completion's plaque overrides it again: the unit is lost, never
  made. The matrix lists these eight combinations (`ACCEPTED_LOSSES` in `plan_cut_matrix.rs`); every other of the 120
  conserves its units exactly or loses none.
- A piston can displace a stamped paid plank before a cut save: two from one [D] (S3, review of C3r, 2026-11-19). A
  Plan stamps a paid plank away from the future plaque, a plain piston pushes it outside the footprint and retracts,
  and the next save is cut after the chunk files (both cells in one chunk) and before `world.dat`. The restore sees
  air at the planned cell, so nothing is presettled and the old unit stays locked; the replay stamps a second paid
  plank, and the displaced original stands beside it. Pinned by
  `a_piston_displaced_paid_plank_and_a_cut_save_make_two_from_one_known_limit`. No Plan mechanism can tell a stamped
  plank that moved from one that was never stamped (the stop rule), so it is referred to the owner. Same class as
  the interrupted-save exceptions (§11.2). Trigger: atomic saves.
- A save cut after a chunk write can bring a laid captured Plan (or other face attachment) back on the block a Plan
  stamp put in its cell since: the old record lays it on the new block, which the reload presettles and the stamp
  settles without writing, so nothing is recovered from it. The Plan is RETAINED on the stamped block, still there to
  peel, not spilled; it exists once (the lost session's spill is gone with the session). An ordinary stamp, and the
  plaque, still hand an attachment back once. Pinned by
  `a_cut_replay_leaves_a_laid_plan_attached_to_the_stamped_block_known_limit` [D] (S3, review of C3c, 2026-11-19).
  Trigger: atomic saves, or a way to tell a restored attachment from one laid on an exact match since.
- A power loss during a save can leave a chunk file renamed in place with part of its data unwritten (chunk files are
  written by `write_atomic_nosync` with one directory sync per save, by design): a zeroed free-mask section reads that
  chunk's free blocks as paid. The same power loss can already zero a chunk's blocks; this predates S3, and a process
  interruption is not affected (§11.2). Trigger: a per-file sync for chunk files [D] (S3, review of C4, 2026-11-19).
- A build from before S3, opening a world whose first S3 save was cut short, sets aside any chunk file that holds a
  free section, as it does any file of a length it does not know, and regenerates that chunk.
- Material classes are hand lists; a modded or future block must be classed by hand (the exhaustive test forces it).
- The Bloomery has no lit look: it keeps one block id and shows no sign that it is burning (S5). Its only reading is the
  hover text (§5.4).
- A Bloomery's burning unit is lost when the Bloomery is broken (S5). The power device keeps only the burn time of the unit
  now burning, never a store, so a break or an operator write loses at most that one unit and spills nothing.
- Mirror believed deposits reach the Bloomery (S5, the existing allowance, not new). In Mirror a chest deposit the server's
  copy cannot cover is believed within the existing allowance (64, then 4 a second; a Creative seat's deposits skip the
  bucket), so a modified client can turn that much believed fuel into iron; Strict has no such allowance.
- `--no-lend` and the Bloomery (S5, BRIDGE, deleted with the flag). In a `--no-lend` world (Mirror only; Strict is refused
  there) the host's client runs the machines on its own copy while a joiner's chest clicks land in the server's copy, which
  the next mirror pass overwrites: a joiner's fuel can leave its bag and never burn, and an ingot a joiner took can reappear
  in the chest (measured: one ingot made, one in the bag, one back in the chest, and it stays one over for 40 more ticks, no
  runaway). A Stone Mill a joiner places there has its machine record only in the server's copy, so a host-built Bloomery
  beside it is unfed while the host lacks that record; a reopen makes it, and so does a host-side Plan stamp that settles on
  that exact mill (§5.6). That flag is a one-release escape hatch and S5 adds no conservation to it.
- In the stricter inventory mode, moving items in a chest slot at the moment a machine changes that slot can disconnect the
  seat (S5, inherited from S4's shared-container rule). The server finds the click's starting contents differ, commits
  nothing for it (the action's fate is `ActionFate::NormalisedAcceptedNoop`) and closes the session (the reason is
  `StrictTeardown::Unconfirmed`): the move does not happen, and the machine keeps the one item it took. Only the slots the
  click changes are compared, so a click on another slot of the same chest still succeeds. It is already true of a Stone
  Mill's chest and of two players in one chest, and a fuel chest of leaves changes once a second, so it will be met in play.
  Measured: the bag unchanged, the chest 4 coal to 3 (only the machine's draw), the seat released, and a rejoin under the
  same key gets that bag. Keeping the seat connected is shared-container recovery work for the multiplayer lane, raised
  with the owner at the S5 merge.
- A Bloomery placed under another player's chest burns that chest's fuel (S5). The chest directly above is the fuel source
  whoever owns it, so a Bloomery set up below a chest someone else stocked takes that chest's fuel.
- A Strict seat's Site Board is read-only (S5, a second recorded exception to the Mirror and Strict parity rule, beside
  S2's hand strike): editing a board's player jobs from a Strict seat is not built at the baseline, because the request is
  untyped and an untyped request closes a Strict session. It reads the ask rows, which ride packet 80, and its add, tick and
  remove controls are drawn disabled. It shows no help line at all, since "Pick the jobs your crew is on" would invite an
  action the seat cannot take.
- In a `--no-lend` world a joiner sees no ask rows on a board in a Place the host founded this session (S5). A Place founded
  during the session is absent from the server's copy (the `--no-lend` limit above), so no Place view of its key reaches the
  joiner; the host's own board shows its asks. BRIDGE behaviour, deleted with `--no-lend`.
- Closed-ask ticks are session-only (S5, §11.1): they are not saved, so a reopened world's boards show no ticked rows until
  a recount next closes an ask.
- The Places step and the machine step run in a different order on different executions (S5, the order S1 to S4 set,
  pinned by a test, not changed). The standalone client, the web build's single player among them, runs the Places
  recount before the machine step in its tick, and a dedicated server runs the machine step first. So an output that lands
  on the very tick of a recount is counted by that recount on a dedicated server and only by the next one, 1,200 ticks
  later, on the standalone client: a Bloomery's first ingot gives Iron capacity 3 at once on the one and 0, then 3, on the
  other, and if it is the third working Bloomery the board keeps ask 11 for that one more recount. Where that capacity is the step that takes a Place to its next stage,
  the stage latches one recount earlier on a dedicated server; and if the machine is broken between the two recounts
  (one that only stops, for want of fuel or power, still counts at the standalone client's next recount: its output
  stamp is 1,200 ticks old, well inside the working window), the dedicated server's Place has latched the stage (a Village with free iron, say) and the standalone client's
  has not, and each world saves what it reached. A block placed in that interval can likewise cost a bag item on the one
  and be free on the other. Each world is whole and deterministic on its own path; the two paths are not the same
  simulation at that tick. It happens only when the
  output tick is itself a recount tick, and the Sawmill and the Stone Mill share it. Changing the order would move S3's and
  S4's expectations, so it waits for a decision of its own.
- A hand-edited save can give a chest a very long slot list (S5, inherited): the restore takes the saved slots as they
  are, and every machine that scans a chest walks all of them each beat, as a Stone Mill and a hopper already do. A
  Bloomery's output chest and its fuel chest are scanned the same way. Such a chest also holds more than its tier allows:
  a wood chest saved with a 28th slot takes a Bloomery's ingot there. Checking the saved slot count against the tier
  belongs at the shared restore boundary and waits for a decision on what happens to the excess items.
- The power hover is placed from the seat's viewport in physical pixels read as egui points (S5 inherits it: the
  Bloomery's label is drawn by the hover every power device uses, and adds no path of its own). On a display at two pixels
  a point, a split-screen seat's hover can reach into the next seat.
- On the smallest seat, 320 by 180 points, the Site Board's scrolling body is shorter than one 44-point row (S5): a row's
  centre can be scrolled to and tapped, but its whole height is never in view at once.
- The older-save fixtures for footer 75 are written by the current writer with the footer relabelled (S5, the
  repository's convention for older-save fixtures), so they would not catch a change to an existing record's encoding that
  the current reader also understood. S5 changed no existing record's encoding.
- **Open Plans (S6a): a joined seat.** A joined player cannot take a copy until S6b. Its plaque window is a small one with
  two lines, "This plaque's history is kept on its host." and "Copies are taken on the host's own screen for now.", and Close.
- **Open Plans (S6a): old builds.** A build finished before this update has no Plan to copy, except a village building
  and a player's own build of an unchanged shipped Plan (not one a Builder was commissioned to make; and an old plaque
  whose record is exactly a shipped Plan's is given that Plan even if what was built there was empty).
- **Open Plans (S6a): names.** A copy of a player's design shows a two-word name, not its maker's title, and a second design
  can draw the same two words (256 names), while a village building's copy keeps its shipped name.
- **Open Plans (S6a): a copy is never a Master.** It cannot be the parent of a Save As (an owner call), and a vendor's direct
  Master listing refuses it. A vendor switched from Licence mode to Master mode with any non-Master Plan in its slot still
  lists it as a Master, as today (an existing vendor gap, not changed here).
- **Open Plans (S6a): the share.** A world keeps about 12 MiB of different designs (a little more when builds begun before the
  update, begun while hosting with `--no-lend`, or villages take it past, or when an exported world's kept Plans were written
  by another compressor and are rewritten longer), and a build that would pass it cannot start until some design has no
  plaque and no build left. A design whose own history has passed 1 MiB cannot be built at all. Build credit reaches 64
  ancestors, as it does for the original.
- **Open Plans (S6a): who can copy.** In the browser only the first player takes copies. A Spectator cannot take a copy. Only
  A and B work on a controller. No test runs the web build's windows (the browser smoke checks the landing page only), so
  the web rests on the wasm compile, the shared code's native tests and one tester-sheet step.
- **Open Plans (S6a): the size of the file.** A dedicated server, and a player who is hosting, will not reopen a world file
  that has grown past 64 MiB, which no writer prevents today and S6a does not change (known debt, in `CLAUDE.md`; the keep's
  part of that file is its share, the exceptions just named, a marker and a length for each body, and its binding rows;
  every copy a seat carries is saved whole in its bag as well, like any Plan). The browser's Plan cache keeps the body of
  every Plan a player has held, copies as well as their own captures, uncompressed and loaded at each start, as it does
  today (bounding it is separate work on `plan_store.js`).
- **Open Plans (S6a): a crash in a save.** After a crash in the middle of a save, a plaque that was replaced at the same cell
  since the last whole save can give the older Plan until it is rebuilt, or, when it is the chunk that was not written, can
  have no Plan or the newer build's.
- **Open Plans (S6a): `--no-lend`.** While hosting with `--no-lend` the keep sleeps (a bridge, gone with the flag): no copy
  is taken; a build finished then has no Plan to copy afterwards either (except a player's own build of an unchanged shipped
  Plan, not a commissioned one, finished while the world's keep had never been migrated, which the later migration binds);
  and a plaque broken or replaced then keeps its old binding until its column is next loaded without the flag, so a plaque put
  in its place during such a session can give the older Plan. Since S6a, a build the host's own world finishes in such a
  session never reaches the owning server's copy, so the next receive sets the host's plaque cell back to air.
- **Open Plans (S6a): a hand-edited save.** A save edited by hand can put any bytes in the keep, as in any field. The engine
  never offers, copies, exports or hands over a kept body it has not checked, and never writes an identity into the keep
  itself (every insert goes through `plan_keep::bind`'s keepable check, `install_built`'s wash, or `restore` after the
  wash): every open and every import of a world, and the personal-record write at open, drop what is not an award (a body
  that names an author, a typed title, an oversized or damaged blob) with the bindings that name it, and a handover carries
  only washed bodies. An `author_npub` in a kept Plan, or in any link of its lineage, also stops an export.
- **Open Plans (S6a): lineage hashes, the console and the receiver.** A kept Plan's 32-byte lineage hashes survive the wash
  (S11 rebuilds chain hashes when a Plan file or folio draw is admitted). Bytes already at rest in a `world.dat` file are a
  file-moving limit: they stay until the engine's next successful save of that world, and the console moves files byte for
  byte. The keep is new in S6a, so no released build holds one. The handover receiver's `archive.tar.gz` holds the sender's
  raw checkpoint until promotion, and is kept on purpose: the import receipt (v2) is checked by deriving the washed world
  from its signed member. An import in flight across the upgrade restarts.
- **Joiners never set Keystones or Foundation Stones in S9 (Tier 3 S9-1, owner call 10).** A joined seat, in either
  inventory mode, is refused placing block 389 or 390 before anything is taken, and the authority refuses a modified
  client's edit (`EditRefusal::WorkLater`) before Mirror settles it or Strict stages it: no grant, no refund, no block.
  The Work Plaque (391) and the Ribbon (392) are written by the authority alone (a joined placement is refused
  `Protected`) and are never items. A joined seat sets them in no later S9 step either; joined Work play (S9-9) is the
  window and the hands, not Keystones.
- **Joined Great Works (Tier 3 S9-9, owner calls 10 and 11).** A joiner lays stage cells by hand, reads the
  Cornerstone's and the plaque's windows (packet 85), holds the Raise, thanks, hangs Ribbons and leaves a garland. It
  does not choose a Work or start a stage build (answered `NotYet`), and sets no Keystone or Cornerstone (above). So
  a host whose only helpers are joiners raises the lesser Work, and a dedicated server, with no local seat, cannot
  start a Work: one carried to it waits at its Keystones step. A keyless joiner counts for nobody (one garland per
  connection). Spec W §7.
- **A raised Work's halo is the authority's for joiners too (S9-9).** A joiner's death in a halo keeps everything and
  returns at the Hearth (`hearth_return::death_place`, every body), and the joiner is told so by
  `DiedOf.kept_at_hearth`. The later Lighthouse signal lights the glass on the way home (Spec 03 §4.7c).
  The projected beam remains deferred.
