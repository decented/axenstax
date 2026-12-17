# Living World Tier 3 and Between Worlds: build plan

Status: READY TO BUILD, not started. 2026-11-15. Nothing in this plan is built until the owner says "build it"; when
they do, start at S0 and work down. Revised later on 2026-11-15: the PIN Family lock is replaced by the machine
admin and signed grants, and guests (S15) are added. Voice (S16) is **parked by the
owner** until the rest of this plan and the Keep are settled. Reworked again after an independent readiness review
of S0 to S4, and once more after a second review: the slice sections below, T and B §1 now carry every contract
those slices need. Updated on 2026-11-16 with the owner's decisions of that day (the owner calls below, T §0).

**Specs** (read the one a slice names before starting it):
- T: `docs/superpowers/specs/2026-11-15-living-world-tier3-the-turn.md`
- W: `docs/superpowers/specs/2026-11-15-living-world-tier3-works-and-blimp.md`
- B: `docs/superpowers/specs/2026-11-15-between-worlds-and-safeguarding.md`
- V: `docs/superpowers/specs/2026-11-15-voice.md` (parked draft)

**Goal:** a world that starts scarce and turns plentiful place by place through what its players build, with open
Plans, shared Great Works, and travel between self-hosted worlds that moves people and ideas and never materials,
safe by default for every player.

## Before the first slice (read this first)

- **The branch is up to date.** These documents were first written against the 0.2.40 release. The main branch has
  since moved (0.2.41: logs keep their tree's kind and any planks craft where the kind of wood does not matter;
  rebindable keys; a death buries the off-hand; other playtest fixes). It is merged into this branch, and the code in
  this tree is release 0.2.41. The allocation baseline was verified against it:

  | Quantity | Value at 0.2.41 |
  |---|---|
  | Last block id; registry entries including air | 381 (Hearth); 382 |
  | `WorldSave` fields; layout revision; save format | 64; 10; 74 |
  | `PROTOCOL_VERSION`; last packet tag; last `EntityKind` | 103; 82 used (`HearthView`) and 81 held; 39 (`Projectile`) |
  | `ItemAction`; `ItemNote` | `Hearth` is 16; up to 33 (`NoSuchGuest`) |
  | `SimSystem` count; atlas layers | 30 (it already counts `Places`); 512 (highest index 511) |
  | Wood species; grove bits | 7; bits 0 to 6 |

  The table was corrected at the S3 spec check (2026-11-18) against the code after S1 and S2; at release 0.2.41 itself
  the figures were 380, 63, 9, 72, 101 and 79. S3 takes blocks 382 and 383, layout revision 10 to 11, save format 74 to
  75 and protocol 103 to 104. The real pins S3 moves are `block.rs` (`!is_known(HEARTH + 1)` and
  `LANTERN + 1 == HEARTH` gain `HEARTH + 1 == SAWMILL`, `SAWMILL + 1 == STONE_MILL` and `!is_known(STONE_MILL + 1)`),
  `test_integration/feast.rs`'s `SAVE_LAYOUT_REVISION`, the `save_format.rs` footer row and tripwire, and the
  registry-length assertion in `test_integration/building_variants.rs` (C1 updated it). Block 384, field 65, tag 81 and entity 40 are still free, and the
  chunk lengths 8,192 and 8,704 and the proposed 9,216 are unaffected. A grave now holds 37 slots, but that is a list length and not a save-layout
  change. Line numbers quoted in the specs may have drifted again; find a function by its name.
- **The wood baseline (0.2.41, checked against the code; T §5.2, §5.4, §6.2).** Logs keep their tree's kind, so S3
  starts from these facts and not from a re-check:
  - The Sawmill's output reuses `block::species_for_log` (it reads both rubber states) and `planks_block_for`: four
    planks of the tree's species per log.
  - The grove has seven bits, Oak 0 to Rubber 6.
  - Every species log block and a tapped rubber log is in the Wood class. Mining a species log now yields that log
    block (a tapped rubber log yields the plain rubber log), not a `GreenLog` material. The legacy `GreenLog`,
    `SeasonedLog` and `KilnDriedLog` stay species-neutral and craft and place as oak.
  - Crafting substitution (any planks where the kind does not matter) does not make Plan materials or placed block
    ids interchangeable: a Plan cell stays an exact species.
  - S3's tests broaden the paid and free drop fixtures and the 64-log-tree fixture across species. The electricity
    tests already use oak block items in place of `GreenLog`.
  - The Bloomery's "any furnace fuel" inherits the new values: every species log burns 30 seconds, every
    species of planks 12 seconds, leaves 1 second.
  - Needing no change: the Sawmill output, the grove mask, per-cell free placement, exact-species Plan cells and the
    no-yield rule for a free rubber log.
- **Input and recipes (0.2.41; T §11.4, §3.1, §5.2).** Keys and buttons now resolve through `keybindings::Bindings`.
  S0 to S4 add **no new bindable action**: the Hearth opens, and the hand strike is reached, through the existing
  `Action::Use`, whatever it is bound to. A slice that adds one later lists every site it touches: the `ACTION_TABLE`
  row with a stable id, the resized table and `Action::ALL` with the default-parity fixture, `press_action` in
  `input.rs`, the persisted overrides in `graphics_settings.rs`, the reference rows in `controls.rs`, the context
  synchronisation in `game_loop.rs`, capture and routing in `lib.rs`, and, for a toggled panel, the `OpenPanels` and
  `mouse_toggle_closes_panel` mapping. Recipes are added to `match_recipe_exact` in `crafting.rs`, each with its
  catalogue card (S1 and S3 say which).
- **Gates of the new tests.** No new `check.sh` step or standalone lint was added by 0.2.41. The binding-table,
  default and conflict tests, and the recipe and window tests this plan adds, run through the existing library-test
  gate and extend the registries named above. There is no pinned total item count; the block-count pin still takes
  the increments this plan names.
- **How this plan was checked.** Slices S0 to S4 went through seven rounds of independent review against the code
  and were each judged ready. A further check of S0 to S4 against what changed in the code between 0.2.40 and 0.2.41
  found the changes now written into S1 to S4. After the seventh round, S2 grew: the owner's rule for blasts and
  fire in a place needs hand lighting of kegs and flammable blocks, which is unreachable as built (T §7.5, E14), and
  the keg-lighter record and the kept-credit hooks were added. That part has not been reviewed against the code;
  review it before S2.
  **Nothing after S4 has been checked against the code**, including the admin, guest, storage and railway slices
  decided the same day. Before any of S5 to S18 is built it gets the same treatment:
  detail it against the code, have it reviewed independently, and repeat until it comes back clean. Expect several
  rounds.

## Owner calls (the spec picked a default for each; change any before its slice starts)

1. **Editions: settled by the owner, one install.** No record existed of a decision for an 18+ build and an
   under-18 build. What a player may do is decided on the machine by the admin's signature (B §7).
2. **The Place is 9 x 9 chunks round a Hearth** (T J16), and worldgen villages are Places from the start.
   Owner: fine for now, to be judged in play.
3. **"Free" means no cost to place inside the place, and a block placed free never drops** (T J19), wherever it
   later is; nothing is conjured. Owner: accepted, to be tested. (A block someone paid for drops as it always did:
   the spec's proposal, T §6.2.)
4. **A member roll at the Hearth and a deed list on a Work's plaque show names** (T §7.4, W §4.2). This revises
   "never shown per person" to "never a number about a person". Confirmed by the owner for the roll and the
   plaque, and on 2026-11-16 for the other three: the present-guest list with Welcome, villagers greeting members by
   name, and the keepsake's "from" (T §7.4).
5. **A Great Work comes in two sizes** (owner; W §3.5): a lesser one a player can raise alone with villager
   hands, and the full one that needs at least two real players, with a greater gift and a fuller plaque.
6. **Typed chat with people who are not contacts is an admin line, off by default** (owner, B22). This replaces
   the September ruling.
7. **A household with no identity app has no in-game admin** (B §7.9, confirmed by the owner); no PIN lock. A player
   with no persona cannot play online by contact or chat at all.
8. **A name travels only when the admin turns that line on** (owner). Every step up is its own line, off by
   default; there is no "open everything". No parent link is ever proved to the game.
9. **A server is reached through contacts or a Keep** (owner, B24); this applies on every machine. **Play on the
   local network is off by default on a machine that has an admin**, as its own line the admin turns on, `LanPlay`;
   a machine with no admin is unchanged (owner, 2026-11-16; B29, B §7.5, T J26). A player with no verified key exists
   only on the local network and on local split-screen seats. Built in S10.
10. **Voice is parked** (owner): specified and built after everything else here and the Keep.
11. **Existing worlds get no turn and no migration** (owner; T §2.4). The turn is for new worlds.
12. **Numbers** (needs, rise times, deed thresholds) are first guesses for play to correct. Owner: start with
    them and adjust after testing.
13. **Existing rules this tier changes** (T §0, E1 to E14). Settled on 2026-11-16: the owner decided E1 (moved
    blocks keep their author and free mark), E2 and E3 (blasts and fire inside a place: only a keg or a flame a
    person of the place lit by hand harms player-built blocks there), E5 for blasts and fire (the Hearth and Works
    blocks proof against both, for everyone) and E8 (a safe death returns the body at the Hearth with its things,
    from a mine beneath too); the rest the owner delegated to the spec, which keeps its defaults. E14 (hand lighting
    made reachable, which E2 and E3 need) is the spec's own [P].
14. **Other calls, settled on 2026-11-16:** the one guest rule (T J24, owner), what the game keeps to judge a deed
    (T J25, owner), and, delegated to the spec: blueprint paper free where Wood has turned, crews placing twice as
    many cells a beat at Village stage, a warned raid called off when its village becomes safe, a mill never felling
    across its place's edge and free to fill a Commons Shelf, only food crops counting towards Food (T §5.1: the
    fields term now caps at four kinds), farm animals left unsaved so the Food animal count resets on reload, and an
    operator setting 1 to 4 deeds.
15. **Still awaiting the owner:** that a Creative or flat world never turns (T J22), the approval of a new persona
    (B §7.4), the host's exception to open Plans (B2), and staging every save's chunk files against `world.dat`, an
    engine change outside this tier (T §15).
16. **Open Plans (S6a), defaults taken on 2026-11-24, awaiting the owner:** a Plan copied from a plaque may not be a
    Save As parent (default no); a kept Plan carries a two-word name made from its design and not the name its
    maker typed (default yes); a world keeps at most 12 MiB of different designs, after which a new design cannot
    be started until one has no plaque and no build left; only things built after S6a, and village buildings,
    give a copy.

## Global constraints (every task implicitly includes these)

- **Red lines** (`CLAUDE.md`): no directory; no AxeNStax-operated server or relay in any path; no central data; never
  positioned as a social product; no bypass path for a safeguard. Each spec has its own red-line section; a slice
  that touches networking, identity, discovery, data or public copy re-checks it before merge.
- **The web taster stays anonymous and offline.** Nothing from S6b, S10 to S15 and S17 may appear in the wasm
  bundle; add each new native-only symbol to `tools/smoke/forbidden-symbol.mjs`. Places, Works and freedoms (S1 to
  S5, S7 to S9) are gameplay and do compile for web single-player, and so does S6a (world state and a local window).
- **One simulation, four paths.** Every authority rule must run standalone (client `GameState`), on a lending
  host and `--solo-hosted` (inside the authority window), on a dedicated server, and as a Keep's world
  (`--keep-world`, which has no clock or randomness of its own: rules count ticks and nothing else, and their
  state must survive a Keep checkpoint and restore). A Keep's world runs with nobody in it; a Place with no body
  standing in it is not stepped (T §3.5), so an empty Keep neither rises nor slips. A slice is not done until tests
  prove the first three paths, each with the harness T §14 names for it (`TestHost` for the authority, the lend
  window for a lending host, a real `HostedServer` and `RemoteClient` for joiners in both inventory modes,
  `HeadlessGame` for the client). The checkpoint half is tested now through the `authority_checkpoint` API; a
  test through `--keep-world` itself is added once its runner calls that API. No rule may depend on a villager
  entity existing (T J20).
- **Harnesses that are not in the gate.** `HeadlessGame` tests are `#[ignore]` (they need a GPU) and `./check.sh`
  does not run them. A slice that adds one runs it locally (`cargo test --lib -- --ignored game_harness`, one
  build at a time) and says at merge that it did; done-when clauses list them apart from the gate.
- **Joiners.** Every rule that changes what a body may do is decided by the authority and predicted by the client
  from what it was told. Mirror and Strict inventory modes must both agree, with one recorded exception: S2's hand
  strike is Mirror and local only until Strict block uses land (T §7.5, §15). S5 records a second: a Strict seat's
  Site Board is read-only (its job requests are untyped). S6a records a third: a joined seat, in either mode, cannot take a copy of a Plan until S6b (it is shown a line saying so). No new believed-items path.
- **Append-only.** New blocks after the last id; `WorldSave` fields appended last, `#[serde(default)]`, with the
  field-count tripwire, footer row, digest, checkpoint, export and handover decisions; packet tags and enum
  variants appended; `PROTOCOL_VERSION` bumped with a note. Follow the built procedures (add a block, add a field,
  add a protocol field) and edit the Spec 02 sentence the test checks. Never grow a struct that sits nested
  inside an earlier field (`PowerDeviceData`, `ConstructionAnchorData`, `PlayerSaveData`): bincode is positional,
  and a longer element shifts every later byte; use a side table in a new field instead. The sites a new field
  touches are named in T §11.2; a new block also moves the block-count pin (`test_integration/building_variants.rs`);
  a new module is registered in `lib.rs`, a new integration file in `test_integration/mod.rs`.
- **Identity-bearing save data is dropped by world export.** Every new field says which of its parts name players.
- **Copy.** UK English. No money or earning word on any text surface (`copy_lint`). Player copy says "plenty",
  "short", "of this place", "guest"; never "abundance", "scarcity", "economy", "anonymous" or "untraceable", and
  never "safe" or "cannot be harmed" of a
  place (it says "quiet nights"; internal names such as `safe` stay).
  `copy_lint` scans only top-level `*_ui.rs` files and `menu.rs` by itself: a slice that puts player strings
  anywhere else adds that file to its list. Public copy claims only what is built and verified (no "a place cannot
  be harmed": T §7.5 says what is protected).
- **Specs are the source of truth.** Each slice appends an `**As built (Sx).**` paragraph to its spec section and
  updates the numbered specs (01, 02, 04, 05, 06, 08), `CLAUDE.md`, the player guide and the AI guide per T §12.
  Site copy under `tools/sites/` changes only with the release that ships the slice, never ahead of it.
- **Concrete, not cards.** Files under about 500 lines; one responsibility per module; anything temporary is marked
  `// BRIDGE: <what it becomes> — replace when <trigger>`; never build on a bridge.
- **This laptop crashes when the CPU is maxed.** One cargo job at a time: `CARGO_BUILD_JOBS=4 nice -n 10 cargo …`,
  own `CARGO_TARGET_DIR`, `CARGO_INCREMENTAL=0`, `TMPDIR` on the main disk. `./check.sh` in the foreground, green
  before merge. Ask any other running session before a compile. One build at a time also covers packaging.
- **Gates.** Each slice's gate is `./check.sh` (native clippy, build and tests, and the wasm bundle; it builds no
  Android and no installer). Before a tester build is released, separately from any slice: the existing Android
  script (`tools/packaging/android/build-apk.sh`, which uses no Gradle) and an on-device check of the Hearth window
  and Welcome; and a split-screen check of two seats with different standing in one place (one a member, one a
  guest: the roll, the guest list, the break rule and the free classes as each seat sees them).
- **Git.** One worktree per slice. Path-restricted commits (`git add <paths>`), never `-A`. No force-push. No AI
  attribution, session links or model names in commits, PRs or docs. No absolute host paths in the tree.
- **Tests that set a PIN use 123456.**
- **Review.** Slices marked **review** get an independent review of the diff (correctness) before merge, even when
  green: they touch saves, the wire, multiplayer authority, identity or keys. Tests written by the implementer do
  not count as that review.

## Number allocation (reserve now so parallel slices do not collide)

| Thing | Allocation |
|---|---|
| Blocks | Taken: 381 Hearth (S1); 382 Sawmill, 383 Stone Mill (S3); 384 Bloomery (S5); 385 Cobbled Deepslate (main 0.2.42, not Tier 3's); 386 Gate Arch, 387 Signal Lamp (S12a, as built); 388 Gas Works (S8a). 389 Cornerstone (the Foundation Stone), 390 Keystone, 391 Work Plaque, 392 Ribbon (S9-1, built on `tier3-s9`). Planned: the Mast (S8b) and the Library block (S18) take the next free id at their merge. An id is final only at merge: a slice that lands first takes the next free one (corrected 2026-12-03: the table had given 392 to both S9 and the Gate Arch, which shipped as 386) |
| `WorldSave` fields | Taken: 64 `places` (S1, its whole layout: T §11.2); 65 `plan_keep` (S6a); 66 `plan_makers`, 67 `plan_marks` (S11, as built); 68 `gates` (S12a, as built). 69 `works` (S9, built on `tier3-s9`: layout revision 17, footer 86). Planned: `blimps` (S8b) takes the next free field at its merge (69 if it lands before S9, and then S9 renumbers). **A field's number is its merge position** (corrected 2026-12-03: 66 and 67 were planned for S8 and S9 but S11 took them) |
| `WorldMeta` | `pace` (S1) |
| Packet tags | 80 `PlaceState` (S1); 81 `PlanBody` (S6b); 82 `HearthView`, request and reply (S1; voice is parked and no longer holds it); 83 `GateState` and 84 `GateEntered` (S12a, as built); 85 `WorkView`, both ways (S9-9, built on `tier3-s9`; corrected 2026-12-06: 83 had been reserved for the Work Plaque view) |
| Wire fields | `WorldRules.pace` (S1); `InputPacket.edit_free`, and an appended `free` on `ActionIntent::Edit` and on `ActionIntent::DoorPlace` (S3); `PlaceView.asks` and `PlaceView.closed_asks` appended (S5); `PlaceView.works` and `DiedOf.kept_at_hearth` appended (S9-9) |
| `EntityKind` | 40 `Blimp` (S8) |
| `SimSystem` | `Places` (S1), `Blimps` (S8), `Works` (S9) |
| `PowerDeviceKind` | `Sawmill`, `StoneMill` (S3); `Bloomery` (S5); `GasWorks` (S8a, tag 18), `Winch` (S8b) |
| `ItemAction` | `Hearth` (S2), `PlanCopy` and `PlanBuild` (S6b), `Blimp` (S8), `Work` (S9; index 17 on `tier3-s9`, 18 after `PlanCopy` at the merge), `Gate` (S12; set or clear an arch's destination, B §5.5) |
| `EditRefusal` | `NotOfThisPlace` (S1); `NotFree`, `NeedsNaturalStone` (S3, appended); `WorkLater` (S9-1, host-internal) |
| `PROTOCOL_VERSION`, save layout revision | one bump each per slice that adds a block, field or wire item; S3 takes protocol 103 to 104, layout revision 10 to 11 and save format 74 to 75; later slices take the next number at merge time |

If slices land in a different order, keep each slice's ids as allocated here.

## Slices

| # | Slice | Spec | Depends on | Save / wire | Review |
|---|---|---|---|---|---|
| S0 | Privacy fixes | B §1 | none | none | **review** |
| S1 | Places, pace, Life, the Food turn, freedom from hunger, the Hearth and its founder | T §2 to §4, §5.1, §5.6, §6.1, §7.5 (Hearth rows), §11 | S0 (the Hearth window's names use S0's `display_text::sanitise`) | block 381, field 64 (whole layout), packets 80 and 82, `WorldRules.pace`, `EditRefusal::NotOfThisPlace` | **review** |
| S2 | Standing: deeds, welcome, the roll, the guest rule | T §7 | S1 | `ItemAction::Hearth`; fills rows S1 reserved, no save number moves | **review** |
| S3 | Sawmill, Stone Mill, freedom from hauling | T §5.2, §5.3, §6.2, §11.2 (chunk records), §11.3 (prediction) | S2 | blocks 382, 383; the chunk records' free section; `edit_free` and the Strict edit's `free`; `EditRefusal::NotFree` | **review** |
| S4 | Freedom from fear | T §6.3 | S3 | none | **review** |
| S5 | Bloomery and the Village stage | T §5.4 | S3 | block 384, protocol 105 (`PlaceView` asks), layout revision 12 | **review** |
| S6a | Open Plans, local seats: the world keeps a washed copy of the Plan behind every plaque; a local seat may take a copy; the licence is no longer shown | B §2 | S3 (the copy is free where Wood is free) | field 65 `plan_keep`, save footer at merge, no wire change | **review** |
| S6b | Open Plans on the wire: the exchange carrier, a joined seat's copy, uploads, a joiner's auto-build | B §2 | S6a; its own evidence pass and plan review before any code | packet 81, `ItemAction::PlanCopy` and `PlanBuild`, protocol at merge | **review** |
| S7 | Crews | T §8 | S5 (local seats); S6b (joiners) | the `crews` list S1 reserved in field 64 | check |
| S8a | The Gas Works and Air | W §1 | S5, S2 | block 388, device tag 18, record kind 3, revision 16, protocol 110 | **built 2026-12-03 (branch `tier3-s8a`)** |
| S8b | The blimp | W §2 | S8a | the Mast block (next free id), entity 40, the next free field (69 if it lands before S9) | **review** |
| S9 | Great Works engine, the Lighthouse, deeds, plaque, thanks | W §3, §4 | S8a, S2 | blocks 389 to 392, field 69, packet 85, `ItemAction::Work` (as built on `tier3-s9`, protocol 111) | **built, awaiting the gate and merge** |
| S10 | Machine admin, grants, limits, approved contacts | B §7.3 to §7.5, §7.7, §7.8 | none | none (profile files, an optional system record) | **review** |
| S11 | Maker's mark, world names, Plan files, folio, refused marks | B §3 | S6a, S10; S6b for the one operation B §3.3 gives a joined player (opening a Plan file uploads its body for the host to decide), which S11 waits for or leaves out of its first merge by its own decision | fields 66, 67 (as built; planned 68, 69) | **review** |
| S12 | The railway Gate (one arch per world), then the Station Work (a junction) | B §4, §5.1 to §5.5; W §3.7 | S10, S11 for the arch; S9 for the Station (the Keep arch's look and Keep joins follow when the Keep is finished) | blocks 386, 387 and field 68 (S12a as built; planned 392, 393, 70), join field | **review** |
| S13 | Letters and visas | B §5.6 | S10, S12 | two local files, offer field | **review** |
| S14 | Names that travel; public claiming | B §3.4 | S10, S11 | Plan file field | **review** |
| S15 | Guests on a shared machine | B §7.6 | S10; carried profiles and grants need **the Keep finished** (local-game guests do not) | none | **review** |
| S17 | No storage on servers the player does not own | B §1a | none to remove public storage; backup to a Keep needs **the Keep finished** | none | **review** |
| S18 | The Library | W §3.7; B §2 | **the Keep finished**, S6b, S9 | one block id; Work id 3 in S9's `works` field | **review** |
| S16 | Voice | V | **PARKED** (owner): after the rest of this plan and the Keep | — | — |

**Order (owner, 2026-11-15).** (1) The first tester build: S0, S1, S2, S3, S4, none of which needs a Keep.
(2) Finish the Keep, its own work outside this plan, while that build is being played. (3) The later slices, which
can then use the Keep where they need it (the Library, S18; carried guest profiles, backups, the Keep
arch). (4) Voice, specified afresh and built last.

S0 and S10 depend on nothing, S6a needs only S3, and neither does S17's removal half, so each can be built at any time. The
playable order is S0, S1, S2, S3, S4 (S1 needs S0's shared sanitiser): after S4 a tester can found a place, turn
Food, Wood and Stone, feel all three freedoms a guest gets, and watch a place slip. That is the first build to put in
front of a player.

Each of S0 to S4 merges on its own, and the game is whole after each. After S1 a place turns Food, its founder
belongs to it and alone may break its Hearth, and everyone else is a guest who can never become more. After S2
others become of the place by deeds and welcome, and the guest rule holds: "Inside a place, in Survival, a guest
may place blocks but may not break, harvest, blast or
burn a block another player placed; people of the place may." After S3
Wood and Stone turn, free blocks appear, and mills work as machines in every world. After S4 a Hamlet has quiet
nights: no night spawns, no chasing and no contact damage.

---

### S0. Privacy fixes

**Files:** `world_archive.rs` (the export transformation), `display_text.rs` (new: the shared sanitiser),
`hosted_server.rs` (`sanitise_handle` calls it), `commands/builtins/workshop.rs`, `commands/dispatch.rs`,
`game_loop.rs` (publish arm), `open_stash.rs`, `plan_ui.rs`, `vendor_ui.rs`, `lib.rs`,
`tools/smoke/forbidden-symbol.mjs`, tests.

- [ ] Write the failing test `an_exported_world_names_nobody` (shorthand: it proves keys and name tables are removed
      from the records, nothing about signs or buildings) exactly as B §1 item 2 describes it: one of every row in
      B §1's table except the field-64 row (that field lands with S1, whose
      `an_exported_world_keeps_the_turn_and_drops_the_founder` covers it), a fixed test key in its hex and `npub1`
      forms, Plans with empty authors; decompress every archive member and inspect the decoded records; first
      `pack_world` (which must show every marker), then `pack_world_for_export` (which must show none, and each row
      in its export form).
- [ ] The Plan author preflight (B §1 item 2): an exhaustive walk of `WorldSave` over every `PlanData` and
      `DerivationLink` it holds; any non-empty `author_npub` refuses the export with the plain line, before anything
      is packed. A grave's stacks now include index 36, the off-hand (a grave holds 37 slots since 0.2.41), so the
      walk iterates the whole saved list and never assumes the inventory's length: an old 36-entry grave is walked too.
      Test `an_export_with_a_plan_author_is_refused`, one holder at a time, apart from the empty-author fixture above,
      and including a Plan with an author in a grave's off-hand slot (index 36) and one in an old 36-entry grave.
- [ ] `pack_world_for_export`: clear `owner_pubkey` and `published_to`; apply B §1's table row by row (local seat 0
      where the type has one, the claim removed where it has none). Do not call the handover `neutralise`.
      `unpack_world_for_import` accepts the result as it is.
- [ ] Confirm by test that the importer's first signed-in save claims the world (`claim_owner`), and that the
      handover checkpoint tests are untouched (export never runs on a handover path). Test
      `an_imported_export_gives_no_joiner_the_old_owners_claims` (B §1 item 2, "Who owns what after import"): a
      verified joiner's break in the exported Plot and its breaks of the Vendor, Tip Jar, Auction block, Plot Marker
      and Market Bell are refused (`ForeignPlot`, `EconomyOwner`); the host's seat 0 breaks a block in the Plot.
- [ ] Delete `/ws publish`, `CommandResult::PublishOverrideSet`, its executor arm and `beacon_publish`; keep the
      read-only catalogue constants. Add the forbidden symbol.
- [ ] `display_text::sanitise(text, max_chars, max_bytes)` per B §1 item 4; Plan and plaque text use it; no display
      code slices a string by byte index (the commissioner line in `plan_ui` today does).
- [ ] Add `no_production_plan_has_an_author` and `the_tip_button_is_not_drawn_for_a_link_with_no_author` (B §1 item
      5: the predicate is one function the test calls).
- [ ] Spec 02 (export), Spec 08 (privacy) and the safety page sentence about exported worlds, in the release that
      ships it.

**Done when:** these pass, all in `./check.sh`: `an_exported_world_names_nobody` (unit, `world_archive`),
`an_export_with_a_plan_author_is_refused` (unit, `world_archive`),
`an_imported_export_gives_no_joiner_the_old_owners_claims` (joined: a real `HostedServer` and `RemoteClient`),
`an_imported_export_is_claimed_by_its_first_signed_in_save`, `no_production_plan_has_an_author`,
`the_tip_button_is_not_drawn_for_a_link_with_no_author`, `sanitise_cuts_at_a_character_boundary_within_both_limits`,
and the forbidden-symbol check; `./check.sh` is green. Manual, once, at merge: export a world from native and from
the web build, import each into the other, and open a plaque. No save or wire number moves.

### S1. Places, pace, Life, the Food turn, freedom from hunger, the Hearth and its founder

**Files (new):** `places/{mod,state,scan,capacity,step,boons,village,standing,protect,tests}.rs` (`standing.rs`
holds the founder row and the break rule now; S2 fills it out), `places_client.rs` (the `RemotePlaces` map, edge
toasts, the Hearth view client), `hearth_ui.rs`, `test_integration/places.rs`, `test_integration/places_joined.rs`.
**Files (changed):** `lib.rs`, `test_integration/mod.rs`, `block.rs`, `crafting.rs` (the Hearth recipe, added to
`match_recipe_exact`), `crafting_catalogue.rs` (its card), `save.rs` (field 64, `recovered_meta`, `fork_world`,
`sort_unordered_rows`, the tail reader and tail-size table, the restore reconciliation in `apply_world_save_state`,
the test-only save cut), `shelf.rs` (the day baselines saved), `test_integration/commons_shelf.rs` (its "runtime only"
assertion kept for a pace-0 world, where it still holds), `save_format.rs`, `world.rs` (`apply_meta_rules`,
`World::places`, `World::free_cells`, `World::clear`), `menu.rs` (create dialog, world detail), `protocol.rs`
(`WorldRules.pace`, packets 80 and 82), `sim_lend.rs`, `server.rs`, `game_loop.rs` (standalone phase, HUD leaf, local
eat, the local break and placement arms, the `places.creative` flag), `hosted_server.rs` (per-joiner `PlaceSent`
planning modelled on `region_people`; `validate_block_edit`; the Hearth view; slot release clearing the view),
`remote_client.rs` (`RemotePlaces` beside `region_people`), `world_exit.rs` (`leave_world` clears the Hearth window
and edge toasts), `bloom/natural.rs` (the Places scan reuses `NaturalRegion::generate`), `combat.rs` and
`item_actions.rs` (the `fed` argument), `health_sync.rs`, `hosted_server/strict_item.rs` (`fed` on Strict eating),
`explosion.rs`, `piston.rs`, `plan.rs` (the Hearth rows of T §7.5), `worldedit.rs` (a Hearth written over is broken),
`test_integration/tick_determinism_lint.rs`, `copy_lint.rs`, `sim_digest.rs`, `world_archive.rs`,
`handover/live/eligibility.rs`, `server_main.rs` (`--pace`), `keep_world.rs`, `satoshi.rs` (three lines),
`tally_ui.rs` (Places block), `test_integration/authority_checkpoint_mutation.rs`,
`test_integration/building_variants.rs`.

- [x] Pure core first, with tests and no engine wiring: `PlaceKey`, `Place` and its three kinds, `Rung`, the integer
      step with the widths and checked arithmetic of T §4.2 to §4.5 and §11.2, the tide, Life's ease with its
      remainder and sign rule (T §3.4), the scan-slot order (T §3.4), `capacity::food` with the saturated crop counts,
      reading only the four food kinds, cap four (T §5.1), the land table and the ask list and priority (T §4.7),
      stage (T §4.6), `Boons`, `boons_at`, `safe_at` returning `Option<PlaceKey>` (T §3.3, halo list empty), and the
      client map's incarnation-then-sequence rule with tombstones and floor (T §11.3). All the pure tests of T §14
      except the S3 ones.
- [x] `WorldMeta.pace` on every path T §2.2 names, and only those; unknown values refused; `recovered_meta` reads
      it from field 64; `no_command_can_write_the_pace`, and `only_the_named_paths_write_the_pace` with its allowlist
      of write sites and carriers (T §2.2). No migration and no offer for an existing world (T §2.4): it loads with
      no turn.
- [x] Block 381 Hearth (not flammable; hand-placed only): registration, recipe, catalogue card; placement judged in
      T §3.1's order (restore first, then a village's hearth, then a new founding with its overlap and `MAX_PLACES`
      refusals and the next incarnation); a restore or a founding needs a standing key (T §3.1): a keyless joiner's
      own client places no Hearth outside every live Place it was told of and shows the line, and the authority
      refuses one that arrives (`EditRefusal::NotOfThisPlace`); `SavedPlace.founder` and the founder's member row,
      saved; the full break rule (T §3.1, §7.5: founder or member of 3 lived days, Wild or Camp only); every
      Hearth row of T §7.5's table (network, local, blast immunity, piston, fire, both Plan stamp rows); removed
      Places, restore (even at `MAX_PLACES`) and expiry. Layout revision and protocol bump, block-count pin, Spec 02
      sentence.
- [x] Village Places (T §3.2), only in a world whose pace is not 0, each with the next incarnation.
- [x] Active places (T §3.5); scanning and Life (T §3.4): three slots a step in the saved order (`scan_after`, the
      cursors), a slot spent on an unloaded column too, every scanned column read against a natural top generated at
      once when the Places memo lacks it; add every `places/` production file and `bloom/scan.rs`, `bloom/eco.rs`,
      `bloom/natural.rs` to the determinism lint by name.
- [x] `SimSystem::Places` on all three paths (T §11.1): `COUNT` 29 to 30, `ALL`, `lent_owner` = Server, the
      `every_tick` exclusion list, the tally tripwire; `World::places.creative` set at the start of every tick on
      every path; `lived_ticks`; the day mark (a day other than `day_marked`); the recount (`counted_tick` `None` or
      1,200 ticks old) with the land decision at the first wrap and the asks; rung stepping; the Creative pause.
- [x] Field 64 with its whole layout (T §11.2), every row S2 and S3 will fill present and empty
      (`next_incarnation`, `scan_after`, `incarnation`, `founder`, `machines`, the pending `last_name`, `lighters`,
      which export empties and handover maps as it does the member keys); `shelf_days`
      filled now (each Shelf's `DayMark`, restored only onto a cell that holds a Shelf); every site T §11.2 names;
      digest; checkpoint row; the presence rule (pace not 0, or `machines` or `crews` not empty; `shelf_days` alone
      never); export rule (founders `None`, members and pending emptied); handover rule (founder, member and pending
      keys mapped alike); the "saved before Places" test; an old save holding power devices still loading. Free
      provenance has no row here: S3 saves it in the chunk records (T §11.2).
- [x] Interrupted saves (T §11.2): at every restore, after the chunks are in, a Hearth Place whose Hearth cell holds
      no Hearth is made Removed on the record's lived day and a village's `hearth` naming none becomes `None`; the
      same check first in every Places step, and `worldedit::write_cell` over a Hearth breaks it at once (T §7.5), so
      no Place stands without its Hearth and the restore check finds nothing after a whole save; a Hearth no
      standing Place names is an ordinary block. A test-only cut after any number of chunk writes, before
      `world.dat`, in `write_world_folder_at`, `autosave_world_with` and the server's `commit_world_files`, on the
      pattern of `first_save_cut` and `joiner_stage::Cut`.
- [x] Lifetime (T §11.2): `World::clear` empties the Place table, the machine records, `free_cells` and the scan
      state; a generation twin inherits none of it; a released slot or a seat leaving drops its Hearth view (S4 adds
      the Hearth return to the same clearing); `leave_world` clears the client's Hearth window and edge toasts.
- [x] Packet 80 and the joiner's `RemotePlaces` (T §11.3): `seq` per connection, incarnation per Place, the client's
      per-key rule, tombstones with the 2,048 cap and the floor, full snapshot first on every connection (one per
      connection; a waiting client holds up to 256 packets and applies them after it in `seq` order; a duplicate or
      older full snapshot is ignored before anything is dropped), `gone` on removal, forgetting and leaving interest;
      the serialised-size test (`PlaceView` is 24 bincode bytes, T §11.3); one helper, `places::state::step_of`,
      builds the step for `PlaceView` and the Hearth view (0 unless Turning), and clients only map it to words.
- [x] Packet 82 and the Hearth window (T §11.3, §11.4): request, reply, the client-allocated view incarnation and
      its stale-message rules, reach, refresh, close, size bounds; `GuestToken` as its two variants; the same body
      built for local seats through `places::standing::view_body`, with no packet; the roll shows the founder; the
      guest list is empty until S2. The window opens through the existing `Action::Use` path on the Hearth, with no new
      bindable action and no new shortcut; the gesture hint reads `Bindings::hint(Action::Use)`, never a literal
      key or button name. Welcome (S2) stays a button inside the window.
- [x] Freedom from hunger: `fed` through every call site T §6.1 lists (local eat, local metabolism, Mirror
      `serve_eat` and metabolism, Strict `serve_strict_eat`); HUD leaf.
- [x] Edge toasts, Satoshi lines, Grown-up panel block; `copy_lint` covers `places/`, `places_client.rs`,
      `satoshi.rs`.
- [x] Docs per T §12 (the "presentation only" revisions land here).

**Done when** these pass, all in `./check.sh` unless marked:
- Pure: the T §14 pure list, S3's excepted.
- Authority (`TestHost`): `the_places_system_runs_on_a_dedicated_server`,
  `an_empty_dedicated_server_with_its_spawn_place_loaded_neither_rises_nor_slips`,
  `a_creative_spell_freezes_a_place_and_does_not_pump_it`,
  `a_saved_and_restored_world_makes_the_same_later_decisions` (T §11.1: three active Places, touched columns, a warm
  memo in the uninterrupted run, every footprint column loaded in both runs, mobs off, bodies standing still, no
  Feast on the day it saves; one Place's Shelf began its day at fill 127 and holds 80 at the save, then falls to 60 in
  both runs; saved on the step before a recount and again on the step before a day mark; save and load, and
  checkpoint and restore through the `authority_checkpoint` API; the scanned columns, Life, progress, states, asks and
  the Shelf's looted mark agree at every later step),
  `a_village_becomes_a_place_and_a_hearth_cannot_overlap_it`, `a_hearth_inside_a_village_place_becomes_its_hearth`,
  `a_broken_hearth_is_restored_within_three_lived_days_and_then_forgotten`,
  `a_hearth_restored_at_max_places_keeps_its_founder_members_and_rungs`,
  `a_hearth_survives_a_keg_a_piston_and_fire`, `a_world_at_max_places_refuses_a_new_hearth`,
  `a_plan_build_skips_a_hearth_cell_at_no_cost`, `a_new_world_entered_at_the_same_coordinates_holds_no_places`,
  `a_recount_marked_due_runs_on_the_next_step_in_a_young_world` (`counted_tick` `None` at tick 40).
- Save: `a_world_saved_before_places_loads_with_no_turn`, `a_torn_meta_gets_its_pace_back_from_the_places_field`,
  `an_old_save_with_power_devices_still_loads_after_field_64`,
  `a_pace_zero_world_with_a_machine_row_keeps_its_carrier` (pace 0, one `machines` row: saved `Some`, restored),
  `an_exported_world_keeps_the_turn_and_drops_the_founder` (each archive member decoded),
  `a_shelf_looted_after_a_restore_is_looted_as_in_an_uninterrupted_run` (fill 127 at the day's first look, 80 at the
  save; save and load, and checkpoint and restore; a withdrawal to 60 marks it looted in both runs),
  `an_interrupted_save_after_breaking_a_hearth_loads_its_place_removed` (cut after the chunk writes, before
  `world.dat`; restorable within 3 lived days), `a_hearth_no_standing_place_names_founds_nothing_and_breaks_as_a_block`
  (a Hearth placed since the commit: no Place, no window, broken by anyone, placed again it founds),
  `a_village_hearth_lost_in_an_interrupted_save_leaves_the_village_without_one`,
  `a_hearth_filled_over_by_an_operator_removes_its_place_at_once` (`/fill` over a founded Hearth and a village's:
  the Place removed, the village's hearth cleared, on that tick; a whole save then reloads with nothing changed).
- Lent (the lend window): `the_places_system_runs_once_inside_the_lend_window`,
  `a_lent_worlds_place_state_reaches_its_joiner`.
- Joined (real `HostedServer` and `RemoteClient`, Mirror and Strict):
  `food_fills_more_and_hunger_comes_slower_in_a_camp_for_a_mirror_and_a_strict_joiner` (feeding, healing, the regen
  cost, and a timer crossing the edge),
  `place_state_sends_a_full_snapshot_on_join_and_gone_when_a_place_is_forgotten`,
  `a_delayed_place_state_never_undoes_a_newer_one` (fed to the client's receive path out of order: a change that
  arrives before the initial full snapshot is held and lands after it; a duplicate of the full snapshot arriving after
  later changes is ignored and drops nothing),
  `a_place_founded_again_at_the_same_key_replaces_the_old_one_on_the_joiner` (forgotten, founded again: a new
  incarnation; a delayed view of the old one is ignored),
  `leaving_and_reentering_a_place_with_no_change_shows_it_again` (a `gone`, then the same incarnation at a higher
  `seq`; a delayed copy of the `gone` arriving after is ignored),
  `a_place_view_carries_a_stage_and_bits_and_nothing_that_names_anyone` (and a step 0 to 3 for the Turning rung,
  never a progress value or a percentage),
  `the_hearth_view_goes_only_to_the_player_who_opened_it_and_closes_out_of_reach`,
  `a_stale_hearth_reply_or_close_is_ignored` (a reply to a replaced view, a `Close` of an old incarnation),
  `a_joiner_cannot_break_a_founders_hearth`, `a_joiner_with_no_key_founds_no_place_but_sets_a_village_hearth` (its
  client places nothing, takes nothing and shows the line; a founding sent anyway is refused and undone; inside a
  village Place its Hearth becomes the village's hearth).
- Input (the existing library-test gate where the binding table can be driven without a window, and otherwise
  `HeadlessGame`): `the_hearth_opens_with_use_rebound_to_a_key_and_to_a_side_mouse_button` (default, a keyboard key
  and a side mouse button; the window does not open while another panel, chat or a text field holds focus or a modal
  is up, and the hint names the bound key or button).
- Client (`HeadlessGame`, run locally, not in the gate): `game_harness_places_step_standalone_and_solo_hosted`,
  `game_harness_a_fed_seat_eats_more_and_hungers_slower`, `game_harness_a_seat_cannot_break_anothers_hearth`,
  `game_harness_two_local_seats_open_the_hearth_window` (standalone and `--solo-hosted`: the founder seat and a
  second seat see the same body, built with no packet).
- `./check.sh` green.
- Manual, in a Sprint world played by hand: a place reaches Camp within about 10 minutes of a mixed farm (three crop
  kinds, two kinds of animal) and a kitchen standing in a green place. On Mixed land at Sprint the Food `need_eff`
  is 6; capacity 10 gives supply 1.67 and a rise of 7.2 minutes, plus up to 27 s for the first sweep (Life is
  unknown until it wraps) and up to a minute for the first recount; sooner with a Feast or more variety.

### S2. Standing

**Files:** `places/standing.rs`, `places/protect.rs`, `hosted_server.rs` (`remote_authored_allows`, the Hearth view's
roll and guests), `hosted_server/actions.rs` and `hosted_server/strict_item.rs` (`serve_strict_hearth`),
`strict_requests.rs` (`route_item`), `item_actions.rs` (the Mirror Hearth action), `protocol.rs`
(`ItemAction::Hearth`), `game_loop.rs` (the local break path and `commons_blocks_local_edit` sites; the row hook in
the placement and planting arms), `authorship.rs`,
`world.rs` (`set_placed`'s comment and the author carry), `piston.rs`, `falling_blocks.rs`, `worldedit.rs`
(`forget_cells`), `explosion.rs` (`resolve_blast` and `detonate_keg_core` take the lighter), `fire.rs` (`ignite` takes
the lighter; the spread step; the keg row), `power.rs` (the keg row at a power edge), `sim_machines.rs` (the lighter
taken at detonation), `tool_uses.rs` and `hands.rs` (flint answers a keg and a flammable block), `block_use.rs`,
`dispenser.rs` and `sim_clock.rs` (`ignite` with `None`; lava's call is inside `fire.rs`),
`plan.rs`, `shelf.rs` and the three container paths (the Shelf hook), `feast.rs` and `hosted_server/feast.rs`
(Feasted), `server_main.rs` and the hosting panel (`standing_deeds`), `hearth_ui.rs`, villager presentation, `save.rs`
(the lighter rows dropped at restore), tests.

- [x] Deed checks at the day mark (T §7.2), in its order: close older Gave days, count Built and Tended from the
      authorship table and the provenance map, counting only cells in the row's runtime seen set (filled in
      `note_author`, never saved, empty after every load) and the cells marked kept, then admit. Kept credit has one
      source (T §7.2, and the last column of T §7.5's table): `places::standing::note_cleared(world, cell, by)`,
      called
      just before an accepted hand edit at the local break and edit sites and in `apply_edit_world` (Mirror and
      Strict), and before a blast lit by a person of the place or that person's strike clears the cell, marks a
      still-qualifying cell in another player's seen set kept; it counts once at the next day mark and is then
      dropped. A member clearing it at the guest's request is accepted. The guest's own edit takes the cell out of the
      set. Pistons, falls, the Plan stamp and `worldedit::write_cell` call `places::standing::forget_cells` for the
      cells they vacate and fill, so movement and anything with no identified actor give no kept credit and no new
      eligibility. A transformation calls neither hook (T §7.2). The derived removal of a door's other half
      (`clear_door_pair`, and the local door break for both halves) calls `note_cleared` with the accepted actor.
      Feasted from a Feast's shares. "Lent a hand" is wired in S9.
- [x] Transformations (T §6.2; moved here from S3 by the early S2 review): `UseKind::transforms_in_place` (TapRubber,
      Till, Salt, GrowCrop); `apply_edit_world` is given the edit's use kind and judged verdict and skips
      `set_placed`, `record_author`, `note_cleared` and `note_author` for them only when the verdict is `Legal` or
      `Drift`; any other verdict keeps today's placed bit and author. The local arms already keep both.
- [x] The Shelf hook (T §7.2) after a committed op in Mirror, Strict and the local window: close an older day first,
      then apply the actual delta (`i32`, saturating); no-op and refused ops count nothing; a transfer by a guest with
      no row makes one.
- [x] Member rows and pending rows (T §11.2) filled, with the pending `last_name` written and refreshed as T §7.2
      says and carried into the member row; the first accepted paid placement or planting that could count towards
      Built or Tended makes the guest's row (no deed earned, `last_deed_lived_day` that day, the current sanitised
      name) through `places::standing::note_author` beside every `record_author` call that names its actor (the local
      placement and planting arms, `apply_edit_world`, the Plan stamp), passed the placement's free decision (`false`
      until S3, which passes its own); `standing_deeds` operator setting and
      hosting-panel control; the 3-lived-day rule for breaking a Hearth now covers every member.
- [x] `ItemAction::Hearth { cell, op: Welcome { token } }` in Mirror and Strict, routed, judged, replayed and answered
      as T §11.3 says (Welcome is a button in the Hearth window, not a key or a new bindable action);
      `places::standing::welcome` for local seats; both token variants validated as T §11.3 says; membership never
      predicted.
- [x] The Hearth view's roll (members alphabetically by the name shown, sanitised names, "a traveller" for a name
      never seen, cap 64; `joined_seq` and `next_seq` are reserved, read by nothing and never gate admission; the
      3-day rule reads `joined_lived_day` only)
      and guests (bodies with a standing key, local seats included; tokens, cap 16).
- [x] The guest rule [O] (T §7.5, J24), stated word for word: "Inside a place, in Survival, a guest may place blocks
      but may not break, harvest, blast or burn a block another player placed; people of the place may." Sites:
      network (`remote_authored_allows`), local sites and the Plan stamp; pistons and falls carry the author. A
      clarifying line follows it, and the sentence itself is unchanged: a detonating keg always consumes itself,
      including when a guest sets it off indirectly. Kept credit covers direct teardown by another player and
      member-lit destruction; Plan stamps and movement are excluded; help reused across different cells can earn a
      deed with nothing left standing, which is accepted as cooperation (T §7.2).
- [x] Hand lighting first (T §7.5, E14), verified unchanged after 0.2.41: the local keg and flame arms move out of
      `game_loop.rs`'s campfire branch (the branch at about line 15800; the keg arm at 15913 and the flammable-block
      arm at 15942 sit inside it), where they never run today, into arms of their own; `tool_uses::flint_lights`
      (`tool_uses.rs:49`) answers a keg and a flammable block; the flame is set on the struck block itself; a Mirror
      joiner's strike is `ItemAction::UseBlock` through the `send_light` path (`game_loop.rs:23483`), served by
      `HostedServer::serve_strike`, a new function that is proposed here and does not exist yet, at the top of
      `serve_block_use` (`hosted_server.rs:3527`; judged as a block use, the campfire lighting's believed-tool bound,
      refusal `NotHere`); no packet, wire field or note added. The selected hand is passed through `send_light`, the
      request's construction (`send_block_request` fixes `Hand::Main` today, at `game_loop.rs:23501` and `:23508`)
      and the dispatch to `serve_block_use` and `serve_strike` (the dispatch at `hosted_server.rs:2903` drops it
      today), and that hand's lighter is the one read, claimed and worn, in the local arms and in the authority
      alike. `UseKind::of_block` (`block_use.rs:48`) still names no keg, and `judge_block_use`
      (`hosted_server.rs:3777`) rejects a keg before its reach checks, so `serve_strike` does its own judging, as a
      block use is judged (alive, reach, `remote_may_touch`). The strike is reached by `Action::Use`, whatever it is
      bound to (no new bindable action). A door, trapdoor or fence gate keeps its own Use with a lighter in hand (T §7.5),
      locally and in `serve_strike`. A guest's strike on a keg
      another player placed is refused. A Strict seat's client sends no strike (`shot_goes_typed`), since a legacy
      `ItemAction` closes a Strict session; it gains no block use here (T §15). This is an explicit Mirror-and-local-only
      exception to the parity rule above: typed routing, validation against the tool the server holds and terminal
      replay of a strike stay deferred with Strict block uses.
- [x] Blasts and fire inside a place [O] (T §7.5, E2, E3): one predicate, `places::protect::spares(world, cell, by)`,
      asked per cell of that cell's Place when the blast or flame resolves. `World::places.lighters` written or
      cleared at every site that starts a fuse (the two strike sites write the striker's key, the chain arm the
      blast's lighter, the power edge and the fire event clear it), taken in `sim_machines::step` for each keg
      `tick_keg_fuses_bounded` returns (in cell order, every row taken before any of them goes off, and no keg of the
      batch primed again by the chain arm: T §7.5) and passed through `detonate_keg_core` to `resolve_blast`, cleared when its
      keg is removed (with the drop at every Places step and restore, when its keg no longer burns, as the
      fallback), saved in field 64's `lighters` (laid out in S1). After an interrupted save a same-cell replacement
      keg can inherit the last committed fuse and lighter, a named exception (T §11.2 "Interrupted saves", §15).
      `resolve_blast` chains the neighbouring kegs before it asks `spares`, leaves standing what `spares` with the
      lighter, and always consumes its centre keg; it awards blast kept credit only when its lighter is currently of
      the affected Place, so a centre keg consumed by a blast whose lighter is not (a guest's, or none) loses its
      eligibility without credit; `FireSystem::ignite` takes `by` (the striker's key, `None` for the dispenser, lava and lightning) and
      the spread step uses `None`; `validate_block_edit` refuses a joiner's `FIRE` edit over a cell `spares(.., None)`
      (`EditRefusal::Protected`, both modes). A guest's strike on a player-built block in a place is refused with
      nothing worn.
- [x] Villager greeting (new client presentation from `you_are_member`); toast and lit Hearth on joining.
- [x] Export empties founders, members, pending and lighters (already from S1; extend the test to rows S2 fills);
      handover turns seat keys into the source's npub, lighter keys included.
- [x] Guide page "Guests and people of a place" (it states the J24 sentence above word for word, and what a keg or
      a flame lit by hand does in a place); revise `who-built-it.md` and `explosives.md`; Spec 05's ignition line; the
      Tier 2 notes of T §12.

**Done when** these pass, all in `./check.sh` unless marked:
- Authority (`TestHost`): `two_deeds_make_a_guest_of_the_place_and_a_welcome_makes_it_one`,
  `replanting_earns_no_more_than_planting_once`, `giving_and_taking_back_at_a_shelf_earns_no_deed`,
  `a_shelf_gift_is_judged_for_its_own_day_after_an_empty_spell` (a guest gives 4, everyone leaves for three days, the
  guest comes back and takes 4 out before the next Places step: the gift counted for its own day, the withdrawal for
  today), `a_refused_shelf_op_counts_nothing`,
  `a_guest_who_left_is_admitted_at_the_day_mark_under_the_name_last_seen` (Built and Tended only: the guest builds
  16 paid blocks and plants 8 crops, then leaves before any day mark, with no Shelf transfer, Feast or Welcome to make
  a row; admitted under the name it had when it placed),
  `a_cell_that_came_back_under_a_guests_name_earns_no_deed` (Authority, with a world directory and a server save
  and load as the existing crash-authorship test uses. Three cases, each asserting no admission at the next day
  mark, none after a further whole save and reload, and no new right to break anything: a guest with Built only
  and 24 paid stone blocks, a member replaces eight with saplings, the chunks are written and the save is cut
  before `world.dat`; the same after the guest had earlier planted and pulled up eight crops; and a record that
  commits while the chunk holding the guest's replaced saplings failed to write),
  `unassessed_building_is_lost_by_a_restart_and_earned_deeds_are_not`,
  `blocks_that_stood_before_the_place_was_founded_earn_no_deed`,
  `the_first_member_after_an_export_is_no_founder`,
  `a_new_member_cannot_break_the_hearth_for_three_lived_days`,
  `a_members_hand_lit_keg_clears_their_own_wall_in_their_place` (and a wall in a neighbouring place they are not of
  stands), `a_guests_hand_lit_keg_clears_no_authored_block_and_is_used_up` (the guest's own keg; a strike on a keg a
  member placed is refused and wears nothing),
  `a_dispenser_lit_keg_clears_no_authored_block` (the dispenser's flame beside the keg lights it: no lighter),
  `a_keg_set_off_by_a_blast_inherits_its_lighter` (a member's hand-lit keg chains a second, which clears the wall; a
  keg lit by power chains one, which spares it; and a guest's chain consumes another guest's authored centre keg:
  the keg is used up, its author is awarded no kept credit and the cell leaves the seen set, whereas a member's chain
  through the same keg awards kept credit), `spread_fire_spares_authored_blocks_whoever_lit_the_first_flame`,
  `a_members_strike_burns_the_one_authored_block_it_was_set_on` (the planks beside it stand; a wooden fence gate
  struck with a lighter opens and nothing burns),
  `a_guests_strike_on_an_authored_block_is_refused_and_wears_nothing`,
  `a_hand_lit_fuse_keeps_its_lighter_across_a_save_and_restart` (saved mid-fuse, the server restarted, the lighter
  gone from the world: the wall still clears; a row whose keg was broken mid-fuse is cleared when it is broken),
  `a_keg_replaced_at_the_same_cell_after_a_save_cut_short_inherits_only_the_last_commits_fuse_and_lighter` (the
  keg broken and a new one placed before the chunks are written and the save is cut before `world.dat`: the
  replacement resumes the committed fuse with the committed lighter, and nothing more),
  `a_checkpoint_restore_keeps_a_burning_kegs_lighter`,
  `a_dispenser_aimed_at_authored_planks_lights_nothing_and_wears_nothing`,
  `fire_beside_only_authored_fuel_burns_out`, `a_piston_moves_an_authored_block_with_its_author`,
  `a_pending_row_is_dropped_after_thirty_lived_days`,
  `a_member_cannot_undo_a_guests_deed_by_breaking_it` (a guest builds 16 paid blocks and plants 8 crops; before the
  day mark a member breaks some and pulls up some: the deed still counts once at that day mark and the cells are
  then dropped; a cell the guest clears themselves does not count; after a save and load the kept marks are gone),
  `a_member_clearing_a_guests_build_at_their_request_still_counts` (by hand, and with a keg the member lit by hand),
  `machinery_a_guest_sets_off_earns_no_kept_credit` (the guest's own pistons push its 16 blocks and its saplings grow
  into trees before the day mark: no Built or Tended, and the cells the blocks land in earn nothing),
  `kegs_going_off_in_the_same_tick_each_keep_their_own_lighter` (a member's, a guest's and an unlit-by-hand keg due in
  one tick, in both cell orders, and a full batch holding one back with its row),
  `bone_meal_on_a_guests_crop_keeps_it_the_guests` (the planter and a member, locally and as Mirror joiners),
  `a_member_tearing_down_a_guests_door_keeps_both_halves_counting_mirror` and `_strict` (the real names), and the local seat's in `game_harness_a_seats_placement_and_break_feed_the_deed_hooks`.
- Joined (real `HostedServer` and `RemoteClient`, Mirror and Strict):
  `a_welcome_from_a_mirror_and_a_strict_member_lands_once`, `a_welcome_with_a_stale_token_is_refused`,
  `a_welcome_token_from_before_a_reconnect_is_refused`, `a_replayed_welcome_returns_the_same_result`,
  `a_guest_joiner_cannot_break_a_members_block_in_a_place`,
  `a_mirror_joiners_strike_is_served_with_its_key` (Mirror only: a member joiner's hand-lit keg clears its wall and
  its strike burns its planks; a guest joiner's strike on them is refused with nothing worn; a keyless joiner's keg
  spares them), `a_joiners_fire_edit_over_authored_planks_is_refused_and_undone` (a modified client's `FIRE` edit, a
  member joiner too),
  `a_mirror_joiner_strikes_with_a_lighter_in_the_off_hand` (both lighter types, flint and steel and the Firestarter,
  in the off-hand with a non-lighter main hand: the strike is sent, served, claimed and, for flint and steel, worn
  from the off-hand), `a_strict_seat_sends_no_strike_and_nothing_happens` (a Strict client test: no request, no
  prediction, no wear and no disconnect, whichever hand holds the lighter),
  `the_hearth_view_lists_members_alphabetically_and_present_guests_only`.
- Save: `an_exported_world_keeps_the_turn_and_drops_the_members` (every member, pending row and name gone from the
  decoded archive).
- Lent (the lend window): `a_host_seat_welcomes_a_second_local_seat_and_a_joiner_guest` (`AuthorKey::Local` keys, `GuestToken::Seat`),
  `a_lent_host_seat_strikes_with_a_lighter_in_the_off_hand` (both lighter types in the off-hand with a non-lighter
  main hand; also run for a local seat standalone).
- Input (the existing library-test gate where the binding table can be driven without a window, and otherwise
  `HeadlessGame`): `the_hand_strike_follows_use_rebound_to_a_key_and_to_a_side_mouse_button` and
  `the_hearth_and_the_strike_ignore_use_while_focus_or_a_modal_holds_the_input` (default, a keyboard key and a side
  mouse button: the Hearth opens and the lighter strikes with Use as bound, and neither fires while a text field,
  chat or a modal has focus; a binding conflict swaps within a context as built).
- Client (`HeadlessGame`, run locally, not in the gate): `game_harness_a_guest_seat_cannot_break_a_members_block`,
  `game_harness_a_seat_welcomes_another_seat_standalone_and_solo_hosted`,
  `game_harness_a_seat_lights_a_keg_and_a_plank_by_hand` (the lifted arms reached by Use, whatever it is bound to,
  standalone and `--solo-hosted`).
- `./check.sh` green.

### S3. Sawmill, Stone Mill, freedom from hauling

**Files:** `places/materials.rs`, `places/protect.rs` (`is_cell_keyed`, `plan_skips`), `block.rs`, `crafting.rs` (the two mill
recipes in `match_recipe_exact`), `crafting_catalogue.rs` (their cards), `power.rs`, `sim_machines.rs`,
`growth.rs`, `break_drops.rs`, `world.rs` (`free_cells`), `piston.rs`, `falling_blocks.rs`, `player_slot.rs`
(`take_placeable_for`, `take_block_for`), `inventory.rs` (the refill layer, `take_placeable_from_hotbar` and
`take_block_from_hotbar`), `game_loop.rs` (the local place and break arms, the local door arm), `strict_edits.rs`
(`GameState::take_for_placement`, `place_window`), `rubber.rs` (`apply_tap` refuses a free cell),
`joiner_inventory.rs`, `strict_doors.rs`, `window_ops.rs` (`PendingEdits` carries the claim),
`edit_queue.rs` (the claim beside each deferred edit), `action_wire.rs` (`free` on `Edit` and `DoorPlace`),
`hosted_server/strict_edit.rs`, `hosted_server/strict_door.rs`, `hosted_server.rs` (`process_one_edit`'s free-tap
refusal and separate `NotFree` check, `apply_edit_world`'s placed branch and the free bit it keeps through a
transformation, `finish_edit_world`'s machine record, the Mirror `DoorUpper` provenance), `protocol.rs` (`edit_free`),
`remote_client.rs` (`PairedEdit`, `set_input_edits`, `serialize_input_within_cap`), `worldedit.rs` (the machine
record), `places_reads.rs` (`count_reads` reads the machine records), `places/hooks.rs` (`cell_is_free` reads
`World::free_cells`), `test_harness.rs` (the `TestHost` place and break helpers), `plan.rs`, `plan_ui.rs`,
`hearth_ui.rs`, `test_integration/electricity.rs`; for the chunk records
(T §11.2): `chunk_record.rs` (new), `save.rs` (the first save, the ordinary save, the autosave, `load_chunk_dir`, the
machine reconciliation in `apply_world_save_state`), `server.rs` (`commit_world_files`), `world_archive.rs`,
`handover/manifest.rs`, `handover/checkpoint/pack.rs`, `handover/checkpoint/import.rs`,
`authority_checkpoint/manifest.rs`, `authority_checkpoint/record_set.rs`, `sim_digest.rs`, and the wire rename in
`chunk.rs`, `chunk_push.rs`, `chunk_intake.rs`, `chunk_verdict.rs`; tests.

- [x] `places/materials.rs`: the class lists as `class_of(block) -> Option<Material>` and the exhaustive registry test
      (Stone leaves out gravel, sand and glass; Iron is the iron-only list; never in a class: any block with a block
      entity, every Works block and the hopper). Wood is every species log block, a tapped rubber log, planks and the
      wooden variants of the seven species (the baseline above). `places::free_here(world, cell, block)` is
      `class_of`, then the built `places::boons::class_free_at` at the cell's column, and false in Creative or with
      pace 0.
- [x] Both recipes are shaped 3 x 3 (T §5.2, §5.3). The Sawmill's four planks (P S P / C I C / P S P) accept any
      species of planks, mixtures included, through the existing `match_recipe` wrapper (it tries the exact table, then
      reads species logs and planks as oak and accepts only an output that does not depend on species); the Stone
      Mill is C C C / I T I / C C C with a piston. Planks, wooden variants and fence posts are species-bearing outputs and keep exact
      matching. The recipe book and Fill from bag reuse `affordable_grid`, and the client and the authority choose the
      same window grid.
- [x] Blocks 382 and 383 with the machine checklist: registered in `block.rs` (layout revision, block-count pin),
      their recipes added to `match_recipe_exact` in `crafting.rs` with matching catalogue cards, not flammable,
      blast-proof and piston-immune everywhere through `places::protect::is_cell_keyed` (Hearth, `SAWMILL`,
      `STONE_MILL`; `is_place_block` stays the Hearth only for the Plan skip); both power registries, `block::is_power_block` and
      `power::device_kind_for_block`; `PowerDeviceKind` gains `Sawmill`, `StoneMill` (appended); the power device and
      the machine record (T §5.6, §11.2) made at every site T §5.6 lists (the local place and break arms, all of them; `finish_edit_world`, keyed on a
      kind change; the Plan stamp, which makes a power device for every power block it places, so first check whether
      a Plan-built power block gets a device some other way and add a test that it has one; `worldedit::write_cell`,
      dropping the old block's record and creating the new one's; the save restore, in the function that runs the
      Hearth sweep; the `TestHost` helpers; never `chunk_intake.rs`) and dropped with the device, plus the machine step's
      sweep of orphaned records; at every restore a record whose cell holds no Works block of its kind is dropped, and
      `capacity::count` counts only a record whose cell holds its kind (T §11.2, "Interrupted saves"); the cycle in
      `sim_machines::step` on every path, in every world whatever its pace, at 600 and 100 ticks, in loaded chunks
      only; output to a chest below, or through one hopper to the chest below it, staged whole into a clone and
      committed with the felling only if it all fits (T §5); felled and replanted cells through the machine phase's
      change list; `every_power_block_maps_to_a_device_kind` extended.
- [x] The Sawmill's felling rule (T §5.2: the same Place as the mill, none for none; any Plot for a mill with no
      author; `block::sapling_soil`; the grove bitmask at every beat) and the Stone Mill's natural-stone rule
      (T §5.3: `EditRefusal::NeedsNaturalStone`, the client preflight, `refuse_strict_edit`, and
      `places::protect::plan_skips` for a Plan, one test per path) on every placement path; sapling growth clears the
      placed bit, author and provenance on each cell it writes.
- [x] `places_reads::WorldReads::count_reads` reads the machine records (the working count per rung, the OR of the
      working Sawmills' groves) into the built `capacity::wood` and `capacity::stone` (built in S1; the grove `& 0x7f`
      and `CountReads`'s machine fields too), with the one "working" rule (`last_output_tick` `Some` and checked age
      below 24,000, T §5.6); rung order gate; asks 8 to 10. The BRIDGE `places/hooks.rs` `cell_is_free` reads
      `World::free_cells`.
- [x] Free provenance (`World::free_cells` in memory): set, cleared, kept by a transformation, carried and read as T
      §6.2 says; door halves share one bit (the local door arm, `serve_strict_door_place`, the Mirror `DoorUpper`
      half); dropped with its chunk (`retain_sections`, `remove_chunk`, `discard_column`).
- [x] Chunk records (T §11.2): `chunk_record::encode` and `decode` (8,192, 8,704 and 9,216 bytes; the 512-byte free
      section only when the chunk has a free cell; free bits kept only on placed cells), written in the chunk's own
      atomic write, at every writer, reader, binder and digest T §11.2 names; the wire codec renamed (`wire_bytes`,
      `from_wire_bytes`, `feed_wire_bytes`; same bytes) for the chunk push, the pushed-chunk intake and the column
      hashes only, and the lint `chunk_files_use_the_record_codec` with its file allowlist. The tests below reuse the
      test-only save cut S1 added.
- [x] Transformations (T §6.2; `UseKind::transforms_in_place`, `use_edits::keeps_author` and `apply_edit_world`'s
      verdict-gated skip were built in S2): a transformation keeps the cell's free bit too.
      A free rubber log yields nothing: `rubber::apply_tap` returns
      `false` on a free cell; `process_one_edit` refuses a joiner's `TapRubber` on a free cell before
      `apply_edit_world` and the settlement.
- [x] `places::class_free_at` (built in S1) is the one predicate under `places::free_here` and the `free` bits of
      `Boons`; `free_here` at every site of T §6.2, decided once before any taker is called and passed through
      reservation, prediction, execution and recovery: ordinary blocks, auto-refill (`take_placeable_for`,
      `take_block_for`, `GameState::take_for_placement` in `strict_edits.rs` and the refill layer), compound doors,
      the Mirror off-hand; the Strict main-hand rule kept. A free placement calls no taker.
- [x] Plan builds pay per cell (T §6.2): `places::paid_cells` in `start_build`, the material check and the
      preview; each cell decided when placed; cancel refunds only what is still locked. A Works cell of a Plan is
      placed only if its placement rule holds, with its device and record, before any material is taken (T §7.5).
- [x] The free claim and its one rule (T §11.3), carried with each edit: the client claim captured at prediction,
      kept in `PairedEdit` through trimming and holding back, written by `set_input_edits` to
      `InputPacket.edit_free`; `InputHand.edit_free` and the claim beside each `EditGroup` edit on the server; a
      length mismatch refuses the input's edits (the pack-flight branch clears `edit_free` too; every `InputPacket`
      literal gains the field); the claim for a break or use is `false`; `free` on `ActionIntent::Edit` and
      `ActionIntent::DoorPlace`, kept in the journal recipes; claimed paid is accepted as paid; claimed free where the
      cell is not free (a block outside every class included) is refused by a separate `NotFree` check made in
      `process_one_edit` before `validate_block_edit` (Mirror `EditRefusal::NotFree`, Strict stale refusal,
      `refuse_door` for a door). The client queue sites: `window_ops::PendingEdits`, a fifth `PairedEdit` member,
      `serialize_input_within_cap`'s byte, `edit_queue`'s pair and its memory-bound test. Protocol 103 to 104.
- [x] Works blocks get every Works row of T §7.5's table; the break rule of T §7.5.
- [x] Hearth window shows which classes are free (`PlaceView.free` bits are `Material::bit`: Wood 1, Stone 2,
      Iron 4); a hotbar toast once per seat per session, not saved, on the first free placement: "Wood is plentiful
      here: placing it uses none of yours." (Stone and Iron alike), in a file `copy_lint` scans.
- [x] `World::set_block` clears the free bit wherever it writes air or a fluid; `worldedit::write_cell` clears it on
      every cell it writes; `growth::advance_saplings` clears placed, author and free on each cell it writes;
      `break_drops::break_yield` takes the free bit as an input and every caller reads it before the cell is written
      (the local arms, the joiner yield in Mirror and Strict, blasts, fire), one test per authority where a `TestHost`
      seam exists (local, Mirror, Strict, blast). A mill filling a Shelf is nobody's Gave deed (`a_mill_filling_a_shelf_records_no_gave_deed`).
- [x] The free-Wood Blueprint Paper exemption for a copy (S6a decision 8, `places::copy_is_free`, through
      `class_free_at`) and its test. Built in S6a: `places/hooks.rs`, one test per term in
      `test_integration/plan_copy_price.rs` and the plan-named price tests in `test_integration/plan_copy.rs`.

**Done when** these pass, all in `./check.sh` unless marked:
- Recipes (pure and window): the Sawmill recipe for each plank species and for mixed planks, asserting the same output
  and count through `match_recipe`, `can_craft` (the catalogue's affordability) and window autofill, with the client
  and authority grids equal. The existing `birch_in_place_of_oak_never_silently_stops_a_recipe` sweep in
  `crafting_catalogue.rs` covers the new oak-based cards without change, and the mixed-species guard in the
  `crafting.rs` tests stays green.
- Pure: `every_block_is_classed_or_explicitly_left_out`,
  `paid_cells_counts_only_cells_whose_destination_is_not_free`, `a_mill_records_its_grove_at_each_beat_and_two_mills_over_one_wood_count_one_species`,
  `chunk_records_of_three_lengths_decode_and_any_other_is_damaged`, `chunk_files_use_the_record_codec`.
- Authority (`TestHost`): `a_free_block_takes_nothing_to_place_and_drops_nothing_when_broken` (each species of log
  and of planks), `a_free_block_drops_nothing_after_the_place_slips_or_its_hearth_goes`,
  `a_free_block_pushed_out_of_the_place_by_a_piston_still_drops_nothing`, `a_paid_block_drops_as_it_always_did` (for
  every species log: the block itself, and the plain rubber log from a tapped one),
  `free_provenance_survives_every_chunk_writer_and_reader` (a manual save, a first save, an autosave, the server's
  save, a Keep checkpoint and restore, an export and import, the web save, a handover pack and import),
  `an_interrupted_save_never_reads_a_free_block_as_paid` (free blocks placed, some broken and replaced by paid ones
  and the reverse, then a save cut after every possible number of chunk writes, before `world.dat`, in the manual
  save, the autosave and the server's save: every free block standing drops nothing, every paid one drops),
  `a_free_block_moved_across_a_chunk_border_survives_an_interrupted_save` (pushed by a piston from one chunk into
  the next; the fall carry has its own pure test on a forced bit, because no classed block falls; cut with only the first, then only the second chunk written: wherever it stands, once or
  twice, it drops nothing), `repeated_interrupted_autosaves_keep_free_provenance` (three autosaves cut at different
  points, then a whole one; loaded from the autosave and from the manual save),
  `an_interrupted_save_after_breaking_a_mill_drops_its_record_and_counts_nothing`,
  `a_mill_placed_since_the_last_commit_loads_with_a_fresh_record`,
  `a_plan_build_resumed_after_an_interrupted_save_pays_nothing_twice`,
  `a_plan_build_over_the_edge_pays_only_for_cells_outside`,
  `cancelling_a_plan_build_refunds_only_paid_cells`, `a_plan_build_whose_place_slips_skips_unpaid_cells`,
  `a_plan_built_stone_mill_over_placed_ground_is_skipped_at_no_cost`,
  `a_plan_built_mill_gets_its_device_and_record`,
  `a_plan_built_power_block_has_its_device`, `a_forced_free_bit_travels_with_a_falling_block` (pure, forced bit),
  `game_harness_a_stone_mill_needs_natural_stone_and_a_guest_cannot_break_a_mill` (local),
  `a_joiners_stone_mill_needs_natural_stone_under_it` (Mirror),
  `a_strict_stone_mill_needs_natural_stone_under_it` (Strict) and
  `a_plan_built_stone_mill_over_placed_ground_is_skipped_at_no_cost` (Plan), `fire_on_every_standalone_path_leaves_a_works_block_even_if_a_family_would_burn_it`,
  `a_free_rubber_log_gives_nothing_tapped_cooled_broken_or_after_a_restart` (a seat taps it: no Rubber; 24,000 ticks
  later still none; broken: nothing; saved and loaded: still free),
  `a_sawmill_never_fells_a_player_built_or_free_tree_or_reaches_into_a_plot`,
  `a_sawmill_fells_a_tree_grown_from_a_planted_sapling`, `a_mill_never_reaches_across_a_place_edge`,
  `a_sixty_four_log_tree_fills_four_stacks_or_is_left_standing` (run for each species; room for all 256 planks:
  felled; room in fragments that add up: felled; one plank short: nothing felled, nothing written),
  `a_mill_outputs_through_one_hopper_into_the_chest_below`, `a_mill_with_a_full_chest_idles`,
  `an_unpowered_mill_counts_nothing_in_the_worlds_first_minute`,
  `a_mill_counts_for_24000_ticks_after_its_last_output_whatever_the_clock_says`,
  `a_mill_in_a_pace_zero_world_works_and_keeps_its_timer_across_a_restart`,
  `a_mill_outside_every_place_works_and_counts_for_none`, `a_filled_over_mill_leaves_no_record`,
  `a_world_left_with_free_cells_and_a_mill_leaves_neither_in_the_next_world` (entered at the same coordinates),
  `an_old_save_with_power_devices_loads_with_the_new_kinds`, `free_blocks_earn_no_built_deed`,
  `a_guest_cannot_break_a_mill_and_a_member_of_three_days_can`, `a_mill_survives_a_guests_keg_and_a_piston`.
- Joined (real `HostedServer` and `RemoteClient`, Mirror and Strict):
  `the_joiner_shadow_and_the_client_agree_on_a_free_placement_in_mirror_and_in_strict` (identical inventories and
  digests), `a_free_claim_made_stale_by_a_slip_is_refused_in_mirror_and_in_strict` and
  `a_paid_claim_made_stale_by_a_rise_is_accepted_as_paid_in_mirror_and_in_strict` (each with `PlaceState` delayed
  and the edit in flight; both copies of the window end equal),
  `a_trimmed_edit_backlog_keeps_each_edits_free_claim` (Mirror: more edits than one packet carries, free and paid
  mixed; each lands as claimed), `an_edit_free_length_mismatch_refuses_the_inputs_edits`,
  `a_stale_free_door_is_refused_whole_in_mirror_and_in_strict`,
  `a_door_and_a_mirror_off_hand_placement_are_free_in_a_free_place` (both halves carry the bit),
  `a_mirror_joiners_tap_on_a_free_log_is_refused_and_undone` (the copy gets no Rubber; with a full inventory the
  believed unfit path spawns nothing), `a_joiners_tap_keeps_the_logs_author_and_natural_bit`,
  `a_tap_tag_on_air_lands_as_a_placed_block` (a use judged `Impossible` is not a transformation).
- Client (`HeadlessGame`, run locally, not in the gate): `game_harness_free_placement_with_auto_refill_standalone`.
- `./check.sh` green.

### S4. Freedom from fear

**Files:** `places/boons.rs` (`targetable_pos`; `safe_at` from S1, used as `Option<PlaceKey>`), `spawning.rs`,
`spawn_safety.rs` (`hearth_respawn_point`), `player_slot.rs` (`hearth_return`, `last_hearth_return_tick`),
`game_loop.rs` (standalone targets, the `HostileContacts` arm, `tick_mob_attacks`, the local death loop and respawn),
`server.rs` (`ServerPlayer.hearth_return`, `mob_targets`, `tick_player_hazards`, `respawn_player`), `raid.rs`,
`hosted_server/death.rs`, `world_exit.rs` (clearing the return on leaving), tests.

- [x] `places::boons::targetable_pos`; apply it to the standalone target lists (the brigand pre-pass and `mob_ai` in
      `game_loop.rs`) and to `GameServer::mob_targets` for local seats and joiners (T §6.3).
- [x] Spawn skip at every position `tick_mob_spawning` would use, pack members included; the raid rules; no contact
      damage on the three paths.
- [x] Safe death: the death sweep asks `safe_at` once and keeps the source Place; a safe death bypasses `death::bury`
      entirely on both paths (the local death loop and `handle_joiner_deaths`), so the bag and the off-hand are both
      kept, with no grave and nothing scattered; the cursor, crafting grid and armour keep their existing treatment;
      the joiner's replacement carries its current correction debt; grants settled once. Outside a safe place an
      ordinary death is unchanged from 0.2.41: `death::bury` puts the bag and the off-hand into a 37-slot grave
      (a joiner keeps a Plan wherever it is held, bag or off-hand), and the existing ordinary-death tests stay as
      they are.
- [x] The Hearth return (T §6.3): `hearth_return` stored at death and kept across the respawn delay;
      `spawn_safety::hearth_respawn_point` returning `Option<Vec3>` tried first, then the ordinary bed respawn on
      `None`, on the 200-tick anti-loop, or when the Place is gone; cleared at respawn, on leaving and on slot
      release. Both the local respawn and `GameServer::respawn_player`.

**Done when** these pass, all in `./check.sh` unless marked:
- Authority (`TestHost`): `no_hostile_spawns_or_chases_in_a_hamlet` (every hyena pack member's position checked),
  `a_hostile_already_chasing_loses_its_target_at_the_edge`, `day_wildlife_still_spawns_in_a_hamlet_and_only_hostiles_leave_bodies_alone`.
- Lent (the lend window): `a_lending_hosts_seat_is_not_chased_in_a_hamlet`.
- Raids (the `raid` functions on a `World`, as `test_integration/raids.rs` drives them; raids are scheduled by a
  standalone client and a lending host's client, not inside the lend window):
  `no_raid_is_rolled_for_a_safe_village`, `a_raid_warning_is_called_off_when_its_village_becomes_safe`.
- Joined (real `HostedServer` and `RemoteClient`, Mirror and Strict):
  `dying_in_a_hamlet_keeps_everything_and_makes_no_grave` (with Mirror correction debt owed and a terminal grant
  pending, and a non-Plan item in the off-hand that survives the death with no grave and no scattered items; then the
  server restarts and the joiner rejoins: the debt is still owed and the grant was settled once),
  `a_safe_death_returns_the_body_at_the_hearth_not_the_bed`,
  `a_death_deep_under_a_hamlet_returns_at_its_hearth_with_everything_and_refilled`,
  `the_hearth_chosen_at_death_is_kept_through_the_respawn_delay` (the body dies in a Hamlet, which slips below
  Hamlet before the joiner asks to respawn; it still comes back at that Hearth),
  `a_hearth_with_no_dry_standing_sends_the_body_to_its_bed` (`hearth_respawn_point` returns `None`),
  `dying_again_within_200_ticks_of_a_hearth_return_sends_the_body_to_its_bed`,
  `a_joiner_is_not_hit_by_a_hostile_in_a_hamlet`.
- Client (`HeadlessGame`, run locally, not in the gate): `game_harness_a_standalone_seat_is_not_chased_in_a_hamlet`,
  `game_harness_a_standalone_safe_death_keeps_the_inventory` (with a non-Plan item in the off-hand: it survives, and
  no grave and no scattered item appear), `game_harness_a_hamlet_death_keeps_the_window_in_both_routings` and
  `game_harness_joined_map_marks_only_a_confirmed_grave`.
- Ordinary death and the keep-inventory path, kept as covered today and not weakened
  (`test_integration/death_window.rs`):
  `a_joiners_off_hand_item_goes_into_the_grave_and_the_armour_stays`,
  `a_keep_inventory_world_keeps_a_joiners_off_hand` and
  `with_no_safe_grave_cell_the_off_hand_item_scatters_with_the_rest` and the hosted-server control
  `oc_death_replace_clears_both_copies_debt`. Run `game_harness_offhand_f_swaps_the_hands_and_death_buries_the_off_hand`
  and `game_harness_one_death_makes_one_grave_in_both_routings` locally with HeadlessGame.
- Add outside controls for joined protection tests after disarming spawn protection. Cover prey flight,
  hostile wildlife, the 200-tick strike window, an incoming shark hit, raid refund and smoke, and clearing
  the Hearth return on world entry and slot reuse. [D] (S4 spec check, 2026-11-18)
- Run the combined `./check.sh` on the local merge after this step.

**This is the first build for a tester.** Before it is released (the Gates constraint above): the Android script
and an on-device check of the Hearth window and Welcome, and the split-screen check of two seats with different
standing. Write the test sheet with concrete numbers from the code: sizes, counts, waits.

### S5. Bloomery and the Village stage
- [ ] Block 384, fuel from the chest on top, the Stone Mill within 16 blocks, `capacity::iron`, the Iron class becoming free.
- [ ] The asks as Site Board rows the authority ticks itself, a hand tick on them refused (T §4.7); until this
      slice the asks show only in the Hearth window.

**Detailed against the code on 2026-11-23** (baseline: S4 at `7722a8cc`; block ids to 383, save footer 75 at layout
revision 11, protocol 104). Two independent plan reviews shaped this text. A draft of this slice was started before
this detail existed; it is kept only where it agrees with what follows, and its hand-fuelling code is removed.

**Decisions taken for S5** (the owner delegated the recipe; the others are the default this plan picks, each
changeable before the build):

1. **Recipe.** Six `COBBLESTONE` blocks (top and bottom rows), `CopperIngot`, `FURNACE`, `CopperIngot` in the
   middle row, giving one `BLOOMERY`. No brick blocks are added. Cobblestone, not `STONE`: mining stone drops
   cobblestone, the Stone Mill puts out cobblestone, and nothing in Survival turns it back into stone, so a
   `STONE` recipe could not be crafted in a fresh world.
2. **Fuel comes from the chest on top, never from a hand.** The Bloomery draws one fuel item at a time from the
   chest directly above it. Nobody fuels it by clicking it, on any seat. This replaces "fuel in its slot" (T §5.4).
   Reason: a hand-fuelled machine needs a new joined inventory request, and review showed that securing its payment
   in Mirror, its replay rule, its Strict route and its client claim would be a large new surface for one block. A
   chest is already shared, authority-held state: local seats and joiners in both inventory modes fill it through
   the container window as built. S5 adds no item request and no new believed-items path. A Sawmill standing on
   that chest fills it with planks (four to a felled log, 240 burn ticks each), so the two machines chain.
   Three existing limits pass through and are written into T §15, not fixed here. (a) In Mirror a chest deposit
   the server's copy cannot cover is believed within the existing allowance (64, then 4 a second; a Creative seat's
   deposits skip the bucket), so a modified client can turn that much believed fuel into iron; Strict has no such
   allowance. (b) A Strict seat that clicks a chest slot after the machine changed it and before that change
   reached the seat is disconnected: the server finds the click's starting contents differ, commits nothing for
   it (the action's fate is `ActionFate::NormalisedAcceptedNoop`) and closes the session (the reason is
   `StrictTeardown::Unconfirmed`). Only the slots the click changes are compared, so a click on another slot of
   the same chest still succeeds. This is S4's shared-container rule,
   already pinned by a test, and already true of a Stone Mill's chest and of two players in one chest. A fuel
   chest of leaves changes once a second, so it will be met in play. S5 inherits it and pins the outcome;
   keeping the seat connected is shared-container recovery work for the multiplayer lane, raised with the owner
   at the S5 merge. (c) In a `--no-lend` world (Mirror only; Strict is refused there) the
   host's client runs the machines on its own copy while a joiner's chest clicks land in the server's copy, which
   the next mirror pass overwrites: a joiner's fuel can leave its bag and never burn, and an ingot a joiner took
   can reappear in the chest. That flag is a one-release escape hatch and S5 does not add conservation to it.
3. **Fuel values.** A fuel is any item with `furnace::fuel_value(..).is_some()`. An ingot takes 400 burn ticks:
   twenty leaves (20 ticks each) make one, ten planks (240 each) make six, two logs (600 each) make three, and one
   coal (4,800) makes twelve. There is no charcoal item and S5 adds none; T §5.4 drops "charcoal counts" and
   "smoky".
4. **Nothing is spent that makes nothing.** A Bloomery draws fuel, burns and advances its timer only on a step when
   it is powered, fed, and its destination has room for one iron ingot. Otherwise the chest, the burn time and the
   timer all hold. This is an exception to the general cycle rule in T §5, written there.
5. **The feed** is a Stone Mill block standing (`works::holds_its_kind`) in a column that is present
   (`is_column_present_at` at the mill, since `get_block` reads through to evicted chunks), with every axis distance
   at most 16 and the squared distance at most 256. It need not be powered or working. "Standing" means the block with its Works record, which is what
   `holds_its_kind` reads; in a `--no-lend` world a Stone Mill placed by a joiner has its record only in the
   server's copy, so a host-built Bloomery beside it is unfed while the host lacks that record (a reopen makes it, and so does a
   host-side Plan stamp that settles on that exact mill, T §5.6) (another face of
   that mode's existing split, pinned in the `--no-lend` test and written into T §15).
6. **The fuel chest.** The cell directly above must hold a chest **block** of any tier except the Commons Shelf
   (taking from a Shelf would read as looting), with its `ChestData` (an unopened chest has none and so holds no
   fuel). The stored entity alone is not enough: a cut save can leave stocked `ChestData` under another block.
   The first slot in index order that holds at least one unit of a fuel is used (a restored slot can hold a
   stack of count 0, which is no fuel); other items are left alone. No hopper is read as a
   fuel source; a hopper fills the chest by the existing hopper rule (it skips a chest that has no `ChestData`
   yet). A unit is taken only when the Bloomery's own cell holds a `Bloomery` power device to keep its burn time
   in. That device keeps only the burn time of the unit now burning, so it is never a store: a break or an operator write loses at most that one unit and spills nothing. A blast
   does not touch it: the Bloomery is blast-proof like every Works block, and its burn time survives. The burn time lives in the power device
   (field 41), an exception to T §11.2's rule that machine state lives in field 64, written there.
7. **No lit block or other new visual in S5.** The Bloomery keeps one block id. Its hover line is fixed text
   ("Fuel goes in the chest above. Ingots come out below. Needs a Stone Mill within 16 blocks."; no chest tier is named, since the engine has a tier called Iron Chest; the exact rule is decision 6). A local seat also gets the existing
   powered reading. A joined seat gets the fixed text only: it runs no power sweep and has no Works records, so
   it cannot say reliably whether the machine is powered or fed, and says neither.
8. **A closed ask** is one shown at the previous recount whose own condition (`land::ask_holds`) is false on the new
   recount. It stays ticked until the next recount, whenever that comes, is never saved (so T §11.1's promise that a
   restored world gives the same later asks holds for the asks and for progression, and is qualified there for
   these ticks, which are for the session only), and is empty for a new
   Place, after a save is reopened, and when a Removed, Hearth-founded Place is revived (`Placement::Restore`). A village Place that stood
   throughout keeps its ticks when a Hearth is attached to it again (`Placement::Village`). Falling out of the top three is not
   closing.
9. **Strict seats** read the ask rows (they ride packet 80). Editing a board's player jobs from a Strict seat is not
   built at the baseline (the request is untyped, and an untyped request closes a Strict session), and S5 does not
   build it. S5 makes the board read-only for a Strict seat: its add, tick and remove controls are drawn disabled
   and no `Op` leaves the window; the lines "Anyone can tick one off" and, on a full board, "Take a job off to add
   another" are not shown there; and on every seat the
   empty-board line shows only when the board has no jobs, no asks and no closed asks. This is a second recorded
   exception to the plan's joiner rule (Mirror and Strict agree), beside S2's hand strike.

**Files:** `block.rs`, `power.rs`, `power_ui.rs`, `crafting.rs`, `crafting_catalogue.rs`,
`commands/builtins/give_names.rs`, `protocol.rs` (the version and its notes only), `game_loop.rs` (the board draw
call and the power hover call site, which must tell a joined seat from a local one), `places/{works,mill,step,land,state,hearth,protect}.rs`, `places_reads.rs`, `places_wire.rs`,
`site_board_ui.rs`, `site_board_client.rs`, `save_format.rs`, the footer pins in `save.rs` and the tests that name 75, tests, and the docs
listed at the end. Reverted from the draft: `block_use.rs`, `hands.rs`, `hosted_server.rs`, the Bloomery arm in
`game_loop.rs` and the widened `power::try_load_generator_fuel`. Not touched: `places/saved.rs` (kind 2 already
loads), `hearth_wire.rs`, `places_client.rs`, `site_board.rs`, `chunk_intake.rs`, `authority_checkpoint/`,
`action_wire.rs`, `strict_requests.rs`, and the non-test code under `hosted_server/` (its test files are
edited where they list the keyed machines, such as the Strict fire-refusal list in `c3d_places_tests.rs`).

- [ ] **Registry and recipe.** Block 384 `BLOOMERY` (`genesis:bloomery`, hardness 2.0, pickaxe), a power block and
      consumer, never an active source. `PowerDeviceKind::Bloomery` appended as bincode tag 17.
      `device_kind_for_block`, `is_power_block`, the give name `bloomery`, the hover line. The shaped recipe in
      `crafting::match_recipe_exact` and its catalogue card under Stations; the catalogue size pin moves 357 to 358.
      Every explicit block list that names the Sawmill and Stone Mill gains the Bloomery (`piston.rs` keyed list,
      `places/materials.rs` test lists, the Strict fire-refusal list in `hosted_server/c3d_places_tests.rs`); 384 is in no free class and `left_out(384)` is `"works"`. The Bloomery has
      no hand-fuelling action and no use of its own on any seat or in either inventory mode: a right-click on it is
      whatever that click is on any solid block, so an item that is not placeable (coal) does nothing and a
      placeable block (a chest, planks) is placed against the face. That is how the fuel chest goes on top.
- [ ] **Save version.** `SAVE_LAYOUT_REVISION` 11 to 12, so the footer is 76 with `WORLD_SAVE_FIELD_COUNT` still 64;
      add the row `(76, &[64])` and its doc table line; move every pin that names 75 (`save_format.rs`, `save.rs`,
      `test_integration/{feast,places_save,clock_save,power}.rs`, Spec 02, the repository `CLAUDE.md` numbers line).
      A footer-75 save still loads; a footer-77 save is refused as newer. Nothing new is saved: the burn time left
      is `fuel_ticks_remaining` in the device's existing `fuel: Option<FurnaceData>` (its item slots stay empty),
      the production timer is `Machine.timer`, and `SavedMachine.kind` is 2. `closed_asks` is not saved.
- [ ] **Works record.** `works::BLOOMERY_KIND = 2` in `kind_of_block`, `block_of_kind`, `period_of` (a named
      constant `BLOOMERY_PERIOD = 400`) and the `restore` scan list; `protect::is_cell_keyed` reads
      `works::is_works_block`. No per-site edit: every make, drop and reconcile route already goes through
      `follow_block`, `ensure_device_and_record`, `sweep` and `restore` by kind. A same-kind replace keeps the
      device (burn time) and the record (timer and stamp).
- [ ] **The machine step** (`places/mill.rs::tick`, every `MACHINE_BEAT` = 4 ticks, on all three executions through
      `sim_machines::step`). For a Bloomery, in order: its column present; `power::is_block_powered`; fed
      (decision 5); destination has room for one `IronIngot` (the chest directly below, or the chest below one hopper directly
      below; the cell is the one `mill::destination` names, which is S4's rule and refuses a chest block whose cell
      holds some other entity; room is then read from the live chest with `hopper::dest_slot`, without copying
      it, and a destination with no chest data yet has room). If any fails, nothing changes: no fuel is taken, the burn time of a unit
      already burning does not fall, and the timer holds. Otherwise,
      up to four times: if the burn time is 0, take one unit of the first fuel in the chest directly above and set
      the burn time to its value, or stop if there is none (decision 6: a live chest block that is not a Shelf,
      and a `Bloomery` device at the machine's own cell, both checked before the unit is taken); then burn one tick
      and add one to the timer. The chest is read from the world on that step and never from a copy held across
      steps. A chest that gave a unit is written back once (`insert_chest`), which is what open views of it
      follow. On the step the timer reaches 400, and only then, `stage` and commit the ingot, stamp `last_output_tick`, and
      keep the remainder (`timer - 400`, 0 to 3). `works::restore` clamps a Bloomery record's saved timer to at
      most 399, so that bound holds for any save; the mills' timers are restored as they are. The remainder rule is the Bloomery's only: the Sawmill and Stone Mill keep S4's
      reset to 0, because a saved mill timer may be off the 4-tick stride and must behave as it did.
      `furnace::tick_burner` is not used. Every fuel value at the baseline is a multiple of 20, so in play the
      remainder is always 0; the rule is there so that a restored off-stride state loses nothing.
- [ ] **Counting.** `places_reads::count_reads` counts `bloomeries` (working, in the footprint, holding its kind);
      `land::ASK_IN_BUILD[11]` true. `capacity::iron` is already `3 * min(n, 3)`.
- [ ] **Asks on the Place view (protocol 105).** `Place.closed_asks: u16` (bit N = ask id N; decision 8), set in
      `step_place` before `asks` is overwritten, and cleared on `Placement::Restore` in `places/hearth.rs` (not on `Placement::Village`).
      `PlaceView` appends `asks: [u8; 3]` and `closed_asks: u16`: 29 bincode bytes, pinned. `PlaceSent::plan`
      already sends on any view difference at the next beat, so an ask-only change needs no new rule.
      `PROTOCOL_VERSION` 105 with its own doc entry; the stale "23 bincode bytes" comment is corrected. This is the
      slice's only wire change; `ItemAction` is unchanged.
- [ ] **Site Board rows.** `draw_site_board_ui(ctx, pidx, board, asks, closed)`: above the jobs, one disabled
      unticked row per current ask and one disabled ticked row per closed bit, worded by `hearth_ui::ask_words`.
      The caller reads the Place standing at the **board's** column, as the Hearth window reads its asks
      (`places/standing.rs`): `RemotePlaces::live_at_column` when joined, and for a local seat
      `world.places.place_at_column(..).filter(|p| !p.removed())`, since a Removed Place keeps its footprint for
      three lived days and packet 80 already leaves it out. It does not go through `standing_view_at` or
      `boons::live_place_at`, which answer `None` in Creative and at pace 0: a frozen Place still shows its stored
      asks and ticks, on the board as at the Hearth. The rows are not in `board.tasks`: the eight job slots, the
      op indices, `surge_if_due` and the board's saved data are untouched, and no op can name a row. The function takes a read-only flag, set for a joined Strict seat (decision 9). Three current asks, three closed
      asks and eight jobs can show at once (three Life asks closing as three Food asks appear), fourteen rows, so the rows, the jobs and the "Add a job" picker (twelve buttons when open, at seven jobs or fewer) all sit in
      a scrolling body bounded to the seat, with Done always reachable below it. The draw call is passed the
      seat's viewport, as the Hearth window's is.
- [ ] **Plan tables.** The slice table's S5 row reads "block 384, protocol 105" and "review"; the allocation table
      keeps `Bloomery` under `PowerDeviceKind` and adds protocol 105 to S5.
- [ ] **Docs, at the end, from verified behaviour.** T §5.4 (the paragraph stays "Proposed (S5)" until the gate is
      green, then becomes "As built (S5)"), T §5's cycle paragraph (decision 4), §4.7, §5.6, §11.2 and §11.3, §15
      (no lit visual; the burning unit is lost on a break; the Mirror believed-deposit and `--no-lend` limits of
      decision 2, in those words; decision 2(b) as a player would meet it: in the stricter inventory mode, moving
      items in a chest slot at the moment a machine changes that slot can disconnect the seat, the move does not
      happen, and the machine keeps the one item it took; a Bloomery placed under another player's chest burns its fuel; a Strict seat's Site Board is read-only; in a `--no-lend` world a joiner sees no ask rows on a board in a Place
      the host founded this session); §11.2 (the burn time in field 41; a same-kind replace after a cut save can inherit
      burn time with the old timer and stamp);
      Spec 02 (block 384, footer 76), Spec 04 (protocol 105, `PlaceView`), Spec 05 §16; §11.1 (the closed-ask ticks are session-only); every statement that Iron
      stays Short or that asks 11 and 12 wait; the player guide; the tester sheet with numbers from the code
      (6 cobblestone, 2 copper ingots, 1 furnace; fuel in an ordinary chest above, of any size, never a Commons Shelf; a chest or a Commons Shelf below collects
      the ingots; a Stone Mill within 16 blocks; 400 ticks
      = 20 seconds an ingot; 20 leaves for one, ten planks for six, one coal for twelve; 24,000 ticks; and what
      the tests observed, each with its tide stated: a played Steady Hamlet at a need of 7 or 8 took three
      Bloomeries, a played Sprint Hamlet at a need of 4 took two, and at Saga the need can stand above the
      three-machine cap of 9, so Iron cannot rise there until the need eases).

**Done when** these pass, all in `./check.sh` unless marked. Tests marked **local GPU** are `#[ignore]`d
`HeadlessGame` tests: a real click or a real window goes through `GameState`, which only that harness drives (for
a joined seat, `joined_window_client_mode` connects a `HeadlessGame` to a real server in Mirror or Strict). They live in `test_game_harness/tests/places.rs` and each name below gets the `game_harness_` prefix there, so
the plan's GPU command (`cargo test --lib -- --ignored game_harness`) selects every one. They are run locally, one
build at a time, and their results are reported at the merge; S5 is not done without them. Each new rule also gets one mutation that its named
test kills, logged.
- Registry and crafting: `the_bloomery_is_block_384_and_power_kind_17`,
  `six_cobblestone_two_copper_ingots_and_a_furnace_make_one_bloomery` (the shaped matcher; five cobblestone, six
  `STONE`, raw copper, a missing furnace and the furnace off-centre make nothing),
  `a_survival_player_crafts_a_bloomery_from_what_a_stone_mill_and_a_pickaxe_give` (the six cobblestone come from
  mining stone and from a Stone Mill's chest, never from a grant), `the_bloomery_card_fills_the_grid_and_crafts_exactly`
  (catalogue autofill, then the crafting window takes exactly 6, 2 and 1 and gives 1),
  `the_catalogue_has_358_cards`, `a_right_click_with_coal_on_a_bloomery_takes_and_sends_nothing` (the other hand empty; **local GPU**: a local seat, and a joined `HeadlessGame` in Mirror and in Strict;
  nothing leaves, the session stays, the bag is unchanged),
  `a_chest_and_planks_place_against_a_bloomery_as_on_any_block` (the same three seats, **local GPU**),
  `an_off_hand_chest_goes_onto_a_bloomery_while_the_main_hand_holds_coal` (**local GPU**; aimed at the top face:
  a local seat and a Mirror seat place the chest and keep the coal, so the Bloomery is not in
  `hands::block_takes_held_item`; a Strict seat keeps both and the cell stays empty, by its main-hand rule),
  `a_local_bloomery_hover_shows_power_and_never_the_mill` (all four of powered or not, mill or not: only the
  powered part changes), `a_local_seats_bloomery_label_changes_when_its_power_is_switched` (**local GPU**: the
  rendered label is read before and after the lever is thrown), `a_joined_bloomery_hover_is_the_fixed_text_while_a_cable_powers_it` (**local GPU**: a joined `HeadlessGame`
  aims at the Bloomery and the rendered label is read;
  the authority is producing iron; no powered or unpowered wording appears).
- Save: `a_world_written_now_is_footer_76_and_a_footer_75_save_still_loads`,
  `a_footer_77_save_is_refused_as_newer`, `a_bloomery_device_and_record_keep_their_saved_values` (kind tag 17,
  record kind 2, burn time, timer, stamp),
  `a_restored_mill_timer_off_the_stride_resets_as_it_did_in_s4` (a Sawmill saved at timer 7 crosses 600 and reads
  0, not a remainder), `a_footer_75_sawmill_saved_at_599_reopens_at_599_and_resets_on_its_next_step` (the
  Bloomery's clamp to 399 touches no other kind).
- Works record (`test_integration/works_mill.rs`, Bloomery versions of the S3 cases, each through the real route):
  `a_joiner_placed_bloomery_gets_its_device_and_record_and_a_broken_one_leaves_neither` (an accepted Mirror and
  Strict edit), `a_player_placed_bloomery_gets_its_device_and_record_and_each_local_break_leaves_neither`
  (**local GPU**: placed by player input, then checked at once, before any machine sweep, after a Survival break
  and after a Creative break, which are separate branches), `a_same_kind_replace_keeps_a_bloomerys_burn_time_and_progress`,
  `a_plan_built_bloomery_gets_its_device_and_record`,
  `an_operator_write_over_a_bloomery_drops_its_record_and_device`,
  `the_restore_makes_a_fresh_record_for_a_bloomery_without_one_and_drops_one_without_its_block`,
  `an_interrupted_save_that_leaves_a_bloomery_over_a_mills_device_loads_a_bloomery`,
  `a_broken_bloomery_spills_nothing_and_leaves_both_chests_as_they_were`,
  `a_bloomery_survives_a_guests_keg_and_a_piston` (unpowered, with a partly burnt unit: its exact burn time, timer
  and device are unchanged after the blast).
- Machine step (`TestHost`, real ticks, the timer never seeded):
  `twenty_leaves_make_exactly_one_ingot_at_tick_four_hundred` (the output tick asserted, and no second ingot;
  `stage` is called zero times through tick 396 and exactly once at tick 400, by a test-only counter),
  `a_bloomery_works_at_pace_zero_and_through_a_switch_to_creative` (the 20-leaf cycle in a pace-zero world, and
  with the world switched to Creative mid-burn: the first ingot's tick and the fuel taken are as in Survival,
  while the Place's state stays frozen),
  `a_part_made_ingot_waits_through_a_gap_in_the_fuel` (one leaf, then nothing through tick 40 with power, feed
  and room kept: the timer holds at 20; the other 19 leaves then bring the first ingot at tick 420),
  `a_wooden_slab_buys_120_ticks_and_a_stick_40` (the fuel table is the furnace's, not a list of its own),
  `one_coal_makes_twelve_ingots_and_ten_planks_six`,
  `a_unit_already_burning_burns_out_after_the_fuel_chest_is_removed` (one coal; the chest above is broken after
  the first draw; power, feed and room kept: the twelfth ingot comes at tick 4,800 and there is no thirteenth), `an_unpowered_bloomery_takes_no_fuel_and_holds_its_timer`,
  `a_bloomery_with_no_mill_in_reach_takes_no_fuel_and_holds_its_timer`,
  `a_mill_sixteen_blocks_straight_up_feeds_and_one_on_a_diagonal_outside_the_sphere_does_not` (also 17 on one axis),
  `a_mill_at_offset_12_0_10_feeds` (squared distance 244, inside the sphere; a sum-of-axes rule would refuse it),
  `a_mill_in_an_evicted_column_feeds_nothing_until_it_is_loaded_again` (a persisted neighbouring column is
  evicted; the test first shows `get_block` still reads the mill there; burning stops, then resumes on reload),
  `a_removed_mill_feeds_nothing`,
  `a_bloomery_in_an_evicted_column_does_nothing_until_it_is_loaded_again` (the lever and the feed mill stay in a
  neighbouring live column; the stocked Bloomery's column is evicted part-way through a burn: both chests, the
  burn time, the timer and the stamp hold; on reload the ingot comes on the exact tick the remaining burn
  allows),
  `a_bloomery_with_a_full_or_missing_iron_chest_takes_no_fuel_and_stamps_nothing` (then room is made and the ingot comes after the remaining ticks),
  `a_bloomery_tops_up_a_stack_of_63_ingots_in_a_chest_with_no_empty_slot` (every slot occupied; the stack reads 64
  on the expected tick with one stamp, and then burn time and timer hold), `a_blocked_or_idle_bloomery_never_copies_its_iron_chest` (a full chest and a machine with no fuel: `stage` is not called on those steps; the room check itself must
  borrow the live chest and never clone it, which a counter on `stage` cannot see, so that one line is assigned
  to the independent review of the finished diff, and to a mutation that inserts `.cloned()` there if the
  builder can make a test see it), `a_bloomery_outputs_into_an_unopened_chest_and_through_one_hopper`,
  `a_bloomery_fills_an_unopened_commons_shelf_below_it` (a stocked ordinary chest above; one ingot and its stamp
  at tick 400: the Shelf is refused as a fuel source only, never as a destination),
  `a_bloomery_takes_the_first_fuel_slot_and_leaves_other_items` (a chest of stone, then leaves, then coal),
  `a_restored_stack_of_zero_coal_buys_nothing` (zero coal in slot 0 and one leaf in slot 1 buy exactly 20 ticks),
  `a_bloomery_draws_fuel_from_the_last_slot_of_every_chest_tier` (each of `ChestTier::ALL` but the Shelf, fuel
  in its last slot only),
  `a_bloomery_never_takes_fuel_from_a_commons_shelf_or_a_hopper`,
  `a_sawmill_on_the_fuel_chest_feeds_planks_that_burn_240_ticks_each` (in two phases. First, with no Stone Mill near: the Sawmill stocks the chest above a powered Bloomery that has
  room below, and the planks stay and the timer stays 0, so a Sawmill is fuel and never ore. Then an unpowered
  Stone Mill is added in reach: the chest holds the species' planks and one plank advances the timer by exactly
  240), `a_hopper_fills_an_opened_fuel_chest_and_skips_an_unopened_one`.
- Restored states that whole fuel items cannot reach (the record and device are set directly, then real ticks):
  `a_bloomery_at_timer_398_with_four_burn_ticks_puts_out_one_ingot_and_keeps_timer_2` (a reset would read 0; no
  fuel is drawn), `a_bloomery_with_two_burn_ticks_and_an_empty_chest_adds_two_and_stops` (crediting the whole
  stride would add 4), `a_bloomery_record_saved_at_timer_800_restores_at_399_and_puts_out_one_ingot`,
  `a_bloomery_draws_its_next_unit_in_the_middle_of_a_step` (timer 398, two burn ticks left
  and one leaf in the chest: after one step there is one ingot, timer 2, 18 burn ticks left and an empty fuel
  slot; drawing only at the start of a step would leave timer 0 and the leaf).
- A burning unit while blocked (a last leaf partly burnt, the fuel chest empty):
  `a_part_burnt_unit_does_not_burn_down_while_the_bloomery_is_unpowered_unfed_or_has_no_room` (each of the three
  in turn for several steps: burn time, timer and stamp unchanged; then unblocked, and the ingot comes on the exact tick the remaining burn allows),
  `a_bloomery_with_fuel_burning_powers_nothing` (the outside source is switched off with a unit partly burnt: a
  lamp that could only be lit through the Bloomery stays dark, and the burn time holds).
- A cut save on the output side: `a_stale_sign_under_a_chest_block_below_a_bloomery_is_no_destination` (the block
  below is a chest but its cell still holds an old sign; powered, fed, fuel above: the sign, the fuel stack, the
  burn time, the timer and the stamp all hold; the unopened-chest test is the positive control).
- Cut saves at the fuel draw, each with real fuel present:
  `stocked_chest_data_under_a_block_that_is_not_a_chest_gives_no_fuel`,
  `a_commons_shelf_block_over_stocked_wood_chest_data_gives_no_fuel` (the live block decides, not the saved tier:
  with power, feed and room, the leaf stays and burn time and timer stay 0),
  `a_bloomery_cell_holding_another_entity_takes_no_fuel_though_it_reads_powered`.
- Three executions, each observed its own way: `a_bloomery_cycle_runs_through_the_client_in_both_routings` (`HeadlessGame` with `both_routings()`, standalone
  and `--solo-hosted`: the first ingot's tick and the fuel taken are asserted on each; run locally, not in the
  gate), `a_dedicated_bloomery_cycle_puts_out_one_ingot_at_its_tick`
  (`TestHost`), `a_lent_hosts_bloomery_cycle_runs_once_a_step_and_two_joiners_each_watching_a_chest_see_it` (a seat has one
  open container, so one joiner opens the fuel chest and a second the iron chest before the cycle; each receives
  its slot update from the server's push, read from the client and not from the host world; the
  `SimSystem::Machines` tally shows one owner and one phase a step; the first output tick is asserted, so a
  doubled phase fails).
- Restore (`places_save.rs` pattern, uninterrupted run against restored run):
  `a_bloomery_restored_one_step_before_output_puts_out_one_ingot_as_the_uninterrupted_run_does` (an ordinary
  reopen and an `authority_checkpoint` restore; fuel chest contents, burn time, timer, world tick, iron chest count
  and `last_output_tick` compared through the next output; never two ingots, never none).
- Joiners and the fuel chest (real `HostedServer` and `RemoteClient`, dedicated and lent):
  `a_joiner_fills_the_fuel_chest_in_mirror_and_in_strict_and_the_bloomery_burns_it` (through the container window
  as built; client bag, server copy and chest agree afterwards; a deposit the server's copy covers leaves the
  believed bucket untouched), `a_refused_deposit_changes_neither_the_chest_nor_the_burn_time`,
  `the_bloomery_draws_only_what_is_in_the_chest` (after every case, units committed to the chest equal units
  burnt, plus units left, plus units players took back),
  `a_mirror_click_made_before_the_machines_slot_update_arrives_settles_exactly` (a deposit onto the stack being
  drawn from, and a take of it; the stale click is rerun against the live chest and the prediction corrected;
  bag, chest and burn time asserted after settlement),
  `a_strict_click_made_before_the_machines_slot_update_arrives_closes_the_session_and_commits_nothing` (the
  inherited limit of decision 2(b), pinned as S4's in-flight deposit test pins it: the terminal row is
  `ActionFate::NormalisedAcceptedNoop` and the reject reason is `StrictTeardown::Unconfirmed`, both asserted; the
  joiner is a verified one with items in its bag; the server's copy of the bag is unchanged, the chest lost
  exactly the one unit the machine drew, and the seat rejoins with that saved bag),
  `a_strict_click_on_another_slot_of_the_fuel_chest_succeeds_while_the_update_is_in_flight`,
  `a_local_seat_with_the_fuel_chest_open_loses_no_click_and_writes_back_no_stale_chest` (**local GPU**, as S4's
  local Shelf test drives the window: the chest window stays open across a machine draw, the remaining fuel is
  taken out through the window, and the bag, the live chest and the burning unit are asserted after the next
  frame),
  `a_no_lend_mirror_joiners_fuel_and_ingots_follow_the_known_limit` (pinned across the next mirror pass: host chest, joiner bag and iron chest, named as a known limit; a host-built Bloomery beside a joiner-placed Stone Mill is unfed until a reopen, with no Plan stamp
  intervening; and, after the host has recounted and its own board shows a named current ask, a Mirror joiner
  that holds the board's column has been sent no Place view for it, because packet 80 reads the server's copy of
  the Place table).
- Counting and the Village (`TestHost`, the real step and recount, no rung shortcut; an alive Place at the Steady
  pace that became a Hamlet by play, so Food, Wood and Stone took at least 126,000 active ticks and Iron's
  effective need has eased below 9; the test asserts the need it measures at the recount, which must be 7 or 8;
  the lower rungs and every output stamp are kept supported through the rise):
  `three_working_bloomeries_turn_a_played_hamlet_into_a_village` (two working Bloomeries give capacity 6, below
  the need, and ask 11 shows; the third gives 9 and closes it; Iron reaches Plentiful and the stage is Village),
  `a_played_sprint_hamlet_at_need_4_asks_for_a_bloomery_with_one_and_not_with_two` (the need measured at the
  recount is asserted to be 4; one working Bloomery gives 3 and ask 11 shows, two give 6 and it is gone, and bit 11 of `closed_asks` stays
  clear because fewer than three still work; in the Steady test the third Bloomery sets bit 11), `a_seeded_hamlet_at_need_9_needs_all_three_bloomeries` (the boundary, with the Place's lived
  ticks set directly and said so), `a_fourth_bloomery_adds_no_capacity`,
  `a_bloomery_fed_across_a_place_edge_counts_for_its_own_place_only` (a powered Bloomery just inside Place A, an unpowered Stone Mill that has never produced just inside Place B and within reach, with the natural stone
  under it mined away before the first machine step, since the feed needs the mill standing and nothing of what
  the mill itself needs to work: one ingot at tick 400; after
  both Places recount, Iron capacity is 3 in A and 0 in B),
  `a_bloomery_counts_at_age_23999_and_not_at_24000_and_never_before_its_first_ingot` (read through
  `WorldReads::count_reads` at those two ticks, as S4's mill test does: a recount runs on a 20-tick step and a
  stamp on a 4-tick step, so a real recount never sees age 23,999),
  `a_places_recount_drops_a_bloomery_24000_ticks_after_its_last_ingot` (run twice, once with the Bloomery's column evicted after the output and a player keeping the Place active
  from another column: an evicted machine's last ingot still counts for its 24,000 ticks; a real recount is
  arranged on the output tick itself; the Place is kept active and production is stopped
  without placing or breaking a Works block, which would force a recount; capacity is 3 at the recount before
  expiry, and at expiry `counted_tick == last_output_tick + 24_000` with capacity 0),
  `iron_is_free_inside_the_village_and_costs_one_outside` (`IRON_BLOCK`, `IRON_BARS` and track; the free block
  drops nothing), `a_joiner_places_free_iron_in_mirror_and_in_strict` (the cell holds the block with its free bit;
  the count held is the same before and after on both copies; then, with the same stone-tier pickaxe in each
  mode, the free block and a paid `IRON_BLOCK` outside the Place are both broken: both cells are air and only the
  paid break gives the block),
  `a_village_that_goes_quiet_charges_for_iron_while_iron_is_still_plentiful` (continued from the played Village:
  Life falls, the test asserts the Place is quiet and Iron still Plentiful, then an `IRON_BLOCK` placed there
  costs one and its free bit is clear).
- Asks: `an_ask_pushed_out_of_the_top_three_is_not_closed`, `a_closed_ask_is_ticked_until_the_next_recount`,
  `closed_asks_are_empty_after_a_reopen_a_new_incarnation_and_a_hearth_put_back`,
  `a_save_taken_between_recounts_restores_the_same_asks_without_the_ticks_and_matches_again_at_the_next_recount`
  (an ordinary reopen and an `authority_checkpoint` restore; the S4 restore-equivalence harness compares every
  `Place` field except `closed_asks`),
  `a_place_view_destructures_exhaustively_and_is_29_bytes`,
  `an_ask_only_change_reaches_a_joiner_on_the_next_beat_and_so_does_its_expiry`,
  `a_first_snapshot_between_recounts_carries_the_closed_asks`,
  `a_delayed_place_view_after_interest_loss_or_a_refounding_is_ignored`,
  `a_board_in_a_hearthless_village_shows_its_places_asks_to_a_joiner`,
  `two_boards_in_one_place_show_the_same_rows`,
  `a_board_keeps_its_asks_and_ticks_when_the_world_is_switched_to_creative` (between recounts, with one current
  ask and one closed tick showing; a local seat and a joined seat; the Hearth window shows the same asks),
  `a_board_in_a_pace_zero_world_shows_a_standing_places_saved_ask`,
  `a_board_shows_no_rows_while_its_place_is_removed` (local and joined, before the Hearth is put back),
  `a_village_keeps_its_closed_tick_when_its_hearth_is_taken_and_replaced_between_recounts`,
  `a_click_on_an_ask_row_makes_no_op_and_a_job_below_it_toggles_at_its_own_index` (a full board of eight jobs under three current and three closed ask rows, on a 320 by 180 point seat:
  scroll to the eighth job, toggle it, close with Done; `HeadlessGame`, run locally),
  `the_site_board_with_fourteen_rows_fits_the_smallest_seat` (a measured-layout test in the gate, as the Hearth's),
  `the_open_job_picker_on_a_board_of_seven_jobs_fits_the_smallest_seat` (measured, in the gate) and
  `a_job_added_from_the_open_picker_on_the_smallest_seat` (320 by 180 points, seven jobs and six ask rows: open
  the picker, choose its last job, see the eighth job, close with Done; `HeadlessGame`, run locally),
  `a_mirror_joiners_click_on_a_job_below_the_ask_rows_toggles_it_on_the_authority` (**local GPU**: the real board window of a `HeadlessGame` joined in Mirror, not a hand-built request: the authority toggles that job at its own index and the
  updated block view comes back; so the read-only flag is Strict's alone),
  `a_strict_seats_board_is_read_only_and_its_session_stays` (**local GPU**: the real board window of a `HeadlessGame` joined in Strict, standing across a Place edge
  from the board: the rows are the board's Place's, every job control is disabled,
  nothing is sent; with asks and no player jobs it shows the asks, not the empty-board line, and not "Anyone can
  tick one off"; with eight jobs it does not show "Take a job off to add another"),
  `a_board_left_open_follows_an_ask_through_two_recounts` (**local GPU**, joined: the same board window stays
  open with its jobs unchanged, and one ask reads unticked, then ticked, then gone, without reopening),
  `a_closing_ask_gives_no_board_surge`,
  `ordinary_board_jobs_still_reach_a_joiner_as_the_block_view`.
- Lints and the rest: `copy_lint`, `tick_determinism`, `protocol` (105: both assertion tests in `protocol.rs` and the four others that pin 104, in `pack_wire.rs`,
  `quest_wire_tests.rs`, `test_integration/feast.rs` and `test_integration/handshake.rs`, each keeping its
  packet-tag and payload assertions), `trials_lint`,
  clippy `-D warnings`, the wasm32 library check.
- An independent review of the finished diff (protocol and save are in it), fixed until clean.
- `./check.sh` green on the local merge.

### S6. Open Plans: the world keeps a built thing's Plan and a local seat may take a copy (S6a); then everything on the wire (S6b)

The evidence files and review files this section names (`s6-evidence.md`, `s6-evidence-2.md`, `s6-evidence-3.md`,
`reviews/…`) are the build's working notes and are not in the repository.

**Status (2026-12-04): S6a is BUILT (`tier3-s6`); S6b-1, a joined seat's copy, is BUILT on branch `tier3-s6b1` (see "S6b-1 as built" before the S6b sketch); S6b-2 is not built.** What S6a did, and where the code differs
from the text below, is in "As built (S6a)" after the S6a tests. The text below is the plan as reviewed
(2026-11-23, revision 33, REVIEWED); where the two differ, "As built (S6a)" wins.

**Plan status (as reviewed): detailed against the code on 2026-11-23, revision 33, REVIEWED.** Thirty-two rounds of
independent review (`reviews/s6-plan-review-1.md` to `-32.md`). No blocker since round 11; from round 23 no major
finding that was not an existing limitation of the engine, each of which is recorded in decision 13. Rounds 24 to
32 each added one to four test fixtures and nothing else; round 32's two are in this revision. The loop was
stopped there by decision (2026-11-24), as the S5 build was started at the same point of its own review. The
independent review of the finished diff, which the slice requires, is where anything left will show.
Code baseline: journey-spec at `7722a8cc` (S4). S5 is being built beside it and takes protocol 105, layout
revision 12 and save footer 76; S6a takes the next save numbers at merge time (65 fields, footer 77, if nothing
else lands first) and **no protocol number: S6a changes nothing on the wire**. Evidence with `file:line`:
`s6-evidence.md` (0, A to K), `s6-evidence-2.md` (Q1 to Q12), `s6-evidence-3.md` (R1 to R10). This text replaces
the S6 outline in the build plan and corrects B §2; the corrections are listed at the end.

**Why the outline could not be built as written:** a built Architect Plaque holds no body and no marker, only a
chain of content hashes, and two different bodies can share its key (a master and its licence copy);
`complete_build` drops the body; a joiner is told nothing of a player-built plaque; the server can grant a Plan
only by the Creative give's private marker grant; nothing starts a joiner's build.

**Where the split falls, and why it moved (review rounds 1 to 6).** Six rounds showed that a *joined* copy needs
one thing the engine does not have: an exchange that takes an item and grants another as a single step, applied
alike by the client and the authority in both inventory modes, and safe across a disconnect, a death and a save
taken between its two halves. A joiner's auto-build needs the same thing for many materials. Building it twice,
or building a weaker one first, is the wrong order. So:
- **S6a (this plan, full detail):** the world keeps a washed copy of the Plan behind every plaque it installs, in
  world state, and a **local seat** (standalone, a host's own seats, split-screen, the web build) may take a copy.
  The licence is no longer shown. No wire change.
- **S6b (sketch at the end; its own evidence pass and review before any code):** the exchange carrier, a joined
  seat's copy, joiner uploads, a joiner's auto-build. The joined-copy design reached in revisions 1 to 6 and its
  six reviews are kept (`reviews/s6-plan-v6.md`, `reviews/s6-plan-review-1.md` to `-6.md`) as S6b's starting point.
Each merges on its own and the game is whole after each. A plaque is made only on the authority's own machine
today (a local seat's build, an NPC commission, a village; part 3 R9), and building never consumes the Plan item.

---

#### S6a decisions

1. **What is kept is a washed copy.** `plan_wash::washed(&PlanData) -> PlanData` returns the same design with no
   text a player typed: `name` becomes two words drawn from the design hash; every chain link keeps its `plan_hash`
   and gets `plan_name` = two words drawn from that hash, `author_npub` empty, `license` default, `captured_at` 0;
   an empty chain gets one self link whose `plan_hash` is the original's `content_hash`; no link is added, removed
   or reordered otherwise, so every ancestor's hash survives; `author_npub` empty; `authored_in` stays `"creative"`
   when it is exactly that and is `"survival"` otherwise (the two strings the engine writes; the windows print an
   origin from it); `license` default; `is_master` false; `develop_state` Developed; `version`, the sizes, `kind`
   and `cells` (in stored order) unchanged; `marker` `None`. So `plan_builds::build_key(washed) ==
   build_key(original)` and a build from a copy counts for the same design and for each ancestor. The washed body
   has its own marker (`plan::marker`); the original's layout and private marker are untouched (B10). `washed` is
   idempotent and `plan_wash::is_washed(b)` is `washed(b) == *b`. The design hash is B §3.2's
   (`SHA-256("AxeNStax/plan-design/v1" || version || width || depth || height || cells)`), built here and reused by
   S11. **As built (F1a):** `plan_wash::design_hash`; `version`, `width`, `depth` and `height` one byte each, then
   each cell in stored order as five bytes, `rx`, `ry`, `rz` and the block id as a little-endian `u16`, with no
   length prefix (every record is the same width, so two different shapes cannot give the same bytes); pinned by
   `the_design_hash_of_a_fixed_plan_is_this_digest`, whose digest was computed outside the engine. The two words come from the Feast lists through a new `feast::two_words(a: u8, b: u8)` (the lists stay
   private).
   **Why washed, when S6a sends nothing:** the keep is saved, exported, forked and handed over, and S6b will send
   it; a Plan's title is free text, and a copy would carry it to another player outside the comms level. B §3.5
   gives the same reason for Plan files.
   **A copy is never a Master**: it can be built from as often as its holder likes, and it cannot be listed for
   sale as a Master (`vendor.rs:435`) nor be the parent of a Save As (`plan.rs:1254`), exactly as a vendor's Licence
   copy cannot. The Save As rule is rechecked where the parent is used, not only where it is found: today the
   capture dialog remembers the inventory slot of the Master it matched, and a seat can change what is in that
   slot before Confirm (`plan.rs:1254` and the capture driver), so a Licence copy, or now a plaque copy, put there
   would be taken as the parent; S6a rechecks `is_master` when the parent is resolved for display and at commit, and draws the "derived from"
   checkbox only while the parent still resolves (today it is drawn from the cached match with a fallback label).
   **What S6a does not take on:** the vendor has a gap of its own for every non-Master Plan, old as its two
   modes: a Plan put in a vendor in Licence mode stays listed when the owner switches the vendor to Master mode,
   and is then sold under "Buy (Master)" with `is_master` still false (`vendor.rs`, `change_mode`,
   `try_buy_plan`). A plaque copy is one more non-Master Plan that can sit in that slot, as a vendor's Licence
   copy can today. Vendors are the optional trading layer, which the owner has put at the lowest priority; S6a
   does not change vendor code and records the gap (decision 13) for whoever next works on vendors. Spec 06 keeps Master and Licence scarcity an owner call, so S6a changes neither; whether a copied
   Plan should be a Save As parent is put to the owner.
   **A shipped Plan** (bundled or built-in) has one more awarded form, `plan_wash::award_shipped(P)`: `P` with
   `is_master` false and nothing else changed, so it keeps the name we gave it and is no Master; the shipped
   assets and what villages generate from them are untouched. It is used where the engine itself installs a
   shipped Plan's plaque (a village) and by the migration of decision 6, never for a player's build: a player who
   builds the gifted Starter Hut gets `washed`, two-word name and all, like any other build. An **award** is a
   washed body or one of the awarded shipped forms (a fixed set of markers, built once); `plan_wash::is_award`
   says which. **The keep takes in awards only and gives out awards only**: what is bound is an award by
   construction (decision 3), and what a copy hands a player is checked to be one when it is taken (decision 2).
   That is the whole promise. A saved world is its owner's file: a save edited by hand can hold anything in any
   field, and a typed Plan title already travels inside a world today, in every chest that holds a Plan and in
   every build under way (B §1 item 2: text a player typed is theirs and travels with the world). S6a makes no new
   promise about bytes at rest, in a fork, an import or a handover, and so needs no check at each of those doors;
   one exists at export, where an identity must not leave (below).
   **Sound and keepable.** `plan_wash::is_sound(b, registry)`: width, depth and height 1 to 32, at least one
   cell, every cell inside the sizes, every block id known to the registry and none of them Air, `marker` `None`;
   repeated positions are allowed (two shipped Plans have them and stamp in order). A body is **keepable** when it
   is sound, is an award, and its store encoding is at most 1 MiB (the largest capture is about 175 KB, part 3 R8;
   each generation of Save As adds 72 bytes). One bound, used at admission, at binding, on load and at export.
2. **The world keeps the bodies, in world state, deflated.** `World::plan_keep: PlanKeep { bodies:
   BTreeMap<[u8; 32], Box<[u8]>>, plaques: BTreeMap<(i32, i32, i32), PlaquePlan { marker: [u8; 32], generated:
   bool }> }`: each kept body by its own marker as the **deflated store encoding** (`flate2`, already a dependency
   on every target), one per distinct marker, and for each plaque cell the marker of the body its build used.
   Bodies stay deflated in memory and are inflated (under the 1 MiB bound, with the whole stream consumed) and
   decoded only when one is used, so what a world holds in memory for its keep is what it saves, at most the
   budget of decision 5; nothing decodes every body at once. Saved as **`WorldSave` field 65, `plan_keep`**
   (`Option<SavedPlanKeep>`, `#[serde(default)]`, appended last; its whole layout is this slice's):
   `SavedPlanKeep { bodies: Vec<SavedKeptPlan { marker, body: <one byte blob> }>, plaques: Vec<SavedPlaquePlan {
   x, y, z, marker, generated }> }`, both sorted, the blob read through serde's byte-buffer path, not as a
   sequence (handover's bounded decoder charges 128 bytes and more for every sequence element,
   `handover/checkpoint/bounded_decode.rs:310`). It names no player, so export, Stash, handover, fork and the
   checkpoint carry it, and it is committed with `world.dat` in one write. The later slices' reserved field
   numbers each move up by one (blimps 66, works 67, `plan_makers` 68, `plan_marks` 69, gates 70): bincode is
   positional, so a field's number is its merge position. `generated` restores the cell's `procgen_plaque_sources`
   flag on load, which nothing saves today.
   **`None` and `Some`.** `plan_keep: None` in a save means "this world's old plaques have not been migrated yet"
   (decision 6); a world that S6a has restored **awake** always saves `Some`, empty or not; a world opened asleep (below) saves
   back exactly what it loaded, `None` included, so its migration still waits. The meaning is carried by
   the value, not by the footer or by whether the field's bytes are present, because export and raw re-export
   repack a `WorldSave` they did not restore under the current footer (`native_world_io.rs:53`,
   `world_archive.rs:152, 230`): an old save exported before its first S6a save still says `None` and is migrated
   by whoever opens it.
   **Whose world keeps.** `PlanKeep` has a role, fixed when a world is entered, from the session kind
   (`local_routing.rs`). `Keeps`, the default: standalone, `--solo-hosted`, a lending host, a dedicated server
   (with or without `--no-lend`: it has one world). `Off`: a joined client's world; `bind` does nothing and both
   maps stay empty (a seed-matched joiner generates village columns itself, `chunk_stream.rs:575`). `Asleep`: both
   worlds of a **two-world host**, the `--no-lend` host and its owning server (`mirrors_host_plots()`,
   `hosted_server.rs:1725`); a standalone session in a process that merely carries the flag keeps as usual.
   Asleep means the keep is carried and nothing else: what the save held is restored and saved back byte for
   byte; nothing is bound, nothing is retired (decision 4's rule and sweep do not run, so plaque rows also behave
   exactly as they do today), admission is not asked, and no copy is taken (the window says so). A two-world
   host's worlds exchange bare block ids (`hosted_server.rs:7489`, `game_loop.rs:23011`), which cannot carry an
   installation, and the host replays its own edits over its own finished work; every rule tried on top of that,
   over five review rounds, bound the wrong Plan or erased the right one or its lineage. The flag is a
   one-release escape hatch (BRIDGE), so S6a stands the keep down there rather than build a second mechanism for
   it, and records what that costs (decision 13).
   **Validation.** On load, structure only, with no body decoded: a binding whose body is missing is removed and a
   body no binding names is removed. **Every inflation is a bounded read**: the inflater is read
   through `save::read_bounded` (`save.rs:3290`), which takes at most the limit and one byte more, so a blob that
   would expand past its bound is refused without the expansion ever being held; a reader that inflates
   everything and measures afterwards is wrong even though it answers the same. **When a body is used** (a
   copy), it must inflate within 1 MiB with nothing
   after its stream, decode **with no bytes left over inside the inflated payload either** (the Plan store's own
   decoder rejects trailing bytes, `plan_store.rs:27`), hash to its marker and be keepable (sound, an award); one that fails is dropped with
   its bindings and the copy answers "not kept". So a body spoiled by hand never reaches a player as a Plan.
   **At the export funnel** (`world_archive::pack_world_for_export`, which also re-exports an archive's `WorldSave`
   without the world being opened, `world_archive.rs:152`): export's author refusal reads the keep first and keeps its message: each
   blob is inflated under the store's own 16 MiB bound (`MAX_PRIVATE_BODY_BYTES`), not the 1 MiB keepable bound,
   and decoded **without** the marker check, and `plan_authors.rs` scans the result (not `_`); so an award just
   inside 1 MiB that had an author written into it, which takes it past 1 MiB and changes its hash, is still read
   and still refuses the export. A blob that does not inflate within 16 MiB or does not decode is not a Plan and
   names no one; it is removed by the next step and the export goes on. That is the whole of B's refusal here:
   a decodable kept body that names an author; then every
   kept body is checked as at use and **written again from its decoded form**, and one that fails is removed with
   its bindings. `None` stays `None`. So an identity cannot leave in field 65, and no byte of a blob that the
   checks did not read is repacked.
3. **A body is bound where its plaque is installed.** In `plan::complete_build`, at the one place that inserts the
   plaque's data (`plan.rs:2234`), the cell's binding is **set to the new build's**: `washed(&data.plan)` when that
   body is keepable, and **no binding** when it is not. Either way whatever was bound at that cell before is gone
   (a plaque written over a plaque fires no `set_block` transition, so the installer must do it). **A bind
   always writes the bytes it has just made** under that marker, over whatever was stored there: load leaves
   blobs undecoded, so the stored bytes at a marker may be damaged, and "already present, keep it" would bind a
   good new build to them and throw the good bytes away. It does not depend on whether the build was counted
   (`stands`). The binding is keyed by **the cell the plaque is actually written to**: completion searches up to
   eight cells for it, a chest at the usual cell moves it up one, and a chest at the build's ceiling leaves it
   nowhere to go (`plan.rs:2181-2229`); no plaque, no binding, and no body left unreferenced. The row, the binding and the cell's `procgen_plaque_sources` flag change together there (the flag
   is cleared: the plaque is now a player's). A body that is not keepable is not bound, and its plaque answers
   "not kept" on every path, before and after a reopen: in practice the legacy anchor whose Plan has no cells,
   which T §6.2 lets complete with its row and its count (`plan.rs:2164`). Village generation does the mirror image
   where it installs its own plaque (`village_gen.rs:478`): its row, the generated flag, and a binding to
   `award_shipped` of that bundled Plan, replacing whatever was bound. Both callers of `complete_build` get this
   unchanged, on every execution, with nothing to drain. In an `Off` keep there is nothing to set; in an `Asleep` keep the installer does not touch the keep at all.
4. **A binding never outlives its plaque block, on either side of a save cut.** Two rules. (a) In
   `World::set_block`, written in the Site Board's form (`world.rs:2792`) but placed where the Hearth's cleanup is
   (`world.rs:2759`), **outside** the `if edit` guard that the Site Board's sits inside: world generation writes
   with `edit` false, and a generated block that replaces a plaque must retire it too:
   `(was == ARCHITECT_PLAQUE) != (block == ARCHITECT_PLAQUE)` removes the cell's binding, its `architect_plaques`
   row and its generated flag. So a plaque that goes takes them with it (rows are never removed today, part 3 R2),
   and a plaque block that arrives at a cell starts with none: `complete_build` and village generation write the
   block first and the row and binding after, and a hand-placed Mason's Mark has neither. Both rules run only in a keep whose role is `Keeps`. There every block write passes `set_block`, a joiner's
   edits included (the authority applies them to the one world), so there is no replay to guard against. (b) A sweep,
   `plan_keep::sweep(world)`, in `works::sweep`'s place and manner (each machine step, loaded cells only): a
   binding or row whose **loaded** cell does not hold `ARCHITECT_PLAQUE` is dropped; an unloaded cell is left
   alone. It walks the lineage rows (`architect_plaques`) as well as the bindings: a row can stand with no
   binding (a custom plaque broken before S6a leaves one, and the Village Bell lists houses from the rows,
   `village_bell_ui.rs:231`). The sweep repairs a cut save: an existing world writes changed chunks before it replaces `world.dat`
   (`save.rs:2283`), so after a cut the chunks can show a broken plaque while `world.dat` still holds its row and
   binding. A body with no binding left is dropped. A same-cell replacement (plaque to plaque) fires neither rule
   and is handled by decision 3's explicit replace. **What this does not repair** (decision 13): a cut save in
   which the plaque was also replaced at the same cell since the last whole save; nothing in a chunk says which
   installation its block is. T §11.2 records the same limit for machines and kegs, and it is the limit every
   cell-keyed table in `world.dat` shares across a cut. The outcomes are pinned by a test so a later fix changes
   them on purpose.
5. **The keep has a budget, applied where a build begins.** `world.dat` has a ceiling already: a dedicated server
   reads it whole under 64 MiB before it will open the world (`gameplay_attachment.rs:389`,
   `gameplay_preparation.rs:22`, `WORLD_DATA_BYTES`), and handover packs under the same figure. B2 has no "unless
   the world is full", so the limit is never applied where a plaque is installed. Instead:
   - **Admission.** A new build may start only if `plan_keep::would_fit(world, ecs, &plan)`: the washed body is
     keepable, and **either it adds nothing** (its marker is already under way, or is already kept in bytes no shorter than
     the engine's own encoding of it) **or** the
     deflated bytes of every kept body, plus those of every build under way whose body is not yet kept (every
     construction anchor in the world, **whether or not its columns are loaded** (the machine step leaves an
     anchor alone until its columns are present, `sim_machines.rs:348`; admission must not use that filter), and
     every commission between Confirm and the Builder's arrival, which lives
     on the villager in the ECS, `builder.rs:362`; each distinct marker once), plus this one, come to at most
     **12 MiB**. It is computed when asked, from the anchors and commissions themselves, **each counted by the
     marker of its washed body** (an anchor and a commission hold the original Plan, and a Master and its vendor
     Licence have different private markers but wash to one award: they are one design and one charge), with each
     award's deflated size cached by that marker for the session; there is no reservation table to leak. **The one sum, used on every ask:** over each distinct marker that is kept or under way (the candidate
     included), a marker under way counts the greater of its stored length and the length of **the engine's own
     encoding** of its award, which is what its bind will write (decision 3); a marker that is only kept counts
     its stored length. A build under way whose washed body is **not keepable** will bind nothing (decision 3:
     the legacy zero-cell anchor) and counts nothing. Nor does a commissioned anchor that nothing can finish: an
     anchor with a builder credit is built only by its Builder (`sim_machines.rs:317` skips it), and a save does
     not carry Builders or their commissions, so after a reopen such an anchor stands for ever (an existing gap
     in commission recovery, which S6a does not change); it counts as under way only while a live commission
     holds it. A commission counts from Confirm until its build completes, and not while its Builder walks home
     afterwards (the villager still holds the Plan then, `Returning`, but nothing more will be bound). So a rebuild of a design stored in shorter bytes (another compressor wrote them) holds
     the difference from the moment it starts, against every later start as well as its own, and finishing
     builds cannot take the keep past what was admitted. It is asked by the two callers
     that hold both the world and the ECS, before anything is taken: `choose_auto_build` before
     `start_quoted_build` (`game_loop.rs:4603`), and the commission's Confirm (`confirm_commission_site`, before the
     material lock at `builder.rs:378` and the fee, `game_loop.rs:19737`; not at `builder.rs:730`, where the Builder
     arrives after both). `plan::start_build` itself does not ask (it has no ECS); S6b's joiner build must ask
     through the same function. A refusal for want of
     room is `BuildStartError::KeepFull` (and the commission's equivalent refusal at Confirm): "This world is keeping as many different designs as it can. Room comes back when a design has no plaque and
     no build left." (a build under way holds its design's room and its plaque goes on holding it, so finishing a
     build frees nothing; cancelling the only build of a design, or breaking its last plaque when none is under
     way, does) A design that is not keepable by itself, whatever
     the room (its history has passed 1 MiB), has its own refusal, `BuildStartError::DesignTooLong`: "This design's
     history is too long to keep, so it cannot be built." A design already kept or already under way costs nothing
     and starts. A design that is **not sound** (in practice a legacy Plan with no cells, carried in a bag; no
     capture makes one) is not refused at all: it starts as it did before S6a, counts nothing towards the share and
     binds nothing (decision 3). `DesignTooLong` is only for a sound award whose encoding passes 1 MiB.
   - **Binding never refuses.** Whatever was admitted, and whatever was already committed before admission
     existed (an anchor in a save from before S6a), is bound when its plaque is installed if it is keepable.
     Village awards always bind: 21 shipped Plans of a few kilobytes each. So the keep can pass its share by what
     was committed before S6a, by village awards, and by a build that was started while the keep was asleep
     (decision 2: admission is not asked there) and is resumed awake; and by nothing a player starts in a keeping
     session. A resumed build counts against the share from the moment it is loaded, as any build under way does.
   - **The whole file: an existing limit, recorded, not changed here.** The 12 MiB is the keep's share, not a
     promise about the file. A dedicated server, and a session hosting other machines, will not open a
     `world.dat` over 64 MiB, and nothing stops any writer producing one today: any table can grow past it. S6a's
     keep adds at most its share and its binding rows to that file. Copies themselves add more, the way any Plan
     a seat carries does: a Plan in a local seat's bag is saved whole and uncompressed (and seat 0's bag is
     written twice, in the legacy inventory and in `players[0]`), so a bag filled with copies of one very large
     design can by itself take the file past the bound while the keep holds one body. That is the existing cost
     of carried Plans, made easier to reach by a copy button; it is named in the known-debt entry as one of its
     triggers. S6a adds no new way to cross the line unnoticed that the other 64 fields do not already have. Revisions 6 to 11 tried to add a guard at the writers; review
     showed that a correct one must know the encoded size **before** a save deletes or writes a single chunk or
     stages a sidecar (`save.rs:2594, 2295`, `server.rs:4166`), on five writers (the dedicated one, the native
     folder writer, the selected-player snapshot, the periodic autosave `save.rs:5192`, the first save
     `save.rs:2081`). That is a rework of the save pipeline's order, for every table, and belongs in its own
     hardening change with its own review, not inside a gameplay slice. It is written into `CLAUDE.md`'s known
     debt by this slice's docs step ("a host or dedicated server can write a `world.dat` its own opener refuses;
     trigger: before a release that carries S6a to dedicated operators, or the first report"). No save is refused and nothing is recovered: a world file that passes the bound is
     written as it is today, and is not reopened by a dedicated or hosting opener until it is made smaller.
6. **Where a plaque's body is looked up: its binding, and nothing else.** `plan_copy::body_for(world, cell)` reads
   the binding at the cell, inflates and checks the body (decision 2), and otherwise answers
   `CopyRefusal::NotKept`: "This Plan was not kept here." There is no fallback at copy time: a row holds no cells
   and no marker, so it cannot identify a body (a zero-cell anchor with a shipped Plan's lineage would look like
   that shipped Plan). **Plaques from before S6a are bound once, on load, by a migration:** when a save whose
   `plan_keep` is `None` is restored, each plaque row that equals `ArchitectPlaqueData::from_plan(P)` for a shipped
   Plan `P` (chain, origin and no builder credit: whole-row equality) is bound to `award_shipped(P)`, with
   `generated` false: an old row cannot say whether a village or a player installed it, so the window's "sampled
   by village procgen" line is not claimed for it (that flag is already lost on every reload today). What that reaches, said in B §10 and the player guide: an old village plaque, and
   an old player build of an unchanged shipped Plan (from the Master or from a vendor's Licence copy: the row
   cannot tell them apart and the award is the same either way); not an old commissioned build (its row carries a
   builder credit) and not any other old player build; a legacy anchor with no cells and a shipped Plan's lineage and origin that **finished before** S6a (the old
   engine counted it and wrote that Plan's row; the migration binds the shipped award to it, whereas the same
   anchor finishing under S6a is seen to be empty and stays unbound); and, because rows were never removed before
   S6a, a Mason's
   Mark hand-placed before S6a where such a plaque once stood (harmless, and decision 4 retires it the first time
   the Mark is broken or its column loads without a plaque there). The migration runs once: a world restored awake by
   S6a saves `Some`, even when it is empty. One more case rides on the same indistinguishable row: in a world
   that was opened **asleep before it had ever been migrated**, a player's build of an unchanged shipped Plan
   finished during that session is bound by the migration when the world is next opened awake, although
   decision 13 says a build finished asleep has no Plan; it is a shipped Plan, the limit is recorded, and it
   cannot happen once the world has been opened awake once.
7. **Who may take a copy, and from what.** A local seat that is alive, **not a Spectator**, and within reach of a standing
   `ARCHITECT_PLAQUE` block: **the reach that let the seat open the window**, the local targeting ray itself, cast
   again at the press **along the seat's own view** (`camera.forward()`, as at opening; not a ray aimed at the
   stored cell), so the seat must still be looking at the plaque and it must be the first pickable block on the
   ray (a wall put between the seat and the
   plaque since the window opened stops the copy), with what
   the seat holds (`game_loop.rs:12059`; a Reach Claw adds to it, `lib.rs:745`), not the server's container reach,
   which ignores the held item and would refuse a seat standing still at a plaque it has just opened. (S6b's
   joined copy is judged by the authority's own reach, as every joiner request is.) No Place standing, guest rule or plot ownership test, and Adventure may take a copy as Survival and Creative
   may: B2 opens a built thing's Plan to anyone who can see it, and a copy changes nothing in the world. A
   Spectator has no inventory access (Spec 05 §game modes; `pick_block.rs:252` leaves its inventory alone), so a
   Spectator's plaque window shows the lineage and no button, and `take_local` refuses it `NotNow`; S6a makes no
   exception to Spec 05. A laid blueprint is not a source: no
   seat has a window on one, a Latent one changes marker every sun tick, and B2 says "a built thing". B §2 is
   corrected.
8. **What it costs.** One Blueprint Paper from the taker's window, **from a stack that holds at least one** (a save can restore a
   block stack with a count of zero as an occupied slot, `save.rs:3751`, and the engine's helper would "take" one
   from it with a saturating subtraction, `joiner_actions.rs:721, 760`; the quote and the debit both skip such a
   stack), in the engine's own order for a main-hand
   payment (`joiner_actions.rs:773`): the selected slot, the rest of the bag, the off-hand, the crafting grid in
   row-major order, then the cursor; a debit from the grid recomputes the crafting result, as the existing window
   helper does (`joiner_actions.rs:891`). S6b's joined copy pays in the same order. Nothing in a Creative world (a price decision recorded in B §2: Creative
   charges for nothing) and nothing where Wood is free **at the plaque's cell** (not the taker's). One predicate,
   `places::copy_is_free(world, x, z)` in `places/hooks.rs`: `world.places.creative || (!is_no_lend() &&
   world.pace != 0 && boons::class_free_at(&world.places, world.pace, x, z, Material::Wood))`. Free Wood is asked
   through that one shared function and nothing narrower: it already requires a live Place that has not been
   removed, as well as the Wood latch. Creative is free
   whatever the pace and whether or not the process is `--no-lend`. The taker needs room for one more Plan before
   anything is taken: a free slot (`free_slot_count() > 0`; a Plan never stacks). The existing
   `block_use::has_room` is not used for this: it tries the insertion on a clone, and inserting a Plan into a
   client inventory writes it to the Plan store before it is known to fit (`block_use.rs:477`, `inventory.rs:602`),
   so merely drawing the quote would store a Plan the seat never took.
9. **Taking it.** `plan_copy::take_local(world, registry, seat, cell, shown) -> Result<(), CopyRefusal>`,
   where the seat view gives life, eye position and the whole window, and `shown` is what the seat was looking at **when the press began**: the bound body's marker and the price
   line as drawn at pointer-down (egui reports a click on release, and a redraw can fall between the two; for a
   controller, the frame of the A press). If the binding at the cell now names another body
   (a build finished over the plaque while the window was open), or the seat was shown "Free here" and the price
   is now one paper, nothing is taken: `LookAgain` ("This changed while you were looking. Look again."), the
   window redraws, and the next press, made under what is now shown, goes ahead; the auto-build panel keeps the
   price a player saw in the same way (`plan.rs:1177`). A price that fell is taken free. It rechecks life, reach and the block at the moment of the
   press (a seat can die, walk off or lose the plaque with the window open), then `body_for`, room, price and
   the paper's presence, in that order, then **stores the body** with `plan_store::remember_checked`, and only
   when that has succeeded takes the paper and puts the body in the bag as a full Plan (an `Item::Plan` with the
   body, as a local seat's Plans are saved). Adding a Plan to a bag only logs a failed store write
   (`inventory.rs:602`, `plan_store.rs:42`), and a host with a bound personal record cannot save until that body
   is stored (`handover/live/capture.rs:75`); so a failed write refuses the copy, `NotSaved` ("The Plan could not
   be saved on this computer."), with nothing taken, and a retry can succeed. **That is the native promise.** In
   the browser the store call returns when the write has been queued, and a later IndexedDB failure is only
   logged, as for every Plan today (`plan_store.rs:153`, `plan_store.js:26`); S6a does not change that, and it
   need not: the web build never hosts and has no personal record, and a local seat's Plan is saved whole in the
   world save, so the copy survives a reload whatever the cache did. Nothing changes unless every step
   passes. Refusals and their words: `NotNow` (dead; silent), `OutOfReach` ("That's too far away."),
   `NotThatBlock` ("There's nothing to use there."), `NotKept`, `NoRoom` ("Make room for the Plan first"),
   `LookAgain`, `NoPaper` ("You need Blueprint Paper"), `NotSaved`; and `Asleep` ("Copies are not taken while hosting with --no-lend."). It runs on every execution that has local seats: standalone, a lending
   host and `--solo-hosted` (the lent world is the host's own), native split-screen, and **seat 0 of the web build**; not on a two-world `--no-lend` host, whose keep is asleep.
   The browser can seat more than one player (its controller backend and the press-A-to-join path are live,
   `gamepad/web.rs:123`, `game_loop.rs:11425`), but its opener restores only seat 0's inventory from a save
   (`game_loop.rs:9592`; `CLAUDE.md` records that as the standing position): everything a second browser seat
   carries is lost on reload today. S6a does not fix that and does not add to it: in the web build a seat other
   than 0 is not offered a copy (`plan_copy::offered(seat, is_web)`; its window shows the lineage and "The first
   player takes copies in the browser."), so no paper can be spent on a Plan that will not come back. The rule
   sits in `take_local` itself, the one purchase action the button, the pointer and controller A all reach (it
   refuses `NotNow` when `offered` is false), not only where the button is drawn.
10. **The plaque window.** `show_plaque_dialog` gains "Take a copy", `PlaqueDialogOutcome::TakeCopy`, and one
    line under it: "Costs 1 Blueprint Paper" or "Free here"; the button is disabled with "You need Blueprint
    Paper" or "Make room for the Plan first" when the seat's own window says so, and a press still goes through
    `take_local`'s own checks. A plaque with no binding shows "This Plan was not kept here." in place of the
    button, and so does a plaque block with **no row at all** (a hand-placed Mason's Mark): today the local driver
    closes at once on a missing row and leaves the cursor released (`game_loop.rs:21350`); S6a opens a window with
    that one line and Close, and recaptures the cursor. The button and its line sit below the lineage, outside it, and the lineage scrolls: today the panel's
    height is capped and the chain is not scrolled (`plan_ui.rs:780`), so a long lineage or a split viewport would
    push a new row off the panel. The dialog is also laid out as the Hearth window is: today it takes the seat's
    physical viewport as egui points and a fixed 520-point width (`plan_ui.rs:764`), which puts it in the wrong
    place and the wrong seat on a scaled display; S6a converts the viewport with `ctx.pixels_per_point()` and
    constrains the window to the seat's bounds (`hearth_ui.rs:228`). **The mouse is seat 0's** (Spec 05): the whole
    plaque window of any other seat ignores the pointer, its Close and any tip control as well as the copy
    button, which is drawn there with "Press A"; no pointer press can take that seat's copy or shut its window
    (its own B does). **A on the seat's own controller takes a copy** while its plaque window is open
    (on the press, `a_pressed`, never while held, `gamepad.rs:39`; through `local_join::ui_pad_index`, the death screen's precedent at `game_loop.rs:18973`). The
    open plaque window has first claim on that press: for a solo keyboard-and-mouse seat the unowned first pad is
    its UI pad, and the press-A-to-join rule earlier in the frame (`game_loop.rs:11397`, whose one exception today
    is crafting) would otherwise make a second seat of it. Only **that pad's** press is claimed: crafting's
    exception switches the whole join check off while any crafting panel is open, and copying that would stop a
    second player joining on another pad while someone's plaque is open. **B on that controller closes it**: today B reaches
    `toggle_inventory`, whose handler closes the Hearth window and not a plaque (`game_loop.rs:11977`), so it would
    open crafting over it; S6a handles and consumes B for the seat that owns the plaque window. A press counts for a seat only if no lower seat's `ui_pad_index` names the same pad: after a pad disconnects and
    its seat is removed, the engine can hand one pad to two seats (`gamepad/native.rs:162`, `local_seats.rs:26`,
    `local_join.rs:33`), and one press must not buy from, or close, another seat's plaque. (That double assignment
    is an existing defect that crafting shares; S6a guards its own window and notes it for a separate fix.) No
    other plaque control is reachable from a controller, which T §15 already says of in-world windows.
    **A joined seat** always gets a separate small window, never the lineage dialog: its own plaque rows are
    generated guesses that chunk intake does not correct when the host replaces a village's plaque
    (`chunk_intake.rs:820`), and today the dialog closes at once for a player-built plaque without recapturing the
    cursor (`game_loop.rs:21349`). The small window: title, "This plaque's history is kept on its host.", "Copies
    are taken on the host's own screen for now.", Close; every close path recaptures the cursor; A does nothing in
    it, and `take_local` is never reachable from a joined seat. New driver code
    lives in `plaque_game.rs`, not `game_loop.rs`.
11. **`PlanLicense` is no longer shown, chosen or read by any rule.** Removed: the licence fragment of the Inspect line (`plan_ui.rs:547`; the same label carries the Plan's width by
    depth by height and its block count, which stay),
    the licence fragment of each chain row's label (`plan_ui.rs:899-907`; the same label carries that ancestor's
    author, shortened, or "(unsigned)", beside its tip control on a legacy plaque, which stays), the capture dialog's picker, the first-time licence screen and
    its setting read, and `plan_registry::license_eligible_for_procgen` with its filter. Generated villages do not
    change: all 18 bundled Plans pass the old filter, and a test pins that every bundled Plan's licence is one the
    old filter accepted, so the sampled list is the same. A new capture always carries `PlanLicense::default()`;
    `last_chosen_license` stays in the slot data, unread; existing bodies keep their licence bytes and markers. The
    vendor's "Licence Plan" sale mode is a different thing (it clears `is_master`) and is untouched.
12. **Web and the wire.** All of S6a is world state, gameplay and local UI: it compiles for web and for native
    alike, and no forbidden-symbol entry is added. It adds no packet, no `ItemAction`, no `ItemNote` and no
    protocol number; tag 81 stays reserved and unknown. A joined client's own `plan_keep` is empty and unused.
    The plan's global "web taster" line is corrected to name S6b, not S6.
13. **Known limits, recorded in B §10 and the player guide in those words:** a joined player cannot take a copy
    until S6b; a build finished before this update has
    no Plan to copy, except a village building and a player's own build of an unchanged shipped Plan (not one a
    Builder was commissioned to make; and an old plaque whose record is exactly a shipped Plan's is given that
    Plan even if what was built there was empty); a copy of a player's
    design shows a two-word name, not its maker's title, and a second design can draw the same two words (256
    names), while a village building's copy keeps its shipped name; a copy is never a Master, so it cannot be the
    parent of a Save As (an owner call), and a vendor's direct Master listing refuses it; a vendor switched from
    Licence mode to Master mode with any non-Master Plan in its slot still lists it as a Master, as today (an
    existing vendor gap, not changed here); a world keeps about 12 MiB of different designs (a little more when builds begun before the update, begun
    while hosting with `--no-lend`, or villages take it past, or when an exported world's kept Plans were written
    by another compressor and are rewritten longer), and a build that would pass it cannot start until
    some design has no plaque and no build left; in the browser only the first player takes copies; a Spectator cannot take a copy; a design whose own history has passed 1 MiB cannot be
    built at all; build credit reaches 64 ancestors, as it does for the original (`plan_builds.rs:71`); a dedicated server, and a player who is hosting, will not reopen a world file that has grown past 64 MiB,
    which no writer prevents today and S6a does not change (known debt; the keep's part of that file is its share,
    the exceptions just named, a marker and a length for each body, and its binding rows; every copy a seat
    carries is saved whole in its bag as well, like any Plan); the browser's Plan cache keeps the body of every Plan a player has held, copies as well as
    their own captures, uncompressed and loaded at each start, as it does today (bounding it is separate work on
    `plan_store.js`); after a crash in the middle of a save, a plaque that was replaced at the same
    cell since the last whole save can give the older Plan until it is rebuilt, or, when it is the chunk that was
    not written, can have no Plan or the newer build's; while hosting with `--no-lend` the keep sleeps (BRIDGE, gone with the flag): no copy is taken, a build
    finished then has no Plan to copy afterwards either (except a player's own build of an unchanged shipped Plan, not a commissioned one, finished while the world's
    keep had never been migrated, which the later migration binds), and a plaque broken or replaced then keeps its old
    binding until its column is next loaded without the flag, so a plaque put in its place during such a session
    can give the older Plan; a save edited by hand can put any bytes in the keep, as in any field: a body that is
    not an award is never handed to a player as a Plan, and an identity in it stops an export, but S6a does not
    clean it out of a fork, an import or a handover; only
    A and B work on a controller; no test runs the web build's windows (the browser smoke checks the landing page
    only), so web rests on the wasm compile, the shared code's native tests and one tester-sheet step.

#### S6a files

New: `plan_wash.rs` (`washed`, `is_washed`, `award_shipped`, `is_award`, `is_sound`, `is_keepable`,
`design_hash`), `plan_keep.rs` (the table and its role, `bind`, `unbind`, `sweep`, `would_fit`), `plan_keep_save.rs` (capture,
restore, migration, the saved types, the export pass; `places_save.rs` is the pattern), `plan_copy.rs` (`body_for`,
the payment order, `take_local`, `CopyRefusal`), `plaque_game.rs`, tests `test_integration/plan_keep.rs`,
`test_integration/plan_keep_save.rs`, `test_integration/plan_copy.rs`.
Changed for the rule: `plan.rs` (`complete_build` sets the binding; `BuildStartError::KeepFull` and `DesignTooLong`), `choose_auto_build` in `game_loop.rs`
(admits),
`builder.rs` and the Confirm path in `game_loop.rs` (a commission admits), `village_gen.rs` (binds),
`places/mill.rs` (calls the sweep where it calls `works::sweep`), `world.rs` (`plan_keep`, the `set_block` rule,
`World::clear`), `feast.rs` (`two_words`), `plan_registry.rs` (the shipped set; the licence filter removed),
`places/hooks.rs`, `places/mod.rs` (`copy_is_free`),  `plan_ui.rs`,
`player_slot.rs` (window state), the B and A handling in `game_loop.rs` (three small sites: the join gate, the
back press, the plaque driver's call into `plaque_game.rs`), `lib.rs`, `test_integration/mod.rs`,
`tick_determinism_lint.rs` (the files that decide the rule), `copy_lint`'s list if a string lands outside
`plan_ui.rs`.
Changed for the appended field, every site in part 3 R1's table: `save.rs` (the field; `sort_unordered_rows`; the
`LegacyWorldSave` literal; the three capture builders; the tolerant tail reader; `absent_tail_encoded_len`'s new
arm; restore; the fixtures that hard-code 64 and the `appended_none` tuple), `server.rs` (`encode_world_dat`),
`save_format.rs` (`WORLD_SAVE_FIELD_COUNT` 65, the footer row and doc table, the version-literal test), the Spec 02
sentence, `joiner_save.rs`'s codec tuple, `test_integration/save_load.rs`, `test_integration/feast.rs`, every
literal `WorldSave` (the sixteen `player_offhands: None` sites), `test_integration/authority_checkpoint_mutation.rs`
(a `save_fields!` row), `sim_digest.rs`, `world_export.rs` (`scrub_save` calls the keep's export pass of decision 2) and
`world_export/plan_authors.rs` (the kept bodies are scanned, not `_`), `world_archive.rs`,
`handover/live/eligibility.rs` and `handover/checkpoint/mod.rs` (nothing to neutralise; say so beside the field),
`handover/checkpoint/pack.rs` (the packer runs the importer's bounded decode on `world.dat` and refuses, with the
importer's message, what the importer would refuse: today it checks only the 64 MiB file size while the importer
charges twice the length of every byte blob against 128 MiB less the file, `bounded_decode.rs:265, 399`); and
**every fixture that manufactures an older save** by relabelling the current body with an older footer or by
cutting a fixed number of trailing bytes, which would otherwise claim an old footer with a 65-field shape: both
fixtures in `test_integration/power.rs` (lines 62 and 246), `places_save.rs:83`, `plan_builds.rs:335`, and the
authorship, use-record, succession, Site Board and clock fixtures (found at build by grepping for footer literals
and tail trimming; the footer reader itself is not loosened).

#### S6a build steps (each: tests green, commit, then mutations; one agent at a time)

- **F1. Wash and keep, in memory.** `plan_wash.rs`, `feast::two_words`, `plan_keep.rs`, the bind in
  `complete_build` and in village generation, the `set_block` rule and the sweep, `would_fit` with the two
  admission sites, `plan_copy::body_for`, `places::copy_is_free`.
- **F2. The saved field.** Field 65 at every site of R1's table, restore and migration, the export pass, handover's
  packer, checkpoint, digest.
- **F3. Taking a copy.** `take_local`, the plaque window, the controller presses, the joined small window; the
  licence removal. Then docs, the tester sheet, the independent diff review, the local GPU tests, `./check.sh`,
  the local merge.

#### S6a done when (all in `./check.sh` unless marked **local GPU**, which are `#[ignore]`d `HeadlessGame` tests run
locally and reported at merge)

- Wash (unit): `a_washed_plan_holds_no_typed_text` (a body whose `name`, each link's `plan_name`, `author_npub`,
  `authored_in` and one inherited parent link each hold a distinct marker string, one field at a time and all at
  once: the washed body's **encoded bytes** contain none of them), `washing_is_idempotent`,
  `washing_keeps_the_design_the_sizes_the_cell_order_and_every_links_hash` (a three-generation Plan, a licence
  copy, a Latent Plan: the washed chain has the same length and the same hashes in the same order),
  `each_link_is_named_from_its_own_hash` (three generations whose hashes are chosen to give three different word
  pairs: the title and each link's name are asserted exactly, each from its own hash),
  `washing_sets_every_links_timestamp_to_zero_and_licence_to_the_default` (an inherited link given a non-zero
  `captured_at` and a non-default licence: both are asserted on the washed copy, link by link; the body's own
  top-level licence, given a non-default value, is the default on the washed copy, and the original body and its
  marker are unchanged),
  `a_latent_wall_capture_washes_to_a_developed_art_plan` (a real wall capture, Latent and `PlanKind::Art`: the
  washed copy is `Developed` and still `Art`; a commission can be given one, `commission_ui.rs:438`),
  `an_empty_chain_plan_washes_to_one_self_link_holding_its_original_content_hash`,
  `a_build_from_a_washed_three_generation_copy_counts_for_itself_and_each_ancestor_after_a_reopen` (through
  `plan_builds`), `a_copy_with_sixty_five_ancestors_keeps_all_sixty_five_links_and_credits_the_same_sixty_four_as_the_original`, `a_master_and_its_licence_copy_that_share_a_frozen_key_wash_to_one_body` and
  `an_empty_chain_master_and_its_licence_copy_wash_to_two_bodies_with_their_own_keys`,
  `a_creative_plan_washes_to_a_creative_origin_and_anything_else_to_survival`,
  `the_design_hash_ignores_everything_a_person_typed`, `the_design_hash_of_a_fixed_plan_is_this_digest` (one digest
  computed outside the engine from B §3.2's formula) and `it_changes_with_each_size_and_with_the_order_of_two_repeated_cells`, `two_words_are_from_the_feast_lists_and_hold_no_money_word`,
  `every_bundled_and_builtin_plan_is_sound_and_its_awarded_form_is_keepable`,
  `a_zero_size_an_empty_an_out_of_bounds_an_unknown_block_or_an_air_cell_body_is_unsound` (each from **encoded
  bytes**, since `marker` is skipped by serde), `a_size_of_32_is_sound_and_33_is_not_on_each_axis` (width, depth
  and height apart, with one valid cell at the origin each time), `a_body_one_byte_over_one_mib_is_not_keepable_and_one_at_it_is`
  (a long chain), `an_awarded_shipped_plan_keeps_its_name_and_is_no_master_and_the_asset_is_unchanged` (every
  bundled and built-in Plan; the generated-village digests still pass),
  `every_bundled_plan_passes_the_old_licence_filter` (decision 11), and the two registry tests that today require
  `Ccbynd` and `AllRightsReserved` entries to be left out (`plan_registry.rs:397`) are reversed: each such entry,
  as the only one of its size in its category, is built into the registry and is sampled.
- Keep (`TestHost`, real ticks, real anchors): `a_finished_builds_plaque_is_bound_to_its_washed_body`,
  `a_master_and_its_licence_copy_built_side_by_side_each_copy_their_own_plaque` (both plaques in one world, in both
  build orders, and again after a reopen), `two_designs_that_share_a_build_key_do_not_share_a_body`,
  `a_build_that_was_not_counted_still_binds_its_plaque`,
  `a_plaque_moved_up_by_a_chest_gives_the_copy_and_one_with_nowhere_to_go_leaves_nothing` (the existing two-case
  completion test extended: the raised plaque's cell is bound and gives the award, the chest's cell has no
  binding; with a chest at the build's ceiling there is no plaque, no binding and no unreferenced body), `a_commissioned_build_binds_its_plaque` (through
  `builder::process_builder_commissions` and its client caller),
  `a_newly_built_starter_hut_copies_under_a_two_word_name_and_a_village_house_under_its_shipped_name`,
  `a_plaque_built_over_a_plaque_replaces_the_row_the_binding_and_the_generated_flag` (a player build over a
  village's plaque cell, and a village column generated live over a cell a player's plaque holds: whichever is
  installed last is what a copy gives), `a_broken_plaque_retires_its_binding_its_row_and_an_unshared_body` (broken
  by a local seat, by a joiner, by a blast and by a command, each through its real path),
  `a_hand_placed_masons_mark_has_no_plan_even_where_one_was_bound`,
  `a_generated_block_written_over_a_bound_plaque_retires_it_at_once` (a world-generation write, `edit` false,
  puts an ordinary block where a bound plaque stood: the row, the generated flag, the binding and the last body
  are gone immediately, before any installer or sweep runs), `a_body_shared_by_two_plaques_outlives_the_first`,
  `a_second_build_of_a_design_whose_stored_bytes_were_damaged_repairs_them` (the stored blob under a marker is
  spoiled; before anyone presses Copy the same design is built again elsewhere; after a reopen both plaques give
  the copy),
  `a_thousand_and_twenty_five_distinct_builds_all_copy` (small designs, far inside the budget),
  `evicting_and_reloading_a_column_keeps_its_bindings`, `a_generation_twin_starts_with_an_empty_keep_and_leaves_the_worlds_alone`,
  `the_sweep_leaves_an_unloaded_cell_alone_and_drops_a_loaded_one_that_is_not_a_plaque` (a binding with its row,
  and a lineage row with no binding left by a custom plaque broken before S6a: each survives while its column is
  unloaded and, once its air cell loads, is gone from the row map and from the Village Bell's list),
  `a_legacy_anchor_with_no_cells_completes_with_its_row_and_count_and_no_plan` (given the lineage and origin of a
  shipped Plan, so its row equals that Plan's: it still answers "not kept", takes no paper, before and after a
  reopen; and the other ordering, pinned as the recorded exception: the same anchor already finished in an older
  save is bound to the shipped award by the migration), `an_unkeepable_build_finished_over_a_bound_plaque_leaves_no_plan_there` (that zero-cell anchor completed
  over a plaque that had a binding: "not kept", no paper taken, the old body gone if nothing else binds it, before
  and after a reopen),
  `a_joined_clients_world_keeps_nothing` (a seed-matched joiner generates a real village column: both maps of its
  keep are empty), `a_plaque_is_bound_on_each_execution` (standalone and `--solo-hosted` as **local GPU**; a lending host
  and a dedicated server on real `HostedServer`s),
  `a_two_world_hosts_keep_sleeps` (on a `--no-lend` host and on its owning server: a build and a village column
  finished there get rows and no binding; a one-cell build, whose last stamp and plaque share a cell, still has
  its lineage row after the real loopback has drained and after a reopen; a plaque bound before the session keeps
  its binding and its row through a visit to its pristine village column, through its own break by a joiner and
  through a save, byte for byte; the window shows the asleep line and no copy is taken; neither admission site
  refuses anything),
  `after_a_two_world_session_the_next_ordinary_session_retires_what_went` (a plaque broken under the flag: on the
  next load without it the sweep drops the binding when the column loads; the recorded case of a Mark put in its
  place under the flag is pinned as giving the older Plan),
  `a_pristine_village_first_generated_asleep_is_bound_when_it_is_generated_again_awake`,
  `a_never_migrated_world_opened_asleep_saves_none_and_is_migrated_when_next_opened_awake` (edited columns: an old
  Starter Hut plaque and one finished during the asleep session; after the awake reopen both are bound, the
  recorded exception, and a second asleep-then-awake cycle binds nothing more),
  `a_build_started_asleep_at_a_full_keep_and_resumed_awake_counts_binds_and_keeps_others_out` (it completes with
  its copy and a further distinct design is refused), and
  `a_resumed_build_holds_its_share_before_it_finishes` (room is freed for candidate B alone while resumed anchor A
  is still under way: auto-build and Confirm each refuse B; A is then cancelled and, from the same starting
  state, each accepts B),
  `a_standalone_session_in_a_process_with_the_flag_keeps_as_usual` and
  `a_dedicated_server_started_with_the_flag_binds_and_saves_an_award`,
  `a_saved_village_plaque_keeps_its_plan_when_its_pristine_column_is_generated_again` (an ordinary keeping world:
  walk away and back, and reopen; the binding is retired as the block arrives and set again by the installer,
  and the copy is the same award),
  `oak_manors_repeated_cell_ends_as_the_later_block_and_its_copy_keeps_both_entries_in_order` (the cell
  `(0, 3, 0)` records block 9 and later block 7: the finished building holds 7 there, and the copied body lists 9
  then 7; Townhouse likewise against its own asset).
- Budget: `a_build_that_would_pass_the_keeps_share_cannot_start_and_locks_no_material` (the share injected small; a local seat's auto-build; the refusal's words, which name builds under way as well as plaques),
  `a_design_whose_history_alone_passes_one_mib_is_refused_with_its_own_words_in_an_empty_keep` (through auto-build
  and through Confirm: the bag and the treasury unchanged, and never "Break an old plaque"), `a_commission_that_would_pass_it_is_refused_at_confirm_with_the_bag_and_the_treasury_unchanged`
  (through the real Confirm action, with a real village, from two identical starting states: admitted, the
  village's treasury rises by the fee; refused `KeepFull`, its balance and the bag are as they were), `a_commission_that_ends_before_the_builder_arrives_frees_its_share`,
  `a_design_already_kept_or_already_under_way_costs_nothing_and_starts`,
  `an_anchor_whose_column_has_streamed_out_still_holds_its_share` (room for exactly two distinct awards: A started
  by auto-build, a Builder on its way to B: C is refused at both sites; A's column is then streamed out and C is
  refused at both again, with the bag and the treasury unchanged),
  `two_self_builds_under_way_both_hold_their_share` (room for exactly A and B, both started by auto-build at
  different sites and neither finished: C is refused at auto-build and at Confirm, with no material taken and no
  treasury credit),
  `two_builders_on_their_way_both_hold_their_share` (room for two distinct awards; two different Builders
  confirmed at two sites, both still walking, no anchor and no plaque yet: a third design is refused at
  auto-build and at Confirm with the bag and the treasury as they were),
  `a_rebuild_of_a_design_stored_in_shorter_bytes_is_charged_the_difference` (a kept award stored by another
  compressor in fewer bytes than the engine writes, the share injected so that only the old length fits: both
  start sites refuse; with room for the difference both accept, and after completion the stored byte total is
  within the share), and `a_rebuild_under_way_holds_its_growth_against_another_start` (A kept in 80 bytes where
  the engine writes 100, a share of 180: A's rebuild is admitted; while A is an anchor, and again while it is a
  walking commission, a distinct 100-byte B is refused at both start sites, with the sites swapped too),
  `two_captures_of_the_same_cells_under_different_titles_are_two_awards` (one design hash, two titles, so two
  frozen self hashes and two washed bodies; room for either award alone: while one is under way the other is
  refused `KeepFull` at auto-build and at Confirm, before anything is taken; "already under way" is by the washed
  marker, never by the design hash),
  `a_rebuild_that_will_shrink_holds_its_larger_stored_length_until_it_finishes` (A stored in 100 bytes and 80
  once rebuilt, a share of 180: while A's rebuild is pending a distinct 100-byte B is refused at both start
  sites; once A has finished and the 20 bytes are really free, B starts),
  `a_master_and_its_licence_under_way_together_are_charged_once` (room for exactly one award: the Master's
  commission is confirmed, then the vendor Licence's auto-build starts at another site before the Builder
  arrives; both start, a distinct design is still refused; and again with the two start sites swapped), `breaking_a_plaque_makes_room_for_the_refused_build`,
  `a_commission_on_its_way_holds_its_share_against_a_self_build` (commission A takes the last of the share at
  Confirm; a seat's auto-build of another design at another site, before A's Builder arrives, is refused with its
  bag untouched, and starts once A ends),
  `a_start_that_adds_nothing_is_allowed_when_village_awards_have_taken_the_keep_past_its_share`,
  `every_plaque_installed_at_a_full_keep_has_its_plan` (fill to the share with builds under way, finish them all),
  `anchors_from_an_older_save_that_together_pass_the_share_all_bind` (an older-footer fixture with active anchors
  over the share: each completes bound),
  `a_builder_walking_home_holds_no_room` (room for one award: A's commission completes, its only plaque is broken
  while its Builder is still returning: a distinct B starts at each admission site),
  `a_commissioned_anchor_holds_room_only_while_its_builder_lives` (room for one design; the world is saved after
  Builder A has made its anchor; a distinct B is refused at both start sites while A's commission is live, and
  admitted at both after a real reopen has left A's anchor with no Builder),
  `an_old_anchor_that_will_bind_nothing_holds_no_room` (the zero-cell anchor is still pending, in a loaded and in
  an unloaded column, with room for exactly one valid design B: B starts at both sites, and finishing the old
  anchor adds no body),
   `a_first_village_award_binds_while_builds_under_way_fill_the_share`,
  `the_keep_in_memory_is_its_deflated_bytes` (many highly compressible long-lineage bodies inside the share: no
  body is retained decoded at load, and one copy decodes one).
- Saved field: `a_world_written_now_has_65_fields_and_an_older_footer_still_loads` (the newest older footer loads
  with an empty keep after migration; every older-save fixture named under Files still builds the shape its footer
  claims), `the_keep_survives_a_save_and_reopen_and_an_autosave`,
  `a_long_lineage_body_just_inside_one_mib_is_built_saved_reopened_cold_and_copied_again`,
  `old_plaques_are_bound_once_on_load_and_only_where_the_whole_row_is_a_shipped_plans` (an old village plaque and
  an old player build of the Starter Hut, Master-built and Licence-built, are bound to the award with `generated`
  clear; in an **edited, saved** column the window does not draw the "sampled by village procgen" line; in a
  **pristine** column, which no save holds, the flag is clear straight after the migration and, once the column
  has streamed in and the village has really been generated again, the installer's own binding and flag stand and
  the line is drawn; a copy is taken from both windows; an old
  commissioned build, an old build whose last hash matches a shipped Plan but whose lineage differs, an old row
  with the exact shipped chain and no builder credit whose **origin** alone is the other one, and every
  other old build are not; saving and loading again changes nothing),
  `an_old_stale_row_under_a_hand_placed_mark_is_bound_by_the_migration_and_retired_when_the_mark_is_broken` (the
  recorded pre-S6a case),
  `a_save_cut_after_the_chunks_and_before_world_dat_leaves_no_binding_under_a_broken_plaque` (the writer's own cut
  seam, `save.rs:2283`: break a saved plaque, cut the save after its chunk is written; reopen; in one run the sweep drops the
  row and binding once the column loads and a Mason's Mark placed afterwards has no Plan; in another the Mark is
  placed **before any sweep has run**, and at once it has no row and no binding, the unshared body is gone and it
  offers no copy: the arrival of a plaque block clears the cell, not only its leaving),
  `a_save_cut_after_a_build_finishes_rebinds_when_the_build_finishes_again` (the mirror cut: the plaque block is in
  the chunk, `world.dat` still has the anchor),
  `a_save_cut_after_a_plaque_was_replaced_serves_the_older_plan_until_rebuilt` (the recorded limit of decision 4,
  pinned in both forms: a Mason's Mark over a broken plaque, and build B finished over plaque A since the last
  whole save; and the reverse cut, a dedicated save in which a chunk write fails while `world.dat` commits, in its
  two forms: the newer `world.dat` describes a hand-placed Mark over the old chunk's plaque A, which has no
  binding, or it describes finished build B there, whose row and binding stand and are kept by the sweep),
  `a_bound_village_plaque_keeps_its_generated_flag_and_its_award_after_an_edited_column_is_reloaded` (the binding,
  the flag and the window's origin line are each asserted, not only the copied bytes),
  `a_kept_body_that_goes_bad_in_a_running_world_is_dropped_when_used` (two plaques are bound to one award by real
  builds and a third to another award; after one refused press **both** bindings to the bad body are gone at
  once, before any other copy or reload, and the third is untouched;
  the stored blob is then replaced, in the live keep, by an unsound one, by one that is not an award, by one over
  the bound, by one that does not hash to its marker, by the valid award's own stream followed by a
  sentinel, and by a valid stream whose inflated payload is the award's encoding followed by a sentinel (stored
  under the award's true marker), each in turn, just before the press: the copy answers
  "not kept", the window is unchanged, and every binding to that body is gone; the save-byte forms of the same
  cases are the load tests above), and
  `a_kept_body_that_matches_its_marker_but_is_not_an_award_or_not_sound_is_refused_at_use` (two bodies each
  stored under its **own true marker**, as an imported save could hold them: a sound Plan with a typed title, and
  a washed Plan with a cell outside its sizes; the plaque's binding names that marker before the quote is drawn;
  the press answers "not kept", the inventory is as it was, and every binding to that body is gone; so the
  marker check alone cannot be what refuses them),
  `inflating_reads_no_more_than_its_bound_and_one_byte` (a counting reader and a small injected bound, on the copy
  path and on export's preflight: a blob that would expand far past the bound is refused after at most bound + 1
  bytes have been read from the inflater),
  `a_binding_to_a_missing_body_is_dropped_on_load`,
  `a_valid_body_that_no_binding_names_is_dropped_on_load` (one referenced award and one unreferenced: only the
  first survives an immediate save and counts at both admission sites),
  `a_world_open_washes_every_kept_body` (replaced `load_decodes_no_kept_body` in F5, see "As built (S6a)": a save holding
  a blob that would inflate past 1 MiB and one with a typed title is washed at the open, so neither is ever given as a copy
  and neither is saved back),
  `an_old_save_exported_before_its_first_new_save_is_still_migrated_by_its_importer` (native export and web raw
  re-export of a save whose `plan_keep` is `None`: the archive still says `None` under the current footer and the
  imported Starter Hut plaque copies) and `a_world_whose_keep_is_some_and_empty_is_not_migrated_again` (it holds a
  row that equals a shipped Plan's, the zero-cell case: it stays unbound), `an_exported_world_keeps_its_plans_and_a_copy_works_after_import`
  (the archive's `world.dat` is decoded and a copy is taken in the imported world),
  `export_refuses_a_keep_that_holds_an_author` (hand-built: an author in a kept body, and separately in an
  inherited link of one, each stored **under the marker the body had before the author was written into it**, so
  a preflight that decodes through the marker check and sees nothing fails the test; and an award just inside
  1 MiB whose added author takes it past 1 MiB: still refused, through folder export and raw re-export; and a
  blob that does not decode at all: removed, export succeeds; and the upper bound itself: a decodable,
  author-bearing body of exactly 16 MiB refuses the export, and one a byte longer is omitted with its bindings
  and the export succeeds; through the real `export_world_native` from a folder, and through the packer: each
  refuses with the existing message and writes no archive),
  `re_exporting_a_raw_archive_rewrites_every_kept_body_and_removes_what_is_not_keepable` (an authorless body with a
  typed title, an unsound one, an undecodable blob, and an award whose deflated stream is followed by a sentinel,
  in an archive re-exported without the world being opened: all four and their bindings are gone; an award whose inflated payload carries a sentinel after its encoding, under its true marker: gone too;
  several valid awards stored by a tighter compressor that fit the injected share on the way in and pass it once
  rewritten: all survive, the imported plaques copy, and admission counts the rewritten lengths (the recorded
  exception); and a
  valid award deflated another way, at another level, than the engine writes: it survives, and the repacked blob
  is the engine's own encoding of it, not the bytes that came in),
  `a_forked_world_copies_from_its_own_keep`, `a_handover_carries_a_full_keep` (the share filled with full-size
  Plans, through the bounded decoder: the byte-blob shape),
  `a_world_too_big_for_the_importer_is_refused_by_the_packer_with_the_importers_message` and
  `one_just_inside_the_importers_budget_packs_and_imports`,

  `the_live_digest_covers_the_keep` (as field 64's test does: blocks and plaque rows held fixed, the digest changes
  when only a binding changes and when only a stored body changes),
  `a_checkpoint_binds_the_keep` (the `save_fields!` row; restore succeeds with the checkpoint's own records and
  `world.dat`, and on the server it returns a player-built plaque resolves through `body_for` to the award taken
  before the checkpoint, and is refused without changing anything when `world.dat` is a newer one with another keep),
  `leaving_a_world_empties_the_keep` (enter another world at the same coordinates).
- The whole file: no test and no code (decision 5); the docs step adds the known-debt entry.
  `the_keeps_payloads_cannot_pass_the_share_in_a_keeping_session` sums the deflated payloads, the quantity
  admission counts, against 12 MiB at a full keep, and states the encoded field's overhead apart from it (32
  bytes and a length for each body, the two collection lengths, and the plaque rows).
- Price: `a_copy_is_priced_at_the_plaques_cell_not_the_takers` (the taker reaches the plaque across a Place edge,
  in both directions; the drawn quote and the debit agree), `a_copy_is_free_where_wood_is_free_and_costs_one_outside`,
  `a_copy_costs_one_where_stone_is_free_and_wood_is_not` (a live Survival Place whose Wood has slipped while its
  Stone is still Plentiful: the quote is one paper and one paper is taken),
  `a_copy_costs_one_at_a_plaque_whose_places_hearth_has_been_broken` (a founded Place that qualified for free Wood;
  its Hearth is broken while the plaque stands; before the removed record expires the window quotes one paper
  and one is taken; and the opposite case in the same fixture: a qualifying **village**, whose Hearth is broken
  while Life, the Wood rung and the plaque are held as they were: a village stands without its Hearth, so the
  window still reads "Free here" and a copy is awarded with the paper stack untouched),
  `a_copy_costs_one_in_a_place_that_has_gone_quiet_with_wood_still_plentiful` (the rung, the pace and the plaque
  held fixed, Life dropped below 450: free Wood needs a live Place as well as the latch, so the window quotes one
  paper and one is taken),
  `a_copy_in_a_survival_world_costs_one_at_pace_zero_and_under_no_lend`,
  `a_copy_is_free_in_a_creative_world_at_any_pace_and_under_no_lend`,
  `a_seat_with_no_paper_anywhere_takes_a_free_copy` (**local GPU**: bag, off-hand, grid and cursor all empty of
  paper, in Creative and in a Survival Place where Wood is free: the button is enabled and one Plan is awarded;
  the same Survival seat at a plaque outside the free area gets `NoPaper`),
  `a_seat_shown_one_paper_takes_the_copy_free_at_the_first_press_when_the_price_has_fallen` (no debit, no refusal).
- Taking a copy: `a_local_seat_takes_a_copy_and_pays_one_paper` (paper only in the grid, only on the cursor, only
  in the off-hand, each; with two paper stacks the selected slot's goes first; with paper in the grid and on the
  cursor the grid's goes and the crafting result is recomputed; with paper in two grid cells the earlier in
  row-major order goes, and the grid and its result are asserted exactly; with paper in an unselected bag slot,
  in the off-hand and in a live recipe on the grid, two purchases take the bag's and then the off-hand's, and
  the grid and its result are untouched through both; with a restored zero-count paper stack in the selected
  slot and nothing else the quote says "You need Blueprint Paper" and the press is `NoPaper`, and with one real
  sheet in the off-hand as well that sheet is the one taken; with a zero-count stack in the **off-hand** and one
  real sheet on the grid, the grid's sheet is taken, its crafting result recomputed and the off-hand left as it
  was; and with the selected slot 0 empty of paper and two sheets each in slots 2 and 10, one copy leaves one
  sheet in slot 2 and both in slot 10: the bag is searched in ascending slot order),
  `a_seat_shown_free_here_is_not_charged_when_wood_stops_being_free_before_the_press` (through the real window,
  pointer and controller: `LookAgain`, nothing taken, the line redraws, the next press pays one),
  `a_click_begun_on_one_quote_and_released_on_another_buys_nothing` (**local GPU**, two cases run apart, each a
  pointer down, a redraw and a release over the same button: the price rises from free to one paper with the
  design unchanged; and design B replaces design A at an unchanged price; each gives `LookAgain` with the paper
  and the inventory untouched, and a fresh click buys what is then shown; a price that fell between down and up
  is still taken free),
  `a_seat_shown_one_design_is_not_sold_another_built_over_the_plaque_before_the_press` (design B finishes at the
  cell at the same price while the window shows A; A and B have distinct markers and are chosen to draw the same
  two-word name; pointer and controller: the first press takes nothing and redraws B's lineage, the next buys B),
  `a_full_bag_whose_only_paper_is_one_sheet_still_has_no_room` (a paid plaque; the bag is full and the selected
  stack is a single sheet, so paying would empty a slot: the quote reads "Make room for the Plan first", a
  direct purchase is `NoRoom`, the sheet stays, and the award is still absent from the Plan store: room is
  judged before payment, on the bag as it is),
  `a_copy_changes_nothing_unless_every_check_passes` (each refusal in turn: the whole window is compared; the
  plaque is of a design the seat has never held, and after the window has drawn its quote and the copy has been
  refused for no room and for no paper, the award's marker still does not resolve in the seat's Plan store),
  `a_copy_whose_store_write_fails_takes_nothing_and_the_retry_takes_one_paper_for_one_plan` (native; then the
  host's save with a bound personal record goes through),
  `a_seat_that_died_or_stepped_out_of_reach_or_lost_the_plaque_since_it_opened_the_window_takes_nothing`,
  `a_seat_that_has_turned_away_takes_nothing_until_it_looks_back` (**local GPU**: a controller seat, standing
  still with a clear line; it turns the camera away with the window open and presses A: paper and inventory
  unchanged; it turns back and one press buys one copy),
  `a_wall_placed_between_the_seat_and_the_plaque_stops_the_copy_until_it_is_removed` (**local GPU**: another seat
  places stone on the line while the window is open; the plaque, the price and the held item are unchanged),
  `a_seat_holding_a_reach_claw_copies_from_the_plaque_it_could_open_and_not_after_putting_the_claw_away` (**local
  GPU**: a plaque face 6.75 blocks off, its centre 7.25, the seat standing still: the ray that opens the window
  reaches the face, and a check on the distance to the centre would not),
  `a_second_seat_in_the_web_build_is_not_offered_a_copy` (`plan_copy::offered` for each seat and target; on native
  every seat is; and `take_local` called for a seat that is not offered, with paper, room and a bound plaque in
  reach, takes nothing: the refusal is in the action, so controller A cannot go round a button that is not
  drawn), `a_guest_who_may_not_edit_there_still_takes_a_copy` (**local GPU**, split-screen: seat one builds in its own
  Plot inside its own Place; seat two is an ordinary Survival guest whom the engine's edit check refuses at that
  cell, shown first; seat two then buys through its own plaque window: its paper is debited and it holds the
  award), `a_spectator_sees_the_lineage_and_cannot_take_a_copy_and_an_adventure_seat_can` (the Spectator's window has no
  button and a direct `take_local` leaves its inventory as it was, with paper carried and in a free place),
  `a_copy_is_not_a_master` (taken from a Master-built and a Licence-built player plaque, from a village plaque
  generated after the keep, and from an old village plaque bound by the migration: a vendor in Master mode refuses a direct
  deposit of any of the four and none is offered as a Save As parent; all build; and with a capture dialog open
  on a matching Master, the seat swaps a plaque copy into that Master's slot before Confirm: on the next redraw
  the "derived from" checkbox is gone, and the new capture does not inherit the copy's lineage; the vendor's
  mode-switch gap is not exercised: it is recorded, not changed),
  `the_plaque_window_takes_a_copy_on_each_routing` (**local GPU**: standalone, `--solo-hosted`, and the owner's
  own seat on a host that is lending to a real joiner, which must get the lineage window with its button and not
  the joined seat's small one; a two-world host's seat gets the lineage and the asleep line; an egui pointer press and release on the drawn button through the pointer harness, `test_game_harness.rs:4719`, not a
  substituted outcome; a disabled button pressed the same way does nothing; a finished build that was not keepable, and a
  **hand-placed Mason's Mark** with no row, each open a window that stays open, shows the "not kept" line and no
  button, and recaptures the cursor on Close),
  `the_copy_button_is_reachable_under_a_thirty_two_link_lineage_on_a_split_viewport` (**local GPU**),
  `seat_two_takes_a_copy_with_its_own_controller_while_seat_one_plays` (**local GPU**: two seats that each own a
  controller, `pad_for_test` for both; with seat two's plaque window open, seat one's A neither buys nor closes
  it and seat one's B does not close it; seat two's A debits seat two alone; seat two's B closes the window,
  crafting does not open, and seat one never lost its input),
  `one_pad_shared_by_two_seats_after_a_seat_is_removed_acts_for_the_lower_seat_only` (**local GPU**: three
  controller seats, pad 0 disconnected, seat one removed from the pause menu, so the engine names pad 1 for both
  remaining seats; with both plaque windows open one A buys one copy for the lower seat and one B closes only
  its window; and with **only the higher seat's** plaque open, A and B on the shared pad leave that window open
  and its inventory untouched while the lower seat plays on),
  `a_pointer_press_takes_a_copy_only_in_seat_zeros_window` (**local GPU**: both seats' plaques open, the cursor
  released: a press on seat two's button changes nothing and a press on seat two's Close leaves its window open; on a
  legacy plaque with a named author and tips enabled, a press on seat two's visible tip control fires no tip
  outcome, and the same control in seat zero's window does; a press
  on seat zero's button buys for seat zero; seat two then buys with its own pad and closes with its own B; after seat two's window has closed the cursor
  is **still released**, and seat zero buys through its own still-open window with the mouse: only seat 0's
  close recaptures the pointer),
  `the_plaque_window_lies_inside_an_offset_seat_at_half_and_double_scale` (**local GPU**: at
  `pixels_per_point` 0.5 and 2.0, the button, its price line and Close are inside the second seat's bounds),
  `a_held_across_frames_buys_one_copy` (**local GPU**: room and paper for two; A held for several drawn frames
  buys exactly one; released and pressed again, a second),
  `a_on_the_first_pad_takes_a_copy_for_a_solo_keyboard_seat_and_makes_no_second_seat` (**local GPU**:
  `p1_gamepad` unset, standalone and `--solo-hosted`: the seat count stays one and one copy is taken),
  `a_on_another_pad_still_joins_a_second_player_while_a_plaque_is_open` (**local GPU**: seat one owns pad 0 and
  has its plaque open; A on pad 1 seats player two, the plaque stays open and no copy is bought),
  `the_plaque_button_reads_free_here_in_a_free_wood_place_and_in_creative` (**local GPU**),
  `a_joined_seats_plaque_window_is_the_small_one_and_sends_nothing` (**local GPU**, Mirror and Strict, on a
  player-built plaque and on a village plaque the joiner generated itself: both lines, no button; controller A
  and a pointer press where the button would be change nothing: the whole window is compared, no packet leaves,
  the session stays; the cursor is recaptured on Close and on Escape).
- Licence: `no_window_draws_a_licence` (**local GPU**: Inspect, a real chain row and the capture dialog are drawn
  and their shapes hold no licence label, while Inspect still shows the Plan's three sizes and its block count
  and a legacy chain row still shows its own ancestor's author, a distinct npub, beside that row's tip control; with **both** the world's and the device's `has_seen_license_onboarding` false, a first capture
  entered through the game driver opens the naming dialog at once, with nothing to dismiss first), `a_new_capture_carries_the_default_licence_whatever_the_slot_last_chose`,
  `an_existing_plans_marker_is_unchanged`, `generated_villages_are_unchanged` (the existing village digests).
- The wire is untouched: `protocol` passes with no pin moved, and tag 81 is still unknown.
- Lints and the rest: `copy_lint`, `tick_determinism`, `joiner_refusals`, clippy `-D warnings`, the wasm32 library
  check, the forbidden-symbol scan (no new entry), an independent review of the finished diff, `./check.sh` green
  on the local merge.
- The tester sheet has one web step, since no test runs the web build's windows: in the browser, build, take a
  copy from the plaque of a design the tester **captured themselves** (not a shipped Plan, which the migration
  could serve from the registry alone), **wait for the world to be saved** (closing or reloading a tab does not save; use the game's own save and see
  it complete), reload the page, open the world, **check that the first copy and the paper left are as they
  were**, and only then take a **second** copy from that same plaque (a Plan in the bag is saved whole, so only a
  fresh copy shows the keep was saved) and build from it. A second controller's player in the browser, given paper, bag room and the same plaque in reach, sees no copy
  button, and pressing A on their own controller leaves their paper and their Plans exactly as they were.

#### As built (S6a), 2026-11-25

Built on `tier3-s6` in the steps F1a, F1b, F2a, F2b, F3a, F3b, F3c, then two rounds of independent diff review (F4, F4b,
F5). No wire change: `PROTOCOL_VERSION` stays 105 and no packet, `ItemAction` or `ItemNote` was added. The save is
`WORLD_SAVE_FIELD_COUNT` 65 and format 77 (`FOOTER_FIELD_COUNTS` gains `(77, [65])`; layout revision stays 12 because no
block was added). A footer-76 save still loads (its field 65 is absent, so it counts as "not migrated yet", decision 6) and
a footer-78 save is refused as newer. The decisions above were built as written except where this note says otherwise.
The global "web taster" line (Global constraints) already names S6b, not S6, and stays so: S6a compiles for the web.

**Where the code differs from the text above**

- **Names and places.** The design hash is `plan_wash::design_hash`, not `plan::design_hash` (B §3.2 writes the
  latter): `SHA-256("AxeNStax/plan-design/v1" || version || width || depth || height ||` each cell as `rx, ry, rz, block id`
  (little-endian `u16`) in stored order), no length prefix. S11 reuses it. `feast::two_words(a, b)` takes the low four bits
  of each byte (16 x 16 = 256 names); a washed Plan's title is `two_words(design_hash[0], design_hash[1])` and each link's
  name `two_words(plan_hash[0], plan_hash[1])`. Deflate is raw deflate (`plan_keep::deflate`, `inflate_bounded`).
- **Roles.** `KeepRole { Keeps, Off, Asleep }` is fixed by `GameState::fix_keep_role` when a world is entered and right
  after a host attaches its server; `HostedServer::start_inner` sets `Asleep` for an owning server with local seats. A
  `--no-lend` host started while a world is already open puts it to sleep mid-session, and hosting stopping does not wake it:
  it stays asleep until the world is entered again (pinned by `game_harness_a_no_lend_hosts_own_world_sleeps_until_it_is_entered_again`).
- **The `set_block` rule and the sweep** are as written (`World::set_block`, outside the `edit` guard; `plan_keep::sweep` in
  `places::mill::tick` after `works::sweep`).
- **Admission.** `plan::start_admitted_build` asks `would_fit` and then starts; `choose_auto_build` calls it. The commission's
  Confirm moved out of `game_loop.rs` into `builder::confirm_commission` (site, admission, lock, fee, attach, in that
  order). A design that is not sound is admitted and counts nothing and binds nothing (the zero-cell legacy Plan);
  `DesignTooLong` is only for a sound award whose encoding passes 1 MiB (settled after F1b; the text of decision 5 already
  says so).
- **Migration** is conservative: `shipped_rows()` leaves out a row with an empty chain and a row two shipped Plans with
  different awards would share. No shipped Plan has either today (all 21 have a chain), so nothing changes in practice.
- **Field 65** is `SavedPlanKeep { bodies: Vec<SavedKeptPlan { marker, body }>, plaques: Vec<SavedPlaquePlan { x, y, z,
  marker, generated }> }`, `body` read through serde's byte-buffer path (`plan_keep_save::blob`). On save, a world that
  `Keeps` writes `Some` always; a world restored `Asleep` writes back what it loaded; `Off` (a joined client) writes
  `None`. In memory `PlanKeep` holds the deflated bytes only; `PlanKeep::carried` holds the asleep field.
- **Washed at rest (changed in review round 2; decision 2's "On load, structure only, with no body decoded" no longer
  holds).** One function, `plan_keep_save::wash`, runs at every world open (`restore`, which every open reaches through
  `save::apply_world_save_state`: native `load_world`, the autosave open, the web open), in
  `world_archive::unpack_world_for_import` (one funnel for `.axeworld`, `.axeprofile` and the web file import) and in the
  handover receiver before it writes (`import::receive_world_data`). It keeps the later blob of a repeated marker and the
  later row of a repeated plaque cell, checks each body as at use (`plan_copy::checked`), and drops a failing body with every
  binding naming it. It only drops: a clean world is written byte for byte, and an `Asleep` world saves back its field byte
  for byte only when nothing was dropped. Since review round 3 it also runs in `personal_adapter::write_world_snapshot`, the
  personal-record write at open (the loaded snapshot written back with only `local_personal` changed). **Session decision
  D9 (review round 3):** the engine never offers, copies, exports or hands over a kept body it has not checked, and never
  writes an identity into field 65 itself (every insert goes through `plan_keep::bind`'s keepable check, `install_built`'s
  wash, or `restore` after the wash). Bytes already at rest in a `world.dat` file are a file-moving limit: they stay until
  the engine's next successful save of that world, and the console moves files byte for byte. A kept body's 32-byte lineage
  hashes are kept by the wash (S11 rebuilds chain hashes on admission). Field 65 is new in S6a, so no released build holds
  one. Review round 3's findings 2 (an import already Activated before the upgrade is promoted without the receiver wash)
  and 5 (a public key standing as a link's `plan_hash`) are not changed in code.
  Cost: each kept body is inflated (bounded at 1 MiB) and hashed once per open. The test that replaced
  `load_decodes_no_kept_body` is `a_world_open_washes_every_kept_body`.
- **Export** is `plan_keep_save::rewrite_for_export` (the wash, then each passing body written again from its decoded
  form) after the author preflight `keep_names_an_author` (each blob inflated under `MAX_PRIVATE_BODY_BYTES`, 16 MiB, decoded
  without the marker check); a repeated cell is resolved before a failing body is dropped, so a cell is unbound and never
  handed back to an earlier row. The raw browser download `exportWorld` in `world_store.js` had no caller and was removed.
- **Handover.** The packer runs the importer's bounded decode on `world.dat` and refuses, with the importer's message,
  what the importer would refuse. `pack_snapshot` washes the snapshot's field 65 first and `pack_parts` refuses a keep that
  is not washed (`plan_keep_save::is_washed`), so a handover never carries a kept body that names an author. The import
  receipt is **v2** (`import-receipt/v2`, transform version 2) and binds the hash of `world.dat` as written. On every
  verify, `verify_receipt` derives the expected file again from the signed member
  in the import's `archive.tar.gz` (`import::derived_world_dat`: the tar walked in manifest order under the extractor's
  bound, the member's digest checked, then the receiver's own transform, `washed_world_dat`) and requires both copies to
  hash to it (review round 3, finding 3: the derive branch, since `archive.tar.gz` is in the import folder at every point
  the verifier runs, recovery included). It never accepts the signed member's own bytes when they differ from that
  transform (F6 review, finding 1: an older sender's unwashed member left in both copies with a consistent local receipt
  is refused); when the wash drops nothing the two are the same bytes. The importer-budget
  tests fill the budget with real full-size awards, since a filler blob is now washed away.
- **Taking a copy.** `plan_copy::take_local` checks in this order: may take (alive, not a Spectator, offered) -> reach ->
  block -> the plaque's lineage row -> `body_for` -> the body's marker against the one shown (`LookAgain`) -> room -> price
  (shown free but now paid is `LookAgain`; a price that fell is taken free) -> a stack of at least one paper -> the store
  write (`NotSaved`) -> debit -> the Plan into the bag. A plaque that became air since the window opened is `NotThatBlock`,
  not `OutOfReach` (the reach ray stops at the target cell, `raycast::reaches`). A plaque with no lineage row is `NotKept`
  and sells nothing. `quote` makes the press's own body check and drops a failing body with every binding sharing it, and caches
  a pass per marker (`PlanKeep::verified`); the admission's size cache is per session (`PlanKeep::costs`).
- **The window.** The window buys only what it painted: `PlayerSlot::plaque_drawn` is the live button drawn in the last
  frame, and the A press and a one-frame click submit that, never the current frame's offer; a pointer press is recorded only on its
  down edge. The window never closes by itself when its plaque is gone, the seat dies or walks off: it shows "This Plan
  was not kept here." (or the refusal) and Close. Close, B, Escape and `close_hud_dialogs_for_freeze` all go through
  `PlayerSlot::close_plaque`. New driver code is in `plaque_game.rs`, and `plan_copy.rs` lost its `allow(dead_code)` once the window called it.
- **The licence.** The capture picker, the first-time licence screen, the Inspect line's licence fragment, each chain row's
  licence fragment and the procgen filter are gone, as decision 11 says. `WorldMeta` and the graphics file still
  carry `has_seen_license_onboarding` (it is serialised), and `last_chosen_license` stays in the slot, unread, with an
  `#[allow(dead_code)]`.
- **Save As recheck (decision 1).** Built in `game_loop.rs` at display and at commit: the parent is resolved only if the
  slot's Plan `is_master`.
- **Browser open.** Both wasm open branches now call `apply_world_rules(&meta)` instead of copying rule fields by hand,
  which had left out the pace (found in review round 1; checked by a source lint and the wasm compile, since the native
  harness cannot reach those branches).
- **The worldgen golden moved once with no version bump** (Spec 02, "Tier 3 S6a moved the hash with no version bump, once").
- **Tests.** Renames: `load_decodes_no_kept_body` became `a_world_open_washes_every_kept_body`; S5's
  `a_world_written_now_is_footer_76_and_a_footer_75_save_still_loads` became `a_footer_75_save_written_back_since_footer_76_still_loads`
  and `a_footer_77_save_is_refused_as_newer` became `a_footer_one_past_this_builds_is_refused_as_newer` (it now pins 78).
  Added beyond the list above: the source lints `every_capture_builder_writes_the_keep` and
  `the_browser_open_takes_the_world_rules_the_native_entry_takes`, and the review-round tests named in the step notes.
  The plan's `no_window_draws_a_licence` is `game_harness_no_window_draws_a_licence`.
- **Not done, or done in part:** `a_copy_is_not_a_master`'s vendor leg calls `vendor::plan_listing_allowed` and not the
  game's `OwnerSlotDeposit` path (GPU only); the guest test installs the plaque as a finished build leaves it and does
  not build by real ticks; the pointer legs of the design-swap and free-Wood GPU tests assert the `LookAgain` toast (its
  wall-clock life), and only the controller leg asserts the bag and the redrawn offer; the joined test's Escape is the
  arm's own calls, not the key. A press whose button vanishes for a frame and returns under a held pointer is re-recorded
  under the new quote by egui's `is_pointer_button_down_on` and the release buys that one (existing behaviour, not changed).
- **`game_harness_a_two_world_hosts_keep_sleeps` stays `#[ignore]`.** On a `--no-lend` host, a build that the host's own
  world finishes never reaches the owning server's copy, so the next receive sets the host's plaque cell back to air (its
  binding and lineage row go with it). Diagnosed by diff, not by a run on the base: S6a changes neither construction
  completion's block writes nor the loopback; the air comes from the owning server's second copy, which never saw the
  build: the documented `--no-lend` split. The in-crate owning-server leg, `a_two_world_hosts_keep_sleeps`, is green. It is
  recorded in `CLAUDE.md`'s `--no-lend` debt entry.

**Known limits added by the build** (beside decision 13, which stands; B §10 and the Tier 3 spec §15 carry both):

- A kept Plan's 32-byte lineage hashes survive the wash, as every Plan's do (S11 rebuilds chain hashes when a Plan file or a
  folio draw is admitted).
- Bytes already at rest in a `world.dat` file are a file-moving limit (D9): they stay until the engine's next successful
  save of that world, and the console moves the operator's own world files byte for byte. Field 65 is new in S6a, so no
  released build holds one.
- The handover receiver's `archive.tar.gz` holds the sender's raw checkpoint until promotion removes the import (or an
  abandoned import is discarded). It is not a world's keep, and it is now kept on purpose: the receipt verifier derives
  the washed `world.dat` from it.
- The import receipt is v2: an import in flight across the upgrade (a v1 receipt on disk) no longer verifies, and that
  handover restarts. A later change to the encoder or the wash also fails such an import closed (the derivation no longer
  matches), and it restarts.
- An import already Activated by an older receiver before the upgrade is promoted without the receiver wash (review
  round 3, finding 2); its keep is washed at the world's first open and leaves the file at the next save.
- A world whose `world.dat` passes 64 MiB is not reopened by a dedicated server or a host (decision 5): `CLAUDE.md`'s known
  debt, trigger "before a release that carries S6a to dedicated operators, or the first report".
- `retained.rs` reads `working/world.dat` with the member length as its limit: safe, because the wash only shortens it.
- The plaque window's offer is recorded as drawn when egui paints it, not when the GPU presents it. If surface
  acquisition fails on the first painted frame, an A press on the next frame buys the offer that frame would have shown,
  and `LookAgain` still refuses an offer that has changed since.
- The joined-seat packet test holds the frame clock still by moving `last_tick` an hour ahead, so a process paused for
  longer than that (a debugger, say) can see one extra input.

**Checks the steps ran** (filters, clippy `-D warnings`, the wasm `cargo check --lib`, local GPU tests by name, and one
mutation per new rule, each killed): in the step notes, which are working notes and not in the repository. The merge's
`./check.sh` and the owner's session are separate from them.

#### S6b-1 as built (2026-12-04, branch `tier3-s6b1`, protocol 111)

S6b is split. **S6b-1** is a joined Mirror seat 0's unmarked copy; **S6b-2** is uploads, a joiner's auto-build and
marked joined copies. The sketch's "carrier first" order is superseded (owner, 2026-12-03): the take is one numbered
window event plus the grant at the next one, so no new carrier was needed. Plan: `s6b1-plan-final.md` (working notes,
not in the repository). Wire: Spec 04 §4.2j; window: Spec 05 §16.13; limits: B §10.

| Allocation | Value |
|---|---|
| Protocol | 111 |
| Packet | 81 `PlanBody` (request 16 bytes, ack 6 bytes, told apart by length; head, chunk, none) |
| `ItemAction` | 17 `PlanCopy` |
| `ItemNote` | 34 `LookAgain` |
| Save | none (nothing of a read, offer or record is saved) |

Constants: `CHUNK` 16 384, `MAX_BODY` 1 MiB, `MAX_CHUNKS` 64, `PLAN_WINDOW_BYTES` two chunks, `QUEUE_HEADROOM` 256 KiB,
`HOST_BYTES_IN_FLIGHT` 2 MiB, `SEAT_CHUNKS_PER_TICK` 4, `HOST_CHUNKS_PER_TICK` 8, `PREPARE_PER_TICK` 1, `READS_DEEP`
6, `READ_REFILL_TICKS` 200, `SEND_DEADLINE_TICKS` and `OFFER_LIFE_TICKS` 600, `CHUNK_GAP_TICKS` 200,
`READ_TIMEOUT_TICKS` 600, `MAX_LAPSED_RECORDS` 4, `MAX_SENT_PINS` 8, `COPY_RECORD_TICKS` 1 200 (fix round 2: `MAX_UNCONFIRMED_BODIES` is gone).

Where the build differs from its plan:
1. Transports that cannot tell their queue (the in-process channel, Fray) are paced by the credit window and the
   per-tick caps; a Keep's pipe reports its one shared queue. QUIC and WebSocket report theirs.
2. The host budget test uses six readers (six bodies already pass 2 MiB), not 64.
3. `TooLarge` is tested at unit level with injected limits and with a fixture whose canonical copy outgrows a kept
   body under 1 MiB.
4. The handover freeze is tested directly and through a lent world.
5. Any new read spends the seat's offer, including one answered `Busy` or `NotNow`.
6. A new life ends a send or offer with `None { NotNow }`; a new connection drops it without a word.
7. Protocol pins outside the slice's own tests (and the park goldens) moved to 111.
8. The independent review of B1 to B3 added: the two-chunk credit window with a 6-byte ack (owner, 2026-12-04, instead of
   a Fray queue accessor, which stays later hardening and an owner call); the freeze keeping read numbers and
   buckets; a held refusal for the current read only; the WebSocket writer giving back a dropped frame's charge; a
   rebound plaque judged by canonical marker and a free quote rechecked each tick and at the take; and the encoded
   size bounded before encoding.

#### S6b sketch: the exchange carrier, a joined seat's copy, uploads, a joiner's auto-build (needs its own evidence pass and review)

- **The carrier first.** One numbered exchange that takes items and grants or starts something in return, applied
  alike by the client and the authority, with no believed path, in Mirror and in Strict; admitted to the result
  outbox, replayed and superseded like any typed result; provisional until the client acknowledges it, so that a
  save, a departure, a death or a shutdown taken between its halves shows it as not having happened, slot for
  slot. The quest result (`hosted_server/quests.rs`) is the pattern to study. Rounds 2 to 6 of the S6 review
  (`reviews/s6-plan-review-2.md` to `-6.md`) are the list of what it must survive.
- **A joined seat's copy** on that carrier: `ItemAction::PlanCopy { source: PlanSource::Plaque { .. }, free,
  hotbar_slot }`, the body on `PacketType::PlanBody = 81` bound to the request and to its grant (in chunks up to
  S6a's 1 MiB bound on a kept body, not the 256 KiB B §2 first gave), the price the
  client saw carried in the request, the client's open-copy record and staged body, as worked out in
  `reviews/s6-plan-v6.md` decisions 10 to 13. S6a's small window then gains the button.
- **Uploads and a joiner's auto-build.** `ItemAction::PlanBuild`; the client uploads the washed body (work and
  storage limits set per attempt, not only per completed body); the authority admits it through S6a's
  `would_fit`, validates placement, checks the quote and takes the materials on the carrier; `JOINED_AUTO_BUILD_TOAST`
  and its three test sites are rewritten; `a_joiner_can_auto_build_once_the_host_holds_the_body`,
  `anyone_admitted_can_take_a_copy_from_a_plaque` and `a_wrong_marker_upload_is_closed_and_counted` (B §9).
- S6a leaves S6b a keep keyed by washed marker, a wash function, an admission function, a payment order and a
  price predicate; nothing in S6a has to change for it.

**From S11 (S11 is built; these are the joined-player parts it left, B §3 "As built (S11)").**
- (a) The authority records a joiner's maker row only from the body uploaded **at that joiner's own capture**. An upload
  of a held or file Plan never credits the uploader.
- (b) "Drawn here by" and "holds this mark" reach a joined viewer through S6b's plaque view (plaque rows never reach a
  joiner today; `plan_claim::maker_lines_for` and the shown-name rules are ready to be called).
- (c) The joined "Open a Plan file": the body is uploaded and the host's `plans_from_outside` and refused marks decide.
  S11 built the gate to call (`plans_from_outside::Outside::check` with `Who { contact: Some(tier) }`, run before the paper
  is taken); S6b resolves the joiner's tier from the host's contacts and calls it at the upload. The dedicated server reads
  no `refused-marks.txt` yet; S6b wires that reader (`refused_marks::Kept`).
- (d) The joined "Show this is mine" request and reply: S11 built the three halves (`plan_claim::challenge`, `sign`,
  `accept`); S6b puts the wire between them, with the joiner's verified key as the claimant.
- (e) **The authority checks a joiner's reported capture against its own world** (the cells must be what that area holds;
  today the server mirrors a client's mint even when its checks disagree, `hosted_server.rs:3139-3154`), with the test
  `reporting_a_held_plan_as_a_capture_never_writes_a_maker_row`. T11's bounded scan belongs here too.
- **m4 (review of S11, deferred).** A claim's design hash is checked against the mark's row: in `plan_claim::challenge`,
  when a `plan_marks` row exists for the mark, require `row.design_hash == design_hash` before `accept` records
  `holds[mark]`. In S11 the caller reads the hash from the body it holds, so a local claim cannot name another design's
  row; under S6b's wire a joiner's claim could. Add a test that a claim naming another design's row is refused.

#### Corrections to B §2 and the plan's tables (made with this revision, 2026-11-24)

B §2: bodies are kept in world state (field 65), washed and deflated, bound to plaque cells, with decision 5's
12 MiB share applied where a build begins, not in `plan_store/` with an LRU; the source is the plaque (later the
Library), not a laid blueprint; the price rules of decision 8 (Creative is free); `PlanLicense` is read by
nothing; **S6a is local seats only**, and the joined copy, tag 81, `ItemAction::PlanCopy`, uploads with their
limits and strikes, and joiner auto-build are S6b; the Work Plaque's button belongs to S9; the limits of decision
13. B §3.5 gains: a copy taken inside a world is washed too. B §9's three S6 tests move to S6b.
Plan tables: S6 becomes S6a ("field 65 `plan_keep`, save footer at merge, no wire change") and S6b ("packet 81,
`ItemAction::PlanCopy` and `PlanBuild`, protocol at merge"); the reserved `WorldSave` fields of S8, S9, S11 and
S12 each move up by one, **in the plan's table and in the specs that repeat them** (W §11's blimp and Works
fields, T §11.2's Works reference, B §3's `plan_makers` and `plan_marks`, B §5's gates), and the allocation table
says that a `WorldSave` field's number is its merge position: a slice that lands before S6a takes 65 and S6a the
next; S7 depends on S5 for local seats and on S6b for joiners (local seats built 2026-12-03); S11 depends on S6a for its marks and files and on S6b for the one operation B §3.3
gives a joined player (opening a Plan file uploads its body for the host to decide), which S11 either waits for
or leaves out of its first merge by its own decision; S18 depends on S6b; the global "web taster" line names S6b.
The joiner rule gains: a joined seat cannot take a copy until S6b. Owner calls to list in the plan's "Owner
calls": whether a copied Plan may be a Save As parent (default no); the washed two-word name (default yes); the
12 MiB share.

### S7. Crews
- [x] Local seats (2026-12-03, T §8 as built): the grant at a seat's Auto start, the pace read, the scrubs, the restore
      filter, the panel line and toast, dust and hammer motes. Joined Crews: a joiner's S6b-2 Plan build is granted by the same rule (2026-12-08).
- [x] (as built, local and joined) The crew flag as a row in field 64's `crews` list (reserved in S1; `ConstructionAnchorData` must not grow);
      pace 4, never scaled by head count; free-class cells per T §6.2's Plan-build rule; villager site animation
      where villagers exist; works with none on a dedicated server.

### S8. Gas Works and the blimp (split: S8a the Gas Works, S8b the blimp)
- [x] **S8a (2026-12-03, branch `tier3-s8a`):** block 388 and the Air rung, device tag 18, record kind 3, rest while
      full, the restore clamps, ask 12 live; revision 16 / footer 84, protocol 110. W §1 "As built (S8a)".
- [ ] **Verify first:** whether a body in a riding seat may place and break blocks. If not, add a seat kind that
      allows edits before anything else in this slice.
- [ ] (S8b) The Mast block (id at its merge) and the three winches.
- [ ] `EntityKind::Blimp`, rigs, reach (convex hull), target and parking, `SimSystem::Blimps`, the next free
      `WorldSave` field (66 is `plan_makers`).
- [ ] The seat: clip on, line length and swing, line stops at solid cells, no fall damage while clipped; the
      authority pins the body; the joiner speed check is satisfied because the body is a seat.
- [ ] Rigging (Platform, Hoist, Lantern). Storm behaviour for each winch; adrift, tangled, re-float.
- [ ] Coming down when `air` is lost and floating again.
- [ ] Client: lines, hull map, entity mirror.

### S9. Great Works and the Lighthouse
- [x] `works/` engine: JSON definitions, `works_lint`, the four step kinds, `SimSystem::Works`, `WorldSave` field 69.
- [x] Blocks 389 to 392 (388 is the Gas Works); the Site Board row; the Foundation Stone window. (The two-sizes
      statement is not shown in the window: the S9-4 fix round took it out, and it has not come back.)
- [x] The two-size engine rule (W §3.5): the villager-hand allowance for `Keystones` and `Raise` (one hand a living
      day, at most `count - 1 - used` and `hands - 1`, never more than half of a step for a full Work), the lesser
      and full outcomes. "Raise it again together" is **deferred** (owner call 7; `RaiseAgain` answers `NotAgain`).
- [x] `gift_lesser` and `gift_full` in every definition, with `works_lint` failing a Work that lacks either; the
      Lighthouse's both sizes (W §3.7).
- [x] The Lighthouse definition and its three bundled stage Plans; the `QuietNights` gift (the halo). The beam is
      **not drawn** (no beam renderer; `beam_blocks` is read by nothing).
- [x] Deed recording, the Work Plaque, thanks, Ribbons, visitors' garlands; export rule.
- [x] "Lent a hand" deed for standing (S2): set when a Build, Keystones or Grown step credits a guest.
- [x] An `docs/authoring/works.md` guide in the shape of the trials guide.
- [x] Joined play (S9-9): packet 85, `ItemAction::Work`, `PlaceView.works`, joined holds, thanks, Ribbons and
      garlands, `DiedOf.kept_at_hearth`, halo interest. Joiners set no Keystone or Cornerstone and start no Work
      (owner calls 10 and 11).
- [ ] The S9 GPU harness tests and the full gate (S9-10c), then the merge.

**Status (2026-12-06): S9-1 to S9-9 are BUILT on branch `tier3-s9`, protocol 111, field 69; the docs and public
copy are written (S9-10b). Left: the S9-10 carry-in (10a), the GPU tests and the full gate (10c), then the merge.
What is built, in short: Spec W §8. (Was, 2026-12-03: S9-1 built, S9-2 onward not.)**

**As built (S9-1).** Blocks 389 `WORK_STONE` (registry `genesis:cornerstone`, shown as the **Cornerstone**: "Foundation
Stone" was already the Construction Anchor's name and `/give foundation_stone`), 390 `WORK_KEYSTONE` (the Keystone),
391 `WORK_PLAQUE` (the Work Plaque) and 392 `RIBBON` (the Ribbon), no new atlas layer. The game has no stone brick, so
both recipes use cobblestone (owner call 9 named stone bricks): the Cornerstone is 4 cobblestone round a Blueprint Paper
(`crafting::WORK_STONE_PATTERN`), the Keystone 4 cobblestone, any dye and a diamond, an amethyst or a copper ingot
(`crafting::WORK_KEYSTONE_PATTERN`, `KEYSTONE_CORES`; never a Satori). Both cards are Building; the catalogue holds 365.
`works::is_work_keyed` (389 to 391) is read by `places::protect::is_cell_keyed`; the guest rule's exemption stays the
Works machines' (`places::works::is_works_block`), so a Cornerstone, Keystone or Work Plaque a player placed in a place
is still under the guest rule. `works::never_an_item` (391, 392) is asked by every item path. The joined toast reads
"Cornerstones and Keystones are set on the host's own screen for now." The Lighthouse is `assets/works/lighthouse.json`
(id 1, Town, high ground 12 above sea, a clear ring of 6; 13 x 13 x 40; the Footing 13 x 13 x 8 at [-6, 0, -6], the Tower
13 x 13 x 24 at [-6, 8, -6] with 4 Keystones in sockets [0, 19, -4], [4, 19, 0], [0, 19, 4], [-4, 19, 0], the Garden of 3
kinds over 24 cells, the Lamp room 13 x 13 x 8 at [-6, 32, -6] raised by 4 hands; the lamp [0, 34, 0], the plaque
[0, 1, 4]; gifts: lesser 3 chunks and a 128-block beam, full 6 and 256), with stage Plans made by
`works::lighthouse_gen`.

#### The S9 plan (final, 2026-12-03)

Final revision of `s9-plan-v2.md` after the second and last independent plan review (in `axenstax-internal/work/tier3/reviews/`:
9 PARTLY / 1 NOT RESOLVED among the round-1 items, 3 new blockers, 4 code checks, 1 minor; REVISE FIRST). Round 1
is the first one, in the same folder. Planning only: no code changed. Code read at `journey-spec` **fe7fdbcf** (worktree
`.claude/worktrees/journey-spec`), the commit round 2 reviewed. Paths are under `game/engine/src/` unless stated.
Spec W = `docs/superpowers/specs/2026-11-15-living-world-tier3-works-and-blimp.md`, Spec T = `...-the-turn.md`.

What changed from v2, in one paragraph. **No joined seat places a Foundation Stone or a Keystone anywhere in S9**
(refused before any debit, no refund grant, no item); so a fresh dedicated server cannot start a Work, and
"Raise it again together" is deferred. **One participant rule** (`works::participant`) decides sockets, holds,
sizing and deeds; the home credit is bound to the world's owner persona (or the first persona to act), so one
person cannot earn twice as Home and as a persona; villager hands are capped at `count - 1 - used`, so the last
socket is never blocked. The **garden** is a funnel-maintained set with a per-entry verified bit (no full-recheck
deadlock), credited to the planter captured **at planting**. A persona is captured with its generation from **one
`binding_at` read**. The fork has **no byte-copy path**. The Keystone judge hands its **exact judged setter** to the
commit. **`/we` is never refused by a Work** (it can only empty or occupy a socket). `fits` works on a **per-Work
reservation** that covers every non-refusable write, with the maximum proven. A Work anchor's **settled cells cost
nothing** at quote, stamp and restore together. **Stop** refunds only to the starter's participant. The standalone
works hook sits **after falling blocks and machines**. The raising **lifts `Place.life`** on the authority. Keep
restore **reconciles Works after the prune**. Packet 85 carries an **opening token**. Thanks store **no name**. The
halo index allows **nine buckets**. `--no-lend` pauses Work anchors in the **machine sweep**. Plaque and Ribbon
get an **authority-only guard** on the joined edit path.

---

#### 0. Owner calls taken by default (override any line)

| # | Call | Default taken | Consequence to know |
|---|---|---|---|
| 1 | Scope order | Local seats and the host first; all joined wire in S9-9 with its own protocol number | Until S9-9 a joiner sees the blocks, can hand-place stage cells (they count in `laid`), and is refused every Work action with "Great Works are raised on the host's own screen for now." |
| 2 | `--no-lend` | No Great Works in a `--no-lend` process (`hosted_server::is_no_lend`, hosted_server.rs:288, the same process-wide switch `copy_is_free` and `free_here` use) | Stone window and Keystone say "Great Works can't be raised while this world is hosted this way." Work anchors are not stamped by either world copy (machine sweep paused). A finished Work's gift still holds. |
| 3 | Garlands | Memory only, for the session. Never saved. Never on the wire as a count. A keyless guest may give one per visit | The plaque may show fewer garlands after a restart. Joiners see a "has garlands" bit, not a number. |
| 4 | Ribbons on export | Export removes Ribbon blocks and records. No inventory or Plan path can make a Ribbon or a Work Plaque | A fork or archive import keeps Ribbon blocks with no record ("A ribbon."). |
| 5 | Fork | Washes field 69 persons as S11 washes maker marks, in both `world.dat` and `autosave/world.dat`, always by re-encoding. Keeps blocks, stage, step and filled sockets | A washed Work under way can continue; credits restart from the fork. |
| 6 | Who is a person | One participant rule (§3): a verified persona key is a person; every unverified local seat is the one home credit, **bound to the world's owner persona** (or, on a world with no owner, to the first verified persona that acts in that Work at a local seat). Home and that persona are the same person | A couch counts as one person. On the owner's world, a different persona signed in at seat 0 is a second person. |
| 7 | Repeat raising | **Deferred out of S9** (was S9-10). With no joined Keystones, only a second local persona could ever swap a hand socket | `RaiseAgain` stays in S9-9's op list, refused `NotNow`, so the later slice needs no wire change. |
| 8 | Tuning numbers | Shape 13 x 13 x 40 in three stages (8, 24, 8); 4 keystones; Raise of 4; Laid at 32 cells; garden 3 kinds over 24 columns; villager hands 1 a world day, at most `count - 1 - used` in the Keystones step and `hands - 1` in the Raise step; at most half of each for a full Work | Guesses for play to correct. Each is one constant or one definition field. |
| 9 | Recipes and name | Foundation Stone = 4 stone bricks + 1 Blueprint Paper. Keystone = 4 stone bricks + 1 dye + 1 gem or copper ingot. Player name "Keystone", code `WORK_KEYSTONE` | As Spec W. |
| 10 | **Joined Keystones and Stones** | **No joined seat (Mirror or Strict) places a Keystone or a Foundation Stone in S9, including after S9-9.** Refused before any debit; Mirror gets no refund grant and no item is created | Joiners lay stage cells by hand, use the plaque, give thanks, hang Ribbons, give garlands and hold the Raise (S9-9). They cannot be a Keystone setter, so **a full Work in S9 needs two persons setting Keystones at the host's own screen** (§3); a host with joiners raises a lesser Work. Protocol 121 is that later slice: Spec W §7. |
| 11 | **Dedicated servers** | **A dedicated server cannot start a Work in S9**: it has no local seat, and joiners cannot place a Foundation Stone | A Work carried to a dedicated server (handover, console upload) shows its state and can be laid by hand up to its Keystones step, where it waits. Protocol 121 lets its people start and finish one: Spec W §7. |

---

#### 1. Numbers (next free at fe7fdbcf; each kept in one constant; final only at merge)

| Thing | Today | S9 takes | Step | Evidence |
|---|---|---|---|---|
| Blocks | last `GAS_WORKS = 388` | 389 Foundation Stone, 390 `WORK_KEYSTONE`, 391 Work Plaque, 392 Ribbon | S9-1 | block.rs:742; build plan allocation table |
| `PROTOCOL_VERSION` | 110 | **111** for the blocks only | S9-1 | protocol.rs:3304; Spec 04 line 5 (addendum) |
| `WorldSave` field | 68 `gates` | **69** `works` | S9-2 | save.rs:487 area |
| Layout revision / footer | 16 / 84 | **17 / 86**, footer row `(86, &[69])` | S9-2 | save_format.rs:184, :212 |
| `SimSystem` | `COUNT = 30`, last `Places` | `Works` at index 30, `COUNT = 31`, lent owner Server, 20-tick | S9-3 | sim_lend.rs:138-215 |
| `EditRefusal` (host-internal) | last `NoRoom` | `WorkLater` (S9-1, for all of S9) | S9-1 | hosted_server.rs:8847, :8889 |
| Crafting cards | 363 | 365 | S9-1 | crafting_catalogue.rs:1857 |
| `PROTOCOL_VERSION` | — | **next free at S9-9's merge** (112 if nothing merges between) | S9-9 | — |
| Packet tag | 80, 82, 83, 84 used; 81 held for S6b | **85** `WorkView`, both ways | S9-9 | protocol.rs:184-202 |
| `ItemAction` | last `Hearth` (16) | **17** `Work { stone, opening, op }` | S9-9 | protocol.rs:1382-1515 |
| `ItemNote` | last `NoSuchGuest = 33` | **34 and up** | S9-9 | item_actions.rs:185 |
| `PlayerEventType::DiedOf` | `{ cause }` | trailing `kept_at_hearth: bool` | S9-9 | protocol.rs:2500 |
| `site_board::Job` | last `Decorate = 11` | none (the Work row is derived) | S9-3 | site_board.rs:36-49 |
| `DEED_LENT_A_HAND` | reserved, no setter | gets its setter | S9-4 | places/standing.rs:258 |
| Key bindings | — | none | — | — |

`EditRefusal::SomeoneElsesKeystone` (v2) is dropped: no joiner Keystone is ever judged in S9.

**Who renumbers.** Merge position decides. The slice that merges second takes the next free number and renumbers
in its own merge commit: the constant, the Spec 04 addendum, the save-format table, the park goldens (precedent:
33b02f9a "the park goldens follow protocol 110"). Known contenders:
- **S6b (lane A).** Holds tag 81. Its draft's `ExchangeResult = 84` is already `GateEntered` (protocol.rs:201),
  so S6b must take another tag. S9-9 takes 85; if S6b merges first and takes 85, S9-9 takes the next.
- **S8g-2 (online grapple), S8b (Mast; `blimps` field).** Whichever lands first takes 111/112 and field 69; S9
  renumbers if it is second.
- **`plan.rs`.** S9 touches six places (§S9-4, §S9-5): a `PlacementRule` parameter on `validate_placement` and
  through `start_build`/`start_quoted_build`; the Work rule in `places::paid_cells` (places/hooks.rs:59);
  `settle_by_standing_bit` (plan.rs:2003) and `presettle_on_restore` (plan.rs:2051) for Work anchors; one
  `works::` call at the top of `complete_build`; one skip line in the stamp loop; one filter in the plaque search.
  S6b-2's joiner auto-build edits the start path. The later merge rebases these lines.

---

#### 2. Corrections to Spec W (applied in the step that builds each)

- Bundled Plans exist: 18 in `assets/registered_plans/`, loaded by `PlanRegistry::load_bundled`
  (plan_registry.rs:233-263). S9 uses the same JSON form and `include_str!`, in its own list, so village procgen never
  samples a Lighthouse stage. (S9-1)
- A finished Plan build counts its design in `plan_builds` (plan.rs:2272-2276) and **may** plant an Architect
  Plaque: it returns with no plaque when the centre is in a foreign Plot or all eight candidate cells are refused
  (plan.rs:2297-2321). The S6a keep is bound only after a plaque is written (plan.rs:2345 area). A Work's stage build
  does none of the three. (S9-4)
- `validate_placement` (plan.rs:2395) checks anchor collision, loaded chunks, flat foundation, an AIR volume and no
  body inside. A Work replaces only the flat check, and lets a cell that already holds its planned block stand. (S9-4)
- A Plan build today charges a settled paid cell: `paid_cells` (places/hooks.rs:59-72) excludes only `free_here`
  cells, the stamp settles a standing paid block by consuming a locked unit (`settle_by_standing_bit`, plan.rs:2003,
  called at :1801, :1808, :1866), and `presettle_on_restore` debits it again at restore (plan.rs:2051-2058). For a
  Work anchor all three change together (§S9-4). Ordinary Plans keep today's rule.
- The authority's Life is block-based (`places/step.rs:234` eases `Place.life` toward the scan's aim);
  `World::note_feast` (world.rs:2499) only queues a client effect. Spec W §3.6's "people surge" on raising day is
  built as a direct lift of `Place.life` (§S9-7) plus the Feast effect.
- Halos are runtime only (places/state.rs:483). `places_save::restore` replaces the table, so the works row restore
  runs after it (save.rs:3646) and the works **reconcile** runs at the end of restore (§S9-2).
- `bloom::kinds` is a public module (bloom/mod.rs:15) with `living_kind` (bloom/kinds.rs:78).
- Spec W's numbers: blocks 389-392; field 69; tag 85; `ItemAction::Work { op: RaiseHold }` (not `WorkRaise`).
- Spec W's `AuthorKey` in deeds becomes `WorkKey` through the participant rule (§3). `sockets_filled` and `hands_used`
  become the socket table and two hand counts. The garland count is not saved. Thanks hold no name.
- Spec W §3.4's held use with a 200-tick window is kept (§S9-7).
- Spec W's joiner Keystones and the joined start of a Work are not in S9 (owner calls 10 and 11).

---

#### 3. Keys, the participant rule, persons and windows

**`WorkKey`** (works/state.rs), the only identity field 69 holds:
- `Npub(String)`: a verified persona. For a local seat: seat 0's persona from the stamp's own binding (below). For a
  joiner: the server's verified npub (`hosted_server::verified_npub`, hosted_server.rs:9005). Validated at decode:
  `npub1`, bech32, 63 bytes.
- `Home`: any local seat without its own verified persona (seat 0 signed out, seats 1-3, every web seat).
- `Someone`: a `Home` carried through a handover. Never a person, never shown by name.
- A joiner with no verified key gets no `WorkKey`: no deed, no hold, no thanks. It may give a garland (call 3).

**The participant rule: one function for every count.** `works::participant(work: &SavedWork, raw: &WorkKey) ->
Option<WorkKey>` returns the canonical key, and **every** place that records or counts a person calls it and
stores only what it returns: the socket judge (S9-5), holds (S9-7), the two-sizes count (S9-7), deeds (all steps),
the `laid` tally (S9-4), the garden planter (S9-6), the thanks giver and receiver (S9-8).
- `Npub(n)` returns `Npub(n)`.
- `Home` returns `Npub(home_as)` when the Work's `home_as` is bound, else `Home`.
- `Someone` and a `Washed` setter return `None`: they fill a socket and are never a person.
- **Binding `home_as`.** At pick: the world's owner persona (`WorldMeta.owner_pubkey`, save.rs:3959, as npub) if it
  has one. Otherwise unbound, and bound the first time a verified persona acts in this Work at a local seat; in that
  same call every `Home` in the Work's rows (setters, deeds, `laid`, `planted`, `grown`, holds, thanks) is rewritten
  to that npub and `rev` is bumped (`works::bind_home`, one function, one borrow; rows are capped so it is bounded).
  Once bound it never changes. So Home and the machine's acting persona are one person for that Work.
- A socket, a hold and a deed are one per participant; distinct persons are distinct `Some` results.
- A second persona signed in at seat 0 on the owner's world is a second person (it is another verified identity,
  as two joiner personas are). Stated in Spec W §3.5 as built.

**Persons, for the two-sizes rule.** Distinct `Some` participants among the Keystone `Person` setters and the counted
Raise holders. Joiners can only be counted as Raise holders in S9 (call 10).

**Capturing a persona (B1).** `persona_bound::Stamp::now` reads the persona (`owner_now`, persona_bound.rs:28) and
the generation (`sign_in_now`, :60) in two reads, so a sign-in between them could mix A's key with B's generation.
S9 adds `persona_bound::Stamp::at(seat) -> (Stamp, Option<String /* npub */>)`, which takes both from **one**
`native_signer::binding_at()` (signet/native_signer.rs:546, one read lock over `generation` and `binding`, :433-436);
web: `(gen 0, None)`; tests: the thread's `sign_in_as` generation plus a test binding. `works/` uses only
`Stamp::at` (a `works_lint` line forbids `Stamp::now` and `current_owner_pubkey` under `works/`). A seat-0 commit runs
inside `native_signer::commit_if_current(what, stamp_generation, |binding| ...)` (native_signer.rs:551, :471-497)
and takes the giver's key from the `binding` that closure is handed, never from another read.

**Local windows and drafts.** The Foundation Stone window, the plaque window (a thanks pick) and an armed Ribbon hold:
```
Holder { stamp: persona_bound::Stamp, key: Option<WorkKey>, opening: u64, visit: u64,
         work: WorkRef { place: PlaceKey, incarnation: u32, id: u8 }, rev: u32 }
```
- `stamp` and `key`: from one `Stamp::at(seat)` at open (key = `Npub` from its binding, else `Home`).
- `opening`: a per-window counter bumped at every open (same-frame close and reopen is a new holder).
- `visit`: `PlanFiles::visit` (plan_file_game.rs:25-36), bumped at every world change.
- `rev`: the Work's runtime `rev`, bumped by every deed, setter, thanks, ribbon, bind, wash and restore.
- Each frame: dropped when `Stamp::at(seat).0 != stamp`, the visit changed, the Work row is gone or its incarnation
  changed, or the seat died. Also dropped at `world_exit::leave_world` (world_exit.rs:568) and
  `reset_for_world_change` (game_loop.rs:3996).
- Every commit re-reads the world and compares `work` and `rev`, inside `commit_if_current` for seat 0 ("You signed
  in as someone else. Open it again.").

**Names: one resolver, at display, never stored.** `works::names::label(world, place, key, viewer_route) -> Label`
is the only function that turns a key into text, used by the plaque, the thanks page, the Ribbon window and the
joined `WorkBody`. An `Npub` renders as the live roster name, else the place's member or pending row `last_name`
(field 64), else "a traveller". `Home` unbound renders "a home player"; `Someone` "someone who was here". A
host-local label (a seat's "Player 2", a contact-book name) is never used, on either route. **Field 69 stores no
name**: v2's `Thanks.from_name` is removed; a Ribbon shows "Thanks from <label(from)>" resolved when the window opens.
Dedupe, compare and route by key, never by text.

---

#### 4. Build steps

Each step is buildable and testable on its own, using only earlier steps; **no step tests behaviour a later step
defines** (each reconcile line, wash line and index arrives with the step that defines its subject). Failing tests
first. Spec edits in the same step. Every check-then-commit test drives the production entry and puts the change
between check and commit (seams: `test_game_harness` frame steps, the works beat, `save::BeforeCommit` save.rs:2327,
`persona_bound::sign_in_as` persona_bound.rs:43, `Publication::before_commit_for_test` native_signer.rs:500,
`FORK_READ_HOOK` save.rs:5049). Each step ends with clippy `-D warnings`, the wasm check, its filters, and a mutation
per named recheck.

##### S9-1. Blocks, recipes, the definition and its stage Plans (1.5 d). Protocol 111.

**Files**
- `block.rs`: 389-392.
  - Foundation Stone: solid, pickaxe, drops itself, stone-brick layers.
  - `WORK_KEYSTONE`: solid, drops itself.
  - Work Plaque: the Architect Plaque layer, drops nothing.
  - Ribbon: a banner layer, not solid, drops nothing.
  - No new atlas layer (block.rs:731-741).
- `places/protect.rs:37 is_cell_keyed`: adds Foundation Stone, `WORK_KEYSTONE` and Work Plaque **by id**: blast-proof
  (explosion.rs:51), never pushed (piston.rs:46), never lit (block.rs:1127). Ribbon is not keyed.
- `crafting.rs`: two data lines, like `GAS_WORKS_PATTERN` (crafting.rs:589). `crafting_catalogue.rs`: 365.
- **Never an item:** `works::never_an_item(id)` for Work Plaque and Ribbon, pinned at each path: drop tables, `/give`
  by name and id (commands/builtins/give_names.rs), the Creative palette and pick-block, Plan capture (AIR), Plan stamp
  (skipped), `/we` copy and paste (written as AIR).
- `works/def.rs`, `assets/works/lighthouse.json`, and the stage Plans `assets/works/lighthouse_{footing,tower,lamp}.plan.json`:
  per stage `offset`; on the Keystones step `sockets` (≤ 8); `lamp`; `plaque`; `gift_lesser`, `gift_full`. Stages 13 x
  13 x 8, 13 x 13 x 24, 13 x 13 x 8 (each within 32, plan.rs:728-729). Footing keeps a 3 x 3 x 3 hall round the stone.
  Socket, lamp and plaque cells are AIR in the Plans and are not Build cells. Made by a committed generator test
  (`#[ignore] regenerate_lighthouse_plans`); a normal test pins the files.
- `works_lint` (modelled on `trials_lint`): unknown fields fail; step kinds known; blocks exist; hands ≤ 8; sockets ≤ 8;
  both gift sizes; stage Plans within 32; sockets inside the stage volume, AIR in its Plan and distinct (S9-1 fix round); no money word; no
  "safe" in player text (T §12); no `Stamp::now` or `current_owner_pubkey` under `works/` (§3).
- **Joined seats (all of S9).** Client: the joined arm refuses, in the `refusal` match before anything is taken or
  predicted (game_loop.rs:18501-18560, beside the Hearth arms), placing a Foundation Stone or a Keystone: toast
  "Foundation Stones and Keystones are set on the host's own screen for now." Until S9-9 it also refuses using a
  Foundation Stone, Work Plaque or Ribbon ("Great Works are raised on the host's own screen for now.").
  Server, `validate_block_edit_as` (hosted_server.rs:7560), right after the Feast Marker guard (hosted_server.rs:7612),
  for every `server_simulated` seat in every play mode:
  - `new_block` is Foundation Stone or `WORK_KEYSTONE` → `EditRefusal::WorkLater`;
  - `new_block` is Work Plaque or Ribbon → `EditRefusal::Protected` (**authority-only placement guard**: these ids are
    known to the registry, so the `is_known` check at :7571 lets a modified Mirror client's change through without it).
  Mirror reaches this before `settle_joiner_placement` (hosted_server.rs:6533 then :6664), and the refusal path grants
  a refund only for `NoRoom` (hosted_server.rs:6544-6547, `refund_refused_bed`), so a refused Keystone gets **no grant**,
  takes nothing from the shadow and writes no block. Strict reaches it before staging (strict_edit.rs:80) and maps
  `WorkLater` to a rule refusal (the client preflights it).

**Failing tests first**
- `works_lint_fails_{an_unknown_field, a_money_word, the_word_safe, hands_above_eight, sockets_above_eight,
  a_missing_gift_size, a_stage_over_32, a_socket_outside_its_stage, a_socket_that_is_not_air, stamp_now_in_works}`;
  `the_lighthouse_definition_passes_the_lint`; `the_lighthouse_plans_match_their_generator`.
- Block registry tests for 389-392; recipe autofill and near-miss; catalogue 365.
- `every_keystone_is_cell_keyed_blast_proof_unpushable_and_never_lit`.
- `no_item_path_yields_a_ribbon_or_a_work_plaque` (one case per path above).
- `a_dispenser_tosses_a_keystone_and_a_foundation_stone_and_places_neither` (dispenser.rs:338 `EjectKind::Toss`).
- Joined, real `HostedServer` + `RemoteClient`, **both modes**:
  `a_joined_client_refuses_a_keystone_or_stone_placement_before_taking_it`;
  **no free Keystone**: `a_forced_mirror_keystone_is_refused_with_no_grant_no_block_and_the_shadow_unchanged`
  (shadow holds a Keystone) and `..._with_a_possession_mismatch` (shadow holds none);
  `a_forced_strict_keystone_is_refused_before_staging_and_its_window_is_unchanged`;
  `a_forced_mirror_or_strict_plaque_or_ribbon_placement_is_refused` (authority-only guard).
- `protocol` filter with the v111 pins.

**Spec edits:** Spec 02 blocks 389-392; Spec 04 v111 (blocks only); W §3.2-§3.3 numbers and definition fields; W §7
and T §15 "joiners never set Keystones or Stones in S9"; build plan allocation table.

##### S9-2. Field 69: state, bounds, writers, boundaries, restore order (2.5 d). Revision 17, footer 86.

**State** (`works/state.rs`; final in this step, so footer 86's encoding does not change later):
```
SavedWorks { works: Vec<SavedWork> }                // saved as ONE blob
SavedWork {
  id: u8, place: PlaceKey, incarnation: u32, stone: Cell,
  stage: u8, step: u8, step_started_tick: u64, started_day: u32, finished_day: Option<u32>,
  size: u8,                                     // 0 under way, 1 lesser, 2 full
  home_as: Option<WorkKey>,                     // Npub only (§3)
  stage_anchor: Option<Cell>, stage_starter: Option<WorkKey>,
  last_hand_day: u32, hands_ready: u8, hands_used_keystones: u8, hands_used_raise: u8,
  sockets: Vec<(u8, Setter)>,                   // Setter = Person(WorkKey) | Hand | Washed; ≤ 8
  laid: Vec<(WorkKey, u8)>,                     // working figure: ≤ 64 keys, value ≤ 32
  planted: Vec<(Cell, WorkKey)>,                // working figure: ≤ 512 (S9-6)
  grown: Vec<(u16, u8, i16, Option<WorkKey>)>,  // working figure: (ring index, kind, top y, planter); ≤ 456
  deeds: Vec<(u8, u8, WorkKey)>,                // (kind, part, key); ≤ 256
  thanks: Vec<Thanks { from: WorkKey, to: WorkKey, part: u8, day: u32 }>,   // ≤ 64; no name
  ribbons: Vec<(Cell, WorkKey)>,                // (cell, giver); ≤ 64
  raisings: Vec<(u32, u8)>,                     // (day, size); ≤ 4
}
```
No garland field, no name, no `raised_with`. Runtime only: `rev`, holds, the scan cursor and epoch, the garden
verified bits and cursor, the halo index, the cell index, garlands, the reservation ledger.

**Bounds: a reservation, so no legal write can pass the cap (B9).**
- Saved as one byte blob, `Option<SavedWorksBlob { rows: Vec<u8> }>`; the handover's bounded decoder charges a blob
  as bytes (handover/checkpoint/bounded_decode.rs:1-5, `WORLD_BYTES` :13).
- `MAX_WORKS_BYTES = 1 MiB` encoded, for the whole field.
- Writes are of two kinds:
  - **Refusable appends**: a pick, a `laid` key, a `planted` entry, a `grown` entry, a thanks, a Ribbon.
  - **Non-refusable growth**: everything else that can make a row longer: a socket setter, `stage_anchor` and
    `stage_starter` going from `None` to `Some`, `home_as` binding (and the `Home`→`Npub` rewrite, which can grow
    every key in the row from 4 to 75 bytes), a deed, a raising, `finished_day`.
- `ROW_RESERVE` = the encoded size of the worst non-refusable part of one row: the fixed fields with every `Option`
  `Some` and every key an `Npub`, 8 sockets of `Person(Npub)`, 256 deeds of `Npub`, 4 raisings, **plus** the rewrite
  growth of the refusable parts at their caps (so a late `bind_home` cannot push the field over). It is computed by
  the encoder in a test (`row_reserve_covers_the_worst_non_refusable_row`), not by hand.
- Invariant: `encoded_bytes + Σ reserved_unspent ≤ MAX_WORKS_BYTES`, where each Work under way holds `ROW_RESERVE`
  minus what its non-refusable growth has already used. A pick needs room for its row **and** its reserve, else
  "This world has no room to record another Work." A refusable append needs `fits(delta)` against the invariant, else
  it refuses ("This plaque has no room for more.") or is not recorded (`laid`, `planted`, `grown`: one log line).
  A non-refusable write draws on its own row's reserve and never asks. At finish the reserve shrinks to what a
  finished Work can still grow by (thanks and Ribbons are refusable; raisings are deferred with call 7), so it is
  released.
- `Works::fits` keeps a cached `encoded_bytes`, updated by each write's exact delta (one encoder call per write on
  the changed row, never the whole field).
- **Proof.** `the_largest_legal_field_fits_the_cap_and_the_handover_budget` drives the real writers to their limits
  (as many Works as pick admits, every row to every cap, every key an `Npub`, then `bind_home` on each) and asserts
  the encoded field ≤ `MAX_WORKS_BYTES` and that it decodes inside the handover budget. A seeded random-sequence test
  (`no_write_sequence_takes_field_69_past_its_cap`, 10,000 sequences) asserts the invariant after every write.
- **Decode.** `over_cap(&blob)` measures `rows.len()` without decoding, at every intake first. Then
  `bounded::decode(rows, MAX_WORKS_BYTES, Trailing::Reject)` (bounded.rs:26). Then `validate`: every row count
  within its cap; every `Npub` valid; every cell inside the world's height; ids known; `step` valid for the stage;
  `home_as` an `Npub` or `None`. Failure: the field starts empty, one warning (as plan_tables.rs:266-272).

**Writers** (each gets its own round trip):
- `try_build_world_save` (save.rs:2417): native save (`save_world`, save.rs:2730), autosave (`autosave_world_with`,
  save.rs:5134) and the WASM builder.
- The dedicated server's `encode_world_dat` literal (server.rs:4127).
- The tolerant decode (save.rs:3012 area) and its size table (save.rs:3049).
- The legacy upgrade literal and the test literals (`works: None`).
- All through `save::write_atomic` (save.rs:1569). S9 writes no file of its own.

**Restore order (M9).** Two functions:
- `works::restore_rows(world, save)` at save.rs:3646, right after `places_save::restore`: decode and install the rows.
  Reads no block.
- `works::reconcile(world)`: reads blocks and fixes rows. In S9-2 it has one line: a stone cell not holding a
  Foundation Stone drops the row. Later steps add their own lines (S9-4 anchors, S9-5 setters, S9-6 garden, S9-7 halo
  rebuild, S9-8 Ribbons), each with its test. Called **once, at the end of restore, against the final layout**:
  - ordinary restore paths: at the end of `apply_world_save_state`, **before** `plan::presettle_on_restore`
    (save.rs:3678), so a cancelled Work anchor is never presettled;
  - the Keep authority restore (authority_checkpoint/restore.rs:122-134) loads the folder with **every** chunk file
    and only then prunes unbound sections. Its load goes through the restoring branch, `world_open::open_bound_world`
    (server.rs:1754-1755, `initial_load_opening(_, restoring: true)`), which sets a runtime
    `World::defer_works_reconcile` (verify in S9-2 that `open_bound_world` reaches `apply_world_save_state`; if it
    does not, the Keep path's one call below is simply its only call), `apply_world_save_state` skips the call while it is set, and the Keep path
    calls `works::reconcile` after `retain_sections` and `apply_layout` (restore.rs:131-132), **before** its
    `presettle_on_restore` (:134), then clears the flag. A good checkpoint reconciles to nothing, so the canonical
    comparison that follows (:138-150) is unchanged.
- Then the indexes that exist so far are rebuilt and each Work gets a fresh `rev`.

**Boundaries, one function each, `works/save.rs`:**

| Boundary | Function | Persons (`Npub`, `Home`, `home_as`) | `Someone` | Ribbon rows / blocks | Working figures (`laid`, `planted`, `grown`, starter) | Kept |
|---|---|---|---|---|---|---|
| Fork, `world.dat` **and** `autosave/world.dat` | `wash(.., Fork)` in `scrub_for_fork` (save.rs:4999) | `Person` setter → `Washed`; deeds and thanks dropped; `home_as` dropped | dropped | rows dropped; blocks stay ("A ribbon.") | dropped | ids, place, incarnation, stone, stage, step, filled sockets, sizes, days, raisings |
| Export | `wash(.., Export)` in `world_export::scrub_save` (world_export.rs:109-196) | as fork | as fork | rows dropped; **blocks removed** in `pack_world_for_export` only (world_archive.rs:100) | dropped | as fork |
| Archive import | `wash(.., Import)` in `unpack_world_for_import` (world_archive.rs:115-133) | as fork | as fork | rows dropped; blocks stay | dropped | as fork |
| Handover (source) | `neutralise` beside `plan_tables::neutralise` (handover/live/eligibility.rs:320-326) | `Npub` kept; `Home` → `Someone`; `home_as` dropped | kept | rows kept by key | dropped | all else |
| Checkpoint intake (receiver) | `drop_over_cap` then `check_neutral` in `validate_neutral` (handover/checkpoint/mod.rs:60) | refuses any `Home` or `home_as` | — | — | refuses any | — |
| Authority checkpoint (Keep) | rides `world.dat`; `sim_digest` digests it (sim_digest.rs:360-402) | exact | exact | exact | exact | holds, garlands, verified bits not in it |
| Joined packets | none until S9-9 | — | — | — | — | — |

**The fork has no byte-copy path (B2).** Today `scrub_for_fork` writes the source bytes unchanged when `gates` and
`plan_makers` are both absent (save.rs:5026-5027), so a file holding only field 69 would go over unwashed. S9-2
deletes that branch: every carried save is decoded, scrubbed (`gates::scrub`, `plan_makers = None`, `works::wash(..,
Fork)`) and re-encoded with `encode_world_save` (save.rs:5029-5031). The mtime copy (:5033-5038) is unchanged. A
re-encoded footer-84 source writes footer 86, which is right for a new world.

Wash is fail-closed: a field that does not decode is dropped whole (the blocks stay). Every wash bumps `rev` and
rebuilds the indexes that exist. A washed Work under way continues (call 5).

**Also:** `World::works` emptied in `World::clear` (world.rs:2376). `works::testing` builds rows for later steps'
tests without gameplay.

**Failing tests first** (`test_integration/works_save.rs`):
- Writers: `field_69_round_trips_through_{the_native_save, the_autosave, the_wasm_builder, the_dedicated_server}`.
  `a_genuine_footer_84_world_opens_and_writes_back_86`. `footer_86_fixture_opens_in_the_fork_reader_and_the_checkpoint_reader`.
  `the_exact_checkpoint_reader_refuses_footer_84_once_86_is_current`: handover/checkpoint/bounded_decode.rs:391-398
  (`world()`) refuses any footer but `SAVE_FORMAT_VERSION` with "exact current save footer"; after S9-2 that is 86,
  so a footer-84 `world.dat` offered at checkpoint intake is refused (the tolerant native reader still opens it).
- Bounds: `an_over_cap_field_is_dropped_before_decode_at_{native, autosave, server_open, archive_member,
  handover_intake, keep_restore}`; `a_truncated_or_trailing_field_starts_empty`; `a_bad_npub_starts_empty`;
  `row_reserve_covers_the_worst_non_refusable_row`; `a_refusable_append_past_the_reserve_is_refused`;
  `a_pick_without_room_for_its_reserve_is_refused`; `the_largest_legal_field_fits_the_cap_and_the_handover_budget`;
  `no_write_sequence_takes_field_69_past_its_cap`.
- Washes (on `works::testing` rows with every field set; data only): `a_fork_washes_field_69_in_world_dat_and_in_the_autosave`;
  **`a_fork_of_a_save_holding_only_field_69_is_re_encoded_and_washed`** (the fixture has no gates and no maker rows);
  `a_fork_has_no_byte_copy_path` (both files re-encoded: their bytes differ from a source with a person);
  `a_fork_racing_an_autosave_still_washes_the_newer_file` (`FORK_READ_HOOK`); `an_undecodable_field_69_is_left_out_of_a_fork`;
  `an_exported_world_keeps_the_lighthouse_drops_the_persons_and_removes_ribbon_blocks`; `the_web_save_keeps_ribbon_blocks`;
  `an_imported_archive_carries_no_person_into_field_69`; `a_handover_keeps_npubs_makes_home_someone_and_drops_home_as_and_figures`;
  `the_receiver_refuses_a_home_key_a_home_as_or_a_figure_in_field_69`.
- Restore: `restore_drops_a_work_whose_stone_is_gone` (native, autosave, server open, archive, handover);
  **`a_keep_restore_reconciles_works_against_the_pruned_layout`** (an unbound stale chunk file holds the stone; the
  bound layout does not: the row is dropped; and the reverse: the row stays); `a_good_keep_checkpoint_reconciles_to_nothing`;
  `a_work_row_never_binds_to_a_later_place_at_the_same_key` (incarnation).
- `no_saved_field_carries_a_number_about_a_person` (exhaustive destructure; integers allowed: ids, days, ticks,
  parts, cells, indexes, sizes, hand counts, the capped working figures).
- `tick_determinism` and `protocol` filters green with the field digested.

**Spec edits:** Spec 02 field 69, revision 17, footer 86, the blob, the cap and the reservation; W §4.4 as built (the
table above); T §11.2 identity rows.

##### S9-3. Keys and the participant rule, the works phase, the site, the pick, the stone window (2 d). `SimSystem::Works`.

**Files**
- `persona_bound.rs`: `Stamp::at` (§3), with its test override.
- `works/keys.rs`: `WorkKey` for a local seat and a joiner; `participant`; `bind_home` (§3).
- `sim_lend.rs`: `SimSystem::Works` (index 30), lent owner Server.
- `works/phase.rs`: `run(world, bodies, present, tick)` every 20 ticks. Hooks:
  - authority (lent and dedicated): right after `places_phase::run` closes (server.rs:2591-2600), before the mob
    simulation (:2602). By then this tick's falling blocks (:2372), dedicated machines (:2483; a lent authority ran its
    machines at the early boundary), player physics (:2496) and places phase have run;
  - standalone: **after the falling-blocks/fluids/machines block closes** (game_loop.rs:8508-8614, `tick_machines` at
    :8607), before `tick_bloom` (:8617), mob AI (:8631) and `tick_deaths` (:8923). The places phase ran earlier in the
    same tick (game_loop.rs:7869) and player physics at :8419. The block is every 4th tick and 20 is a multiple of 4, so
    on every works beat falling blocks and machines have already run. Cells the phase writes are remeshed there by the
    same `build_chunk_meshes` / `upload_chunk` pair (:8610-8613).
  - So on all three paths, on a works beat: falling blocks, machines, player physics and the places phase come
    before the works phase, and mobs and the death sweep after it. Pace 0 and Creative run none of it (as
    places_phase.rs:115-117). Idle cost: one `is_empty`.
- `works/site.rs`, exact predicates. Stone cell `s`, base `b = s.y`; footprint the 13 x 13 columns centred on `s`;
  the ring the columns at Chebyshev distance 1..=6 outside it (456 columns).
  - High ground: `b >= SEA_LEVEL + 12`. +11 refuses "It needs high ground."
  - Room above: `b + 40 <= WORLD_HEIGHT - 1`. Else "It needs room above."
  - Loaded: every chunk of the footprint volume and the ring columns. Else "Walk closer so the whole site is in view."
  - Clear ground: every footprint cell in `b ..= b + 39` except `s` replaceable (AIR, a fluid-free plant layer, snow
    layer; not water); every ring column's topmost solid at `y <= b + 1`. Else "It needs clear ground round it."
  - Place: a member of a Town-stage place, the whole footprint inside it; one Work under way per place; each id once.
- `works/pick.rs`: a **local seat only** (call 10, 11). `pick` checks and inserts in one call on one borrow, with the
  reservation (S9-2); sets `home_as` (§3); "Chose it" deed for the participant. `cancel`: breaking the stone while
  `stage == 0` and no Build step finished removes the row. After that the break refuses "The work is too far along to
  abandon."
- Foundation Stone window (local egui) with a `Holder`: the list, the two-sizes statement, the site refusal, "Build the
  <stage>" (disabled until S9-4), the stage list.
- Site Board: a derived row "Raise the Lighthouse"; nobody can add, tick or remove it.
- **`--no-lend`** (call 2): in a `--no-lend` process (`is_no_lend`, hosted_server.rs:288) works are `Asleep`: no phase,
  no pick, no Keystone judge; the stone says "Great Works can't be raised while this world is hosted this way."
  Field 69 saves back what it loaded. (The anchor pause is in S9-4, where anchors exist.)

**Failing tests first**
- Site: `high_ground_refuses_11_and_accepts_12`; `room_above_refuses_one_short`;
  `clear_ground_refuses_a_ring_solid_at_b_plus_2_and_accepts_b_plus_1`;
  `clear_ground_refuses_one_footprint_cell_that_is_not_replaceable`; `an_unloaded_ring_chunk_refuses`;
  `a_footprint_across_a_place_edge_is_refused`; `a_work_needs_a_town_place_and_a_member`;
  `one_work_under_way_per_place`; `each_work_is_raised_once_per_place`; `a_pick_past_the_field_cap_refuses`.
- Persona: **`stamp_at_takes_persona_and_generation_from_one_read`** (a publication hook between two reads cannot
  mix A's key with B's generation); `the_stone_window_drops_when_b_signs_in_at_seat_0`;
  `the_stone_window_drops_on_a_quick_sign_out_and_back_as_a`; `a_pick_racing_a_sign_in_change_is_refused`;
  `a_same_frame_close_and_reopen_is_a_new_holder`.
- Participant: `home_is_the_owner_persona_on_an_owned_world`; `seat_0_signed_in_as_the_owner_and_seat_1_are_one_participant`;
  `home_binds_to_the_first_persona_that_acts_on_an_unowned_world_and_its_rows_are_rewritten`;
  `home_as_never_changes_once_bound`; `chose_it_is_recorded_once_for_home_and_its_bound_persona`.
- `the_stone_breaks_in_the_first_stage_and_refuses_after`.
- `the_works_phase_runs_after_falling_blocks_machines_physics_and_places_on_standalone_lent_and_dedicated`
  (phase-order seam, as `World::sim_tally`).
- `a_no_lend_process_offers_no_great_work_and_saves_field_69_back_unchanged`.
- `the_site_board_shows_the_derived_row_and_it_cannot_be_edited`.
- GPU: `game_harness_a_member_picks_the_lighthouse_at_the_foundation_stone`.

**Spec edits:** W §3.3 as built; W §3.5 the participant rule; T §6.4 "the Great Work acts at Town"; T §15 `--no-lend`
line; Spec 05 §16.13 new paragraph.

##### S9-4. Stage builds and the Build step (2.5 d)

**Files**
- `plan.rs`:
  - `validate_placement(.., rule: PlacementRule)` with `Flat` (today) and `Work`. `Work` skips only the flat check
    (plan.rs:2436-2457) and lets a cell stand when `settles_as(current, planned)` (plan.rs:1984). The rest is kept.
  - `start_build` and `start_quoted_build` (plan.rs:1227, :1634) pass the rule through; the `PriceChanged` refusal
    (:1238-1243) and the lock are unchanged.
  - **Settled cells of a Work anchor cost nothing, at all three points (code check 1).** `works::is_work_anchor(world,
    pos)` (a field-69 lookup: some row's `stage_anchor == pos`; no anchor format change):
    1. quote: `places::paid_cells(world, plan, anchor, rotations, rule)` (places/hooks.rs:59) also skips a cell whose
       destination already `settles_as` its planned block when `rule == Work` (hooks.rs:68-71). Every caller passes its
       rule (plan.rs:1157, :1239, :1652), so the shown quote, the `PriceChanged` compare and the lock agree;
    2. live stamp: `settle_by_standing_bit` (plan.rs:2003) consumes nothing for a Work anchor, at all three call sites
       (plan.rs:1801, :1808, :1866), whatever the standing bit says;
    3. restore: `presettle_on_restore` (plan.rs:2051-2058) records a Work anchor's settled cells with `debited: false`.
    A unit locked for a cell that someone lays by hand after the start stays in the lock and comes back with the
    leftovers. Ordinary Plan builds keep today's rule.
  - `complete_build` (plan.rs:2250): the first line asks `works::finish_stage_anchor(world, anchor)`. For a Work anchor it
    removes the anchor, presettled and crew, returns the leftovers, and does not count `plan_builds`, plant a plaque or
    bind the keep. The starter is already in field 69.
- `works/build.rs`:
  - `start_stage_build`: a local member seat, from the stone window, through `start_quoted_build` with
    `PlacementRule::Work`. Records `stage_anchor` and `stage_starter = participant(seat key)` in the same call (from the
    row's reserve). Grants the crew. The machine sweep stamps it (sim_machines.rs:324-365); a resumed build uses the same
    sweep (save.rs:3554 restores the anchor; sim_machines.rs:342 calls `tick_build_reporting` for it, code check 2).
  - **Stop binds to the starter (M3).** "Stop the build" is offered only to a seat whose `participant` equals
    `stage_starter`; any other seat sees "Only the one who started this build can stop it." Stop runs `cancel_build`
    (plan.rs:2142) with that seat's bag; what does not fit spills at the anchor (`spill_leftovers`). Every other end of
    a Work anchor (the stone broken in the first stage, `reconcile` dropping the row, a starter whose participant can no
    longer be resolved) **spills** the lock at the anchor and puts nothing in anyone's bag. `stage_anchor` cleared in
    the same call.
  - **`--no-lend` (M20).** `tick_construction`'s filter (sim_machines.rs:331-336) also skips an anchor when
    `is_no_lend() && works::is_work_anchor(world, pos)`, so neither world copy stamps a Work stage.
  - The Build step scan: a world-wide budget of 512 cells a beat, round-robin over Works in a Build step. The step
    completes only when a full pass finds every Build cell settled, the stage `epoch` is the one the pass started with,
    and every chunk of the stage volume is loaded at the completing beat.
  - **Invalidation.** `World::set_block` (world.rs:2873) gains one hook beside `retire_presettled` (:2903) and
    `hearth_cleared` (:2918): `if !self.works_cells.is_empty() { works::cell_written(self, cell, was, now) }`. A write
    inside an active stage volume bumps that stage's `epoch`. `insert_chunk` (world.rs:1288), `insert_chunk_with_free`
    (:1301), `remove_chunk` (:1336) and `evict_column` (:1617) call `works::volume_chunk_changed`, which bumps it too.
    The cell index is by chunk column, so both hooks are O(1).
  - Laid tally: at the commit of an accepted hand placement (local arm after `place_player_block_as_deciding`,
    game_loop.rs:18692; joined `apply_edit_world`, hosted_server.rs:6748) of a block that settles as the planned
    block of a Build cell of the current stage, `participant(placer)` gains 1 in `laid` (cap 32, `fits`).
  - At completion: "Laid the <stage>" for each participant with `laid >= 32` and for `stage_starter`; `laid` and
    `stage_starter` cleared; the step advances.
  - `standing::note_lent_a_hand` (as `note_feasted`, places/standing.rs:582) for a guest when a deed is recorded.
  - `reconcile` line: a `stage_anchor` with no construction anchor becomes `None`; a construction anchor at a dropped
    Work's anchor is cancelled and spilled. The cell index is rebuilt at restore.

**Failing tests first**
- Anchor lifecycle: `a_member_starts_a_stage_build_and_the_crew_raises_it_at_four`;
  `a_stage_build_keeps_the_quote_lock_and_price_changed_refusal`;
  `a_stage_build_refuses_an_unloaded_chunk_an_anchor_collision_and_a_body_inside`;
  `a_stage_build_completes_with_no_plaque_no_design_count_and_no_keep_binding`;
  `stop_refunds_to_the_starters_bag_and_spills_the_rest`; `stop_is_refused_to_a_seat_that_is_not_the_starter`;
  `breaking_the_stone_in_stage_one_cancels_the_build_and_spills_the_lock_at_the_anchor`;
  `a_save_mid_stage_build_resumes_and_still_plants_no_plaque` (real reopen);
  `the_starter_is_credited_although_complete_build_clears_the_author_starter`;
  `restore_cancels_and_spills_the_anchor_of_a_dropped_work`.
- Settled cells: `a_work_quote_excludes_cells_already_laid_by_hand`; `a_hand_laid_paid_block_after_the_start_costs_the_starter_nothing_and_its_unit_comes_back`;
  `a_restored_work_anchor_presettles_without_a_debit`; `an_ordinary_plan_build_still_debits_a_settled_paid_cell`.
- Scan: `a_stage_built_by_hand_completes_when_every_cell_matches`; `a_socket_lamp_or_plaque_cell_is_not_a_build_cell`;
  `a_real_edit_behind_the_cursor_before_the_last_beat_stops_completion`; `a_piston_push_into_a_checked_cell_restarts_the_pass`;
  `an_evicted_volume_chunk_pauses_completion`; `the_scan_reads_at_most_512_cells_a_beat_world_wide`;
  `the_cell_index_is_rebuilt_after_every_restore_path`.
- Laid: `laid_names_authors_of_32_cells_and_not_31`; `laid_counts_only_cells_that_settle_as_planned`;
  `home_and_its_bound_persona_share_one_laid_count`.
- `a_no_lend_process_never_stamps_a_work_anchor_in_either_copy`.
- GPU: `game_harness_the_footing_rises_with_the_crew_and_no_plaque`.

**Spec edits:** W §3.4 Build as built (epoch, budget, Laid, settled-cell cost, Stop); Spec 05 §16.13.

##### S9-5. Keystones and sockets (2 d)

**Socket states** (truth is the record, not the block):

| State | When | Counts? |
|---|---|---|
| Closed | before the Keystones step. A block there is ordinary | — |
| Open | Keystones step; the cell holds a replaceable block and no setter | no |
| Occupied | Keystones step; a non-replaceable block with no setter (pre-existing, pushed in before the step, stamped before the step, written by `/we`, a Keystone set before the step) | no; window line "Clear this socket." |
| Set | one accepted, judged local hand commit recorded `Person(key)` or `Hand` | yes |
| Removed | during the Keystones step, a Set cell's `WORK_KEYSTONE` left by any path (operator `/we`, a Creative break) | back to Open or Occupied; the setter goes; a hand spent is not returned |
| Frozen | after the Keystones step completes | history: the funnel never clears a Frozen setter; a Survival break refuses "The keystones hold the work now." `/we` may still remove the block; the Work stays as recorded |

**The judge carries its verdict into the write (B4).** Only the **local arm** sets a Keystone in S9 (standalone and a
lending host's own seats; joined seats are refused at S9-1's guard). In the `refusal` match before the item is
taken (game_loop.rs:18501), beside `hearth_judged` (:18500-18502):
```
let keystone_judged: Option<Result<works::Judged, works::Refusal>> =
    (placeable == Some(WORK_KEYSTONE) && !self.joined()).then(|| works::judge_keystone(&self.world, cell, seat_key));
// Judged { work: WorkRef, rev: u32, socket: u8, setter: Setter }
```
A refusal is a match arm (toast, nothing taken). After the write (game_loop.rs:18692, as the Hearth's
`Some(Ok(edit)) = hearth_judged` at :18705-18710), `works::sockets::commit_setter(&mut self.world, judged)` records
**exactly** `judged.setter` at `judged.socket` (and for `Hand`, one from `hands_ready` to `hands_used_keystones`). It
does not judge again: nothing runs between the two in the arm. It checks `judged.rev == work.rev` and the socket
still Open as a tripwire (debug assert; in release it records nothing and logs, leaving the socket Occupied). The
local arm runs one seat at a time, so a second seat's judge in the same frame sees the first commit's `rev`.

**Judge rules.** Into an Open socket of a Work in its Keystones step. With `p = participant(key)`:
- `p` has set none in this Work: `Person(p)`.
- `p` has set one: `Hand` if `hands_ready > 0`, else refused "Someone else must set this one.".
- `p` is `None` (a seat with no `WorkKey` cannot occur locally; kept for completeness): refused.
- A Keystone outside a socket, or into a Closed socket, is an ordinary block.
`home_as` binding (§3) runs before the judge when the acting seat-0 persona is the first, so the judge sees the
rewritten rows.

**Every other writer.**
- Keystones never move (cell-keyed by id, S9-1).
- `works::socket_refuses(world, cell)` is true for an Open, Occupied or Set socket of a live Work, and for a live
  Work's lamp and plaque cells while it is under way. Called before the write in:
  - piston extend, destination `to` (piston.rs:124), and retract, destination `front` (piston.rs:177): refused as if
    blocked;
  - the Plan stamp loop, beside `places::protect::plan_skips` (plan.rs:1826): skipped at no cost; resumed builds run the
    same loop (code check 2);
  - the plaque search in `complete_build` (plan.rs:2311 filter);
  - the falling-block landing: `can_fall_into` (falling_blocks.rs:27) returns false for such a cell. Both the scan
    (:73) and the move (:87-89) ask it; a refused fall `continue`s before either write and spawns no item, so the
    block stays where it is (code check 3);
  - dispensers place no block (S9-1 pin).
- **`/we` is never refused by a Work** (one rule). `worldedit::write_cell` (worldedit.rs:83) writes as asked. Over a Set
  socket in the Keystones step, the funnel clears the setter (Removed). Into an Open socket it makes it Occupied (a
  `/we` Keystone has no setter and counts nothing). Over a lamp or plaque cell it makes the Raise wait (S9-7). v2's
  "/we leaves socket cells" is dropped.
- Funnel (`works::cell_written`, the S9-4 hook): `was == WORK_KEYSTONE` at a Set socket during the Keystones step clears
  the setter. This is the only setter deletion outside `commit_setter`, restore and wash.
- **`socket_lint`** (`test_integration/socket_lint.rs`, built as `chunk_record_lint`, with `pace_lint::rust_files` and
  `tick_determinism_lint::production_lines`):
  1. the socket table is written only in `works::sockets::commit_setter`, `works::cell_written` (**the funnel's setter
     clear, allowed by name**), `works::reconcile`, `works::wash` and `works::bind_home`;
  2. `World::set_block` keeps the `works::cell_written` call;
  3. each mover above (piston extend and retract, the stamp loop, the plaque search, `can_fall_into`) calls
     `works::socket_refuses`, pinned per function (a stale entry fails);
  4. in `piston.rs`, `plan.rs`, `falling_blocks.rs`, `dispenser.rs`, `sim_machines.rs`, `explosion.rs`, `fire.rs`,
     `water.rs`, `lava.rs`, any production function that writes a non-AIR block through `set_block` /
     `place_player_block*` and is not on the list fails. `worldedit.rs` is listed as the allowed operator path.
  Elsewhere a new path can at most make a socket Occupied; only `commit_setter` makes one count.
- **Villager hands (new blocker 1).** In the works phase, when the place's lived day passed `last_hand_day` and the
  place is alive (day mark taken by `places_phase` earlier in the tick, places/step.rs:150):
  - Keystones step: `hands_ready = min(hands_ready + 1, count - 1 - hands_used_keystones)`.
  - Raise step: `hands_ready = min(hands_ready + 1, hands - 1)`.
  A hand is spent only by a participant who already set a Person Keystone, so the first Keystone of every Work is a
  Person, and with one participant the sockets fill as 1 Person + `count - 1` hands whether the hands are spent as
  they come or saved: the last socket is never blocked. The cap reserves exactly the required real participation
  (one Person setter; one real holder in the Raise).
- `reconcile` line: a Set socket whose cell does not hold `WORK_KEYSTONE` loses its setter (Keystones step only).

**Failing tests first**
- Judge and commit: `a_refused_keystone_takes_nothing_spends_no_hand_and_records_no_setter`;
  `an_accepted_hand_keystone_takes_one_item_one_hand_and_records_hand`;
  **`the_commit_records_exactly_the_judged_setter`** (standalone and lending host; a mutation that re-judges after the
  write is caught); `the_judge_sees_hands_ready_change_between_the_view_and_the_edit`.
- Two in one frame: `two_seats_set_two_sockets_in_one_frame_one_person_one_hand` (one participant);
  `two_keystones_from_one_seat_in_one_frame_the_second_is_refused_without_a_hand`;
  `two_keystones_into_one_socket_in_one_frame_the_second_is_refused`.
- Participant: **`home_and_its_bound_persona_set_one_person_keystone_between_them`** (seat 0 signed out sets one, then
  signs in as the owner: the second is a Hand or refused); `on_an_unowned_world_the_first_persona_binds_home_and_cannot_set_a_second_person`.
- Hands: **`one_participant_fills_every_socket_spending_hands_as_they_accrue`** and `..._saving_them`;
  `villager_hands_never_exceed_count_minus_one_minus_used`; `a_hand_accrues_only_on_an_alive_day`;
  `a_hand_accrues_once_per_day_across_a_save_and_reopen`.
- Lifecycle: `a_block_pushed_into_an_open_socket_before_the_step_makes_it_occupied_and_uncounted`;
  `a_keystone_set_before_the_keystones_step_does_not_count`; `an_operator_we_write_over_a_set_keystone_clears_its_setter`;
  `a_we_written_keystone_in_an_open_socket_counts_for_nothing`; `a_frozen_setter_survives_a_we_removal`;
  `a_frozen_keystone_refuses_a_survival_break`; `restore_drops_a_setter_whose_cell_lost_its_keystone`.
- Movers: `a_piston_cannot_push_into_or_pull_into_a_socket`; `a_direct_and_a_resumed_stamp_skip_socket_cells_at_no_cost`;
  `a_plan_plaque_is_never_placed_in_a_socket`; `a_falling_block_above_a_socket_stays_where_it_is`;
  `the_socket_lint_fails_each_dodge_and_passes_the_tree`.
- GPU: `game_harness_a_seat_sets_a_keystone_and_a_second_is_refused`.

**Spec edits:** W §3.4 Keystones as built (states, judge and commit, movers, the `/we` rule, the hand cap); T §7.5.

##### S9-6. The garden (1.5 d)

**Rule.** Spec W §3.4: "`kinds` different living kinds over `cells` columns inside the ring, grown since the stage
began; not player-placed in its grown form." Counted by **growth events** in the ring at or after
`step_started_tick`, into a set the funnel keeps current.

**The planter is captured at planting (M5).** At the commit of an accepted planting of a sapling or a crop seed
inside the ring of a Work in its Grown step (local arm after `place_player_block_as_deciding`, game_loop.rs:18692;
joined `apply_edit_world`, hosted_server.rs:6748), `planted` gains `(cell, participant(planter))` (cap 512, `fits`;
past it the planting is not recorded and its growth counts with no planter). The key is fixed then; growth never
resolves a seat. A planting before the Grown step records nothing; its growth counts with no planter.
- The funnel drops a `planted` entry on any write to its cell, **except** a write of a later stage of the same crop
  family (crop growth and bone meal on a planted crop). Sapling growth takes the entry itself (below), so its AIR
  write finds none.

**Growth events.**
- Sapling to tree (growth.rs:485-500): `works::sapling_grows(world, cell)` is called **before** the AIR write at
  growth.rs:485 and takes the `planted` entry (or none). After the tree loop (:493-501) `works::tree_grew(world,
  written_cells, planter)` records each ring column whose top cell became one of this growth's log or leaf cells, with
  kind `bloom::kinds::living_kind(top)`, the top `y` and that planter.
- Crop ripens (growth.rs:249 writes the next stage directly; the author is kept, code check 4): when `next` is the
  last stage, `works::crop_ripens(world, cell)` takes the `planted` entry before the write; after it, the column is
  recorded with the crop family's kind, the crop cell as its top and that planter.
- Nothing else is growth: exposed grass or water, spread, a placed leaf or log, bone meal on a placed block.
- A column is recorded once, with its first event. ≤ 456 entries.

**The counted set stays current (new blocker 3, M6, M17).**
- **Any** write to a recorded column's top cell drops that column, whatever the new block: felling, leaf decay,
  harvest, a hand-placed replacement of the same kind. So a replacement never inherits a count or a credit. The funnel
  finds the cell in O(1) through the garden cell index.
- Each entry has a runtime **verified** bit. Restore marks every entry unverified (the blocks were not watched while
  saved), and `volume_chunk_changed` marks the entries of a loaded or evicted ring chunk unverified. A rolling
  recheck verifies up to 64 unverified entries a beat world-wide (round-robin): an entry whose top cell does not hold
  its kind at its `y` is dropped, else verified.
- The step completes at the beat when **no entry is unverified**, every ring chunk is loaded, and the set has at least
  `kinds` kinds over at least `cells` columns. Kind counts are maintained on insert and drop, so the check is O(1).
- No deadlock: completion needs no full recheck in one beat. The 456 entries are verified within 8 beats of the last
  invalidation, and only a chunk change or a restore invalidates; an ordinary write either drops its own column or
  touches none.
- "Grew the garden": at completion, each planter with at least 4 columns in the set. Then `grown` and `planted` clear.
- `reconcile` line: `planted` entries whose cell holds no sapling or crop are dropped; `grown` entries are marked
  unverified.

**Failing tests first:** `a_placed_leaf_block_is_not_a_grown_thing`; `newly_exposed_grass_or_water_never_counts`;
`a_sapling_that_grows_in_a_previously_living_column_counts`; `growth_one_tick_before_the_step_does_not_count_and_at_it_does`;
**`the_planter_is_the_key_captured_at_planting_not_the_seat_at_growth`** (A plants at seat 0, B signs in before growth:
credit is A's); `the_planter_is_read_before_the_sapling_cell_is_cleared`;
**`a_hand_placed_replacement_of_the_same_kind_drops_the_column_and_its_credit`**; `a_felled_tree_loses_its_column`;
`three_kinds_over_24_columns_completes_and_23_does_not`; `two_kinds_over_40_columns_does_not`;
**`a_garden_of_65_or_more_columns_completes_after_a_restore`** (the deadlock case); `the_recheck_verifies_at_most_64_a_beat_world_wide`;
`an_evicted_ring_chunk_holds_completion_until_reverified`; `a_planting_before_the_grown_step_counts_with_no_planter`.

**Spec edits:** W §3.4 Grown as built; W §4.1 "Grew" as built.

##### S9-7. The Raise, two sizes, raising day, the gift (2 d)

**The hold.** During a Raise step, the use key held on the stone is a hold (sneak+use opens the window).
- A local seat refreshes its hold every tick it holds.
- A hold counts at a works beat when: its last refresh is within 200 ticks of the beat (200 counts, 201 does not);
  not released; body health above 0 at the works phase; feet within 12.0 blocks of the stone centre (squared ≤ 144)
  at the beat; and its participant and (seat 0) `Stamp` are the ones it was taken under.
- At most 8 holds, **one per participant**. Every step change clears all holds; a hold belongs to the step current
  when it was taken.
- The step completes on the beat when distinct counted participants plus `hands_ready` reach `hands`, with at least
  one real holder. `hands_used_raise` records the hands used.

**Order in one tick.** Pinned by `the_raise_beat_order_is_the_same_on_all_three_paths` with the hook places of S9-3:
falling blocks, machines, player physics and the places phase before the works phase; mobs and the death sweep after.
Four cases: an edit before the beat counts; a hand accrued in the same tick counts; a body that walks off or takes a
lethal hit before the works phase does not count; a hold and a step change in one tick count for neither step.

**Two sizes.** At the last step: full when distinct participants (§3) among the Keystone `Person` setters and the
counted Raise holders are at least 2, `hands_used_keystones * 2 <= count` and `hands_used_raise * 2 <= hands`. Else
lesser. A `Washed` setter fills its socket and is neither. With joiners unable to set Keystones (call 10), a full Work
in S9 needs two participants setting Keystones at the host's own screen.

**Raising day: one commit.** `works::raise(world, work, present) -> Result<RaiseOutcome, RaiseWait>`:
1. Checks first, same borrow: lamp cell and plaque cell replaceable. Else nothing happens; "Clear the lamp's place." /
   "Clear the plaque's place by the stone."; the holds stay.
2. Then, in order, in the one call: the lamp block and the Work Plaque through `World::set_block`, pushed as block
   changes (`pending_block_changes` on the authority; the standalone remesh of S9-3); `finished_day`, `size`,
   `raisings`; "At the raising" for each present participant of the place; **the Life surge on the authority:
   `places::state::Place::lift_life(RAISE_SURGE_PERMILLE)` on the place's own `Place` (places/state.rs:322-324: `life`
   raised by the fixed surge, clamped to `LIFE_MAX`, `life_rem` cleared), which the place's ordinary easing
   (places/step.rs:234-241) then carries; it is saved with field 64 (no format change) and digested**; the Feast effect
   for the clients through `World::note_feast(stone, SURGE_GUESTS)` (world.rs:2499, as `site_board::surge_if_due`,
   site_board.rs:207-215); the halo index rebuilt; `rev` bumped.
3. Joiners before S9-9: the two block changes in the same tick.

**The gift.** `works::rebuild_halos` on completion, restore (a `reconcile` line) and wash. Full: footprint ± 6 chunks (21
x 21). Lesser: ± 3 (15 x 15). Source: the place key. `boons::safe_at` (places/boons.rs:63-77) answers halos through
`is_safe(source)`.
- **Halo index.** `Places.halos` gains a bucket index by 16 x 16-chunk region. A 21-chunk span crosses at most 3
  buckets per axis, so a full halo is entered in **up to nine buckets** (a lesser one in up to four). `safe_at` reads
  the one bucket of the queried column; each bucket keeps its halos sorted by source so `.min()` stays deterministic.
- **Joiners before S9-9.** The halo death rule applies to local seats only (game_loop.rs:9048-9050 reads the client's
  own `safe_at`). The authority's death lookup for a joiner stays footprint-only until S9-9.
- **For S12b.** `works::live_gift(world, place, id) -> Option<Size>`.
- Beam (local): from the lamp cell when the lamp block stands. Full 256 blocks, lesser 128.
- Site Board row ticks when finished.

**Restore mid-Raise.** Holds are runtime. Native reopen, the Keep checkpoint and a washed handover copy each come back
with step and `hands_ready` and no holds.

**Failing tests first**
- Holds: `a_hold_refreshed_200_ticks_ago_counts_and_201_does_not`; `12_blocks_counts_and_12_01_does_not`;
  `a_released_hold_counts_for_nothing`; `a_lethal_hit_before_the_works_phase_does_not_count_on_any_path`;
  `a_sign_in_change_ends_seat_0s_hold`; `home_and_its_bound_persona_hold_once`;
  `a_hold_and_a_step_change_in_one_tick_count_for_neither_step`; `the_raise_beat_order_is_the_same_on_all_three_paths`.
- Sizes: `a_work_raised_alone_is_the_lesser_work`; `a_couch_of_two_unverified_seats_is_one_person`;
  `seat_0_signed_in_as_the_owner_and_seat_1_are_one_person`; `two_npubs_with_one_visible_name_are_two_persons`;
  `a_work_with_three_of_four_hands_is_lesser`; `two_local_personas_raise_a_full_work` (pure and driven).
- Raising day: `the_raising_sets_the_lamp_feasts_once_and_places_the_plaque_in_one_tick`;
  **`the_raising_lifts_the_places_life_once_on_the_authority`** (standalone, lent and dedicated: `Place.life` before and
  after; a second beat lifts nothing); `a_blocked_lamp_or_plaque_cell_holds_the_raise_with_no_effect`;
  `the_site_board_ticks_the_finished_work`.
- Gift: `the_lighthouse_makes_the_country_round_quiet_at_night` (none 6 chunks past the edge; one at 7);
  `a_lesser_lighthouse_reaches_three_chunks`; `a_death_in_the_halo_keeps_everything_and_returns_at_the_hearth`;
  `a_halo_of_a_quiet_place_gives_nothing`; `a_joiner_in_a_halo_dies_by_the_ordinary_rule_until_s9_9`;
  `live_gift_is_none_for_a_lost_stone_a_quiet_place_or_a_later_place_at_the_key`;
  **`a_full_halo_across_a_bucket_corner_is_found_from_all_nine_buckets`**; `safe_at_reads_one_halo_bucket` (counter);
  `the_halo_index_is_rebuilt_after_every_restore_path`.
- Restore: `a_restore_mid_raise_keeps_step_and_hands_and_drops_holds` (three cases).
- `the_works_phase_matches_across_standalone_lent_and_dedicated` (`tick_determinism`; the dedicated case runs on rows
  from `works::testing`, since a dedicated server cannot start a Work, call 11).
- GPU: `game_harness_a_seat_raises_the_lesser_lighthouse_alone`; `game_harness_two_couch_seats_raise_a_lesser_lighthouse`.

**Spec edits:** W §3.4 Raise as built; W §3.5-§3.7 as built (the Life surge path); T §3.3 and §6.3 "S9 fills the halo
list"; T §15 the joiner halo limit until S9-9.

##### S9-8. The plaque, thanks, Ribbons, garlands (local) (2 d)

**Files**
- `works/plaque.rs`: `view_body(work, places, roster, viewer: Option<&WorkKey>) -> WorkBody`, the one pure function
  both routes use; every name through `works::names::label` (§3).
  - Name, finished day, size line, deed lines; at most 16 names a line, then "and others". "A work of the old
    builders" for a bundled design. A lesser Work: "<chooser> and the hands of the village". Washed: "Raised by the
    people of this place."
  - The thanks page only for `viewer`'s own participant.
  - An **offer**: thankable keys (`Npub` participants on the deed list, not the viewer) and parts, with `rev`. `Home`
    unbound and `Someone` cannot be thanked.
- **Thanks.** One per giver participant per Work, to another in the offer, for one part; final. `thank(world, holder,
  to, part)` re-reads the Work, compares `holder.work` and `holder.rev`, takes the giver key from the binding inside
  `commit_if_current` (seat 0), checks `to` is in the offer, and `fits`. **Stores no name.**
- **The light.** A local seat within 8 blocks of the plaque with a thanks to its participant waiting sees a small light
  (draw-time `Stamp::at(seat)`).
- **Ribbon.** "Hang a ribbon" arms the seat (`Holder` plus the giver). Dropped on use, close, death, exit, world change
  and any holder change. The next place-use writes block 392 through `works::place_ribbon` (the ordinary place checks
  and the record, one function). One Ribbon per thanks. Broken by any path: the funnel drops the row. Window: "Thanks
  from <label(from)>, for the <part> of <work>", the label resolved when the window opens. A Ribbon with no record:
  "A ribbon."
- **Garlands** (call 3): a runtime set of participants, cleared at world close; never saved, checkpointed or sent.
  Drawn on the plaque, at most 8.
- On raising day the plaque window opens for each local seat present, thanks page first.
- `reconcile` line: a `ribbons` row whose cell holds no Ribbon is dropped.

**Failing tests first**
- `a_thanks_cannot_name_its_giver`; `one_thanks_per_participant_per_work`; `home_unbound_and_someone_cannot_be_thanked`;
  `a_thanks_against_a_changed_rev_is_refused`; `a_thanks_left_today_is_found_by_its_receiver_next_week`;
  `two_keys_with_one_label_stay_two_lines_and_route_thanks_by_key`.
- Names: **`field_69_holds_no_name`** (destructure); **`a_ribbon_shows_the_givers_current_label_resolved_at_display`**
  (the giver's roster name changes: the Ribbon follows); `a_host_local_label_is_never_used_for_home_on_either_route`.
- Persona: `thanks_waiting_for_a_are_not_shown_to_b_at_seat_0`; `an_armed_ribbon_drops_on_a_quick_sign_out_and_back_as_a`;
  `a_plaque_window_drops_on_b_signing_in`; `a_thanks_commit_racing_a_sign_in_change_is_refused`.
- `an_armed_ribbon_drops_on_death_world_exit_and_same_frame_reopen`.
- Ribbons: `a_ribbon_can_be_hung_once_per_thanks_and_rehung_after_a_break`;
  `a_ribbon_in_a_foreign_plot_or_commons_is_refused`; `a_ribbon_past_the_cap_is_refused`;
  `restore_drops_a_ribbon_row_whose_block_is_gone`.
- Garlands: `a_garland_is_once_per_participant_per_session_and_draws_at_most_eight`;
  `garlands_are_in_no_save_no_checkpoint_and_no_digest`.
- Plaque: `a_plaque_line_caps_at_16_and_says_and_others`; `a_washed_plaque_names_nobody`.
- GPU: `game_harness_the_work_plaque_lists_deeds_and_takes_a_thanks`; `game_harness_a_ribbon_is_hung_from_the_plaque`.

**Spec edits:** W §4.2-§4.3 as built (no stored names). Copy is drafted here; public copy ships in S9-10.

##### S9-9. Joined play (2 d). Protocol: next free at merge (112 if first). Tag 85. `ItemAction` 17.

All joined wire work is here. One protocol bump. Joiners never place a Keystone or a Foundation Stone (S9-1's guard
stays as it is).

**Wire**
- `PlaceView` appends `works: [Option<WorkView>; 4]`, indexed by id − 1.
  `WorkView { stone: [i32; 3], state: u8, flags: u8 }`. `flags` (per viewer): thanks for you; has garlands; you left a
  garland; a hand is ready. No name, key, count or progress. Sizes pinned both ways (33 bytes with no Work, 47 with
  one; the test pins the measured values).
- `PlaceSent::plan` (places_wire.rs:169-200): interest also takes the source of any halo covering a held column,
  through the halo index (one bucket per held column).
- Packet **85 `WorkView`**, both ways, on the Hearth pattern (hearth_wire.rs, hosted_server/hearth_view.rs):
  - `WorkRequest { target: Stone(cell) | Plaque(cell) | Ribbon(cell), op: Open | Refresh | Close, incarnation, opening: u32 }`.
    The client draws a fresh `opening` at every Open (its window's `Holder.opening`, low 32 bits).
  - `WorkReply { target, incarnation, opening, offer: u32, body: Option<WorkBody> }`, only to the asker, reach-checked,
    refresh at most once per 20 ticks per seat, one open view per seat, body ≤ 8 KiB, `None` once when the view can no
    longer stand. The client drops a reply whose `opening` is not its open window's.
  - The server keeps, per seat, its one open view: `(target, incarnation, opening, offer, offered keys)` (runtime,
    bounded). Joiners receive labels only, never keys; `Home` unbound is "a home player".
- **`ItemAction::Work { stone, opening, op }`** (17). Ops, append-only: `Pick(id)` and `BuildStage` (refused `NotYet`:
  started on the host's own screen), `RaiseHold`, `RaiseLetGo`, `Thank { offer, to_slot, part }`, `ThankWork`,
  `HangRibbon { offer, thanks_slot, cell, face }`, `RaiseAgain` (refused `NotNow`, call 7). An op that names an
  `offer` is served only when `opening` and `offer` both match the seat's open view; else `LookAgain`. Served by the
  same `works::` functions the local seat calls, with `participant(npub)`. Notes 34+: `NotYet`, `NotNow`,
  `AlreadyThanked`, `LookAgain`, `NoRibbonHere`, `NoRoomToRecord`, `SignInToHelp`, `NotRaising`. Moves no item.
- Dispatch: Mirror at hosted_server.rs:3301's `ItemAction` match (beside `Hearth`); Strict as a typed
  `ActionIntent::Item` arm in hosted_server/actions.rs:279 (beside `Hearth`, served in `strict_item.rs`), listed at
  actions.rs:466. A legacy `ItemAction` packet from a Strict seat stays rejected (hosted_server.rs:6265).
- Joined holds: `RaiseHold` on press and every 100 ticks while held, `RaiseLetGo` on release; the 200-tick lease ends a
  silent hold. One hold per participant; a hold is bound to the connection's visit.
- `DiedOf` gains `kept_at_hearth: bool`, set by the authority; the joined death screen (game_loop.rs:9048-9050) reads it.
  The halo death rule turns on for joiners in the same change.
- Keyless guests: `ThankWork` once per visit, in the runtime garland set as a visit token.
- Joined client: opens its plaque window when a Work in view turns finished within 12 blocks (no push); draws the Site
  Board row, the light, a garland, the beam and the raising confetti from `PlaceView`. Its stone view is read-only.

**Failing tests first** (real `HostedServer` + `RemoteClient`, both modes, dedicated and lending host)
- `place_view_names_nobody_and_pins_33_and_47_bytes`.
- `a_host_and_a_joiner_raise_a_lesser_lighthouse` (joiner lays footing cells by hand and holds the Raise; host sets
  the Keystones with hands; lesser, call 10).
- `a_joined_keystone_and_stone_are_still_refused_with_no_free_item_after_s9_9` (both modes; the S9-1 pins rerun on
  the new protocol).
- `a_joined_pick_or_build_stage_is_refused_not_yet`.
- **`a_work_carried_to_a_dedicated_server_waits_at_its_keystones_step`** (rows from a handover; joiners lay the stage by
  hand; the Keystones step never completes; call 11).
- `mirror_and_strict_work_actions_go_through_their_production_dispatchers` (and Strict's legacy packet rejected).
- `the_work_view_goes_only_to_the_asker`; **`a_reply_for_an_old_opening_is_dropped_after_same_frame_close_reopen`**;
  **`a_thanks_with_a_stale_opening_or_offer_answers_look_again`**; `a_stale_offer_after_a_wash_or_restore_answers_look_again`;
  `a_thanks_reply_arriving_after_death_or_world_change_attaches_nothing`; `an_over_long_work_reply_is_refused_by_the_client`;
  `work_view_refresh_is_bounded_per_seat`.
- `a_joiner_with_no_key_counts_for_nothing_and_gives_one_garland_per_visit`.
- `a_joined_hold_lapses_without_refresh_after_200_ticks`.
- `a_joiner_dying_on_the_completion_beat_is_told_what_the_authority_decided` and `..._on_the_interest_change_frame`.
- `a_joiner_outside_every_footprint_but_inside_a_halo_has_the_source_in_interest`;
  `interest_halo_lookups_are_one_bucket_per_held_column`.
- `the_c3d_container_tests_and_shared_container_filters_stay_green`; `joiner_refusals`; forbidden-symbol (packet 85 is
  native-only).
- GPU: `game_harness_a_joiner_lays_a_cell_and_joins_the_raise`; `game_harness_the_beam_draws_from_the_lamp_for_host_and_joiner`.

**Spec edits:** Spec 04 the new version entry (`PlaceView.works`, packet 85 with `opening`, `ItemAction::Work`, notes
34+, `DiedOf.kept_at_hearth`, the interest rule); T §11.3 `PlaceView` table; W §4.2 tag 85; W §7 and T §15 joiner
limits (no joined Keystones or Stones, no joined start, hand-made believed until C3d).

##### S9-10. Docs, public copy, GPU batch, the gate (1 d)

- `docs/authoring/works.md` in the shape of `docs/authoring/trials.md`.
- W "As built (S9)"; T §15 known limits (calls 10 and 11 stated plainly); Spec 05 §16 hard lines, stale constants,
  deferred list and §16.13; Spec 01 §4.1.3 `--no-lend` line.
- The build plan's S9 checkboxes, the allocation table, and S12's stale "Blocks 392 and 393, field 70" lines (build
  plan lines 2628-2633) corrected to 386/387/68 as built, with S12b's use of `works::live_gift`.
- Player guide: `docs/player-guide/who-built-it.md` and a Great Works page (joiners help by hand and at the Raise; the
  Stone and the Keystones are set on the host's screen).
- **Public copy, shipped with the feature release:** `tools/sites/marketing/templates/safety.html`, the sentence Spec W
  §5 names, plus its site test. Nothing claims more than is built.
- Refresh the protocol-dependent park fixtures (`handover/live/park/tests.rs`) at each protocol change.
- Runs: the GPU batch (about 12 names, `--ignored --test-threads=1`, in batches); clippy; wasm; filters `works places
  plan site_board save handover protocol tick_determinism copy_lint socket_lint`; the mutation set (each named recheck
  deleted, its test red); `./check.sh` before main; independent diff review.

**Estimate: about 19 build days** (S9-1 1.5 + S9-2 2.5 + S9-3 2 + S9-4 2.5 + S9-5 2 + S9-6 1.5 + S9-7 2 + S9-8 2 + S9-9 2
+ S9-10 1). **Local-first slice** (S9-1 to S9-8 and S9-10, shipping without S9-9) is about **17**. v2's 18.5 included
the now-deferred "Raise it again together" (1 day); the answers to round 2 add 1.5 days net.

---

#### 5. Deeds (append-only `u8`)

| Kind | Plaque line | Recorded when | Step |
|---|---|---|---|
| 0 | Chose it | the pick (local) | S9-3 |
| 1 | Laid the <stage> | Build step completes: a participant with `laid >= 32`, or the stage's starter | S9-4 |
| 2 | Set a keystone | Keystones step completes: each `Person` setter | S9-5 |
| 3 | Grew the garden | Grown step completes: a planter with ≥ 4 columns in the set | S9-6 |
| 4 | Worked the winch | **reserved, no setter until S8b** | — |
| 5 | At the raising | each present participant of the place at a raising | S9-7 |

A participant appears once per line, in time order. No deed carries a number.

---

#### 6. Hazard checklist

- **F1.** Keys never name a seat; persona and generation come from one `binding_at` (`Stamp::at`); Home is one
  participant with its bound persona. Windows, drafts and armed Ribbons carry a `Holder`; seat-0 commits take the key
  from `commit_if_current`'s binding. Holds carry the Stamp. Tests in S9-3, S9-4, S9-5, S9-7, S9-8.
- **F2.** Check-then-act pairs: pick (one call, one borrow, reserve); stage start (quote with the Work rule,
  `PriceChanged`); Keystone (judge in the pre-debit match, the judged setter carried into the commit after the write;
  joiners refused before debit); Build completion (epoch); Grown (verified bits, funnel drops); Raise (holds judged at
  the beat; lamp and plaque checked in the commit's borrow); thanks (`rev`, offer, binding's key); Ribbon (one
  function); Stop (participant equals starter).
- **F3.** No workers. Packet 85 replies and offer-bearing actions carry `opening` and `offer`; stale ones are dropped or
  answered `LookAgain`. The joined death outcome comes from the authority.
- **F4.** Per-episode state and its reset: holds (step change, release, lease), the Build pass (epoch), garden entries
  (funnel, chunk change, restore), the armed Ribbon, windows (opening).
- **F5.** One function per boundary (§S9-2 table); the fork always re-encodes. No `BlockView` for the plaque or a
  Ribbon. Joined replies carry labels only.
- **F6.** Derived: `rev`, the offer token, the halo index (≤ 9 buckets a halo), the cell and garden indexes, the scan
  epoch, verified bits. No hash of a key or name.
- **F7.** Intakes and caps: `over_cap` before decode, `bounded::decode` under 1 MiB, `validate`; the reservation keeps
  every legal field under the cap (proved by test). Packet 85 request fixed-size; reply ≤ 8 KiB.
- **F8.** No new file. `world.dat` via `save::write_atomic`; fork via `write_atomic` and its mtime copy (save.rs:5026-5038).
- **F9.** Footer row `(86, &[69])`. Round trip per writer; footer-84 and footer-86 fixtures; the exact checkpoint reader
  (bounded_decode.rs:391-398) refuses 84 once 86 is current.
- **F10.** Keys route; labels render, resolved at display by one resolver; field 69 holds no name.
- **F11.** Boundaries with tests on both sides: high ground 11/12; room above; ring solid b+1/b+2; Laid 31/32; garden
  23/24 columns and 2/3 kinds; growth tick −1/0; hold lease 200/201; distance 12.0/12.01; hands ≤ count−1−used and
  half for full; halo 3/6 chunks; light 8 blocks.
- **F12.** Seams named in each step. The mutation set deletes each recheck (judge before debit, judged-setter carry,
  epoch, verified bit, lease, rev, opening, stamp single read, lamp check, reserve, `over_cap`, each wash line, the
  fork re-encode, each `reconcile` line, the Keep reconcile deferral, the authority-only guard, the anchor sleep) and
  confirms its test goes red.
- **F13.** Idle: one `is_empty` per beat and in the funnel and chunk hooks. Under way, world-wide per beat: 512 Build
  cells, 64 garden verifications. Funnel O(1). `safe_at` one bucket. Interest one bucket per held column. View
  refresh ≤ 1 per 20 ticks per seat, ≤ 8 KiB. `bind_home` bounded by the row caps, once per Work.

---

#### 7. Red lines and the Living World hard lines

- **No number about a person.** Deeds are (kind, part, key). `laid`, `planted` and `grown` are working figures: host
  only, never shown, never sent, dropped at every boundary and at step completion. Garlands are never a saved or sent
  number. `no_saved_field_carries_a_number_about_a_person`.
- **Nothing convertible.** A Ribbon and a Work Plaque are never items. No money word. No Bitcoin or sats code.
- **No score, no feed.** The plaque is a record at one Work, shown only there.
- **No data leaves the world.** Field 69 on the operator's machine, holding keys and no names; private views
  request-scoped; washed at fork, export and import; neutralised at handover. No relay, directory or AxeNStax service
  (red lines 1-3).
- **Copy.** "Quiet nights reach further", never "safe". Thanks from fixed parts, no free text. Raising a Work together is
  co-building (red line 4). Public copy ships with the release, to what is built (joiners do not set Keystones).

---

#### 8. Risks

- **Size.** About 19 days. Cut order: S9-9 (ship local-first, about 17).
- **A full Work is rare in S9.** It needs two participants setting Keystones at the host's screen (call 10). Most
  first Lighthouses will be lesser. Opening joined Keystones is the next slice that changes this.
- **`plan.rs` merge with S6b.** Six small edits (§1).
- **The funnel and chunk hooks.** O(1), never allocate; pinned by a cost test and `socket_lint` item 2.
- **The reservation.** Its constant comes from the encoder; a change to `WorkKey` or a row type must re-run
  `row_reserve_covers_the_worst_non_refusable_row`.
- **Authoring.** Three generated Plans need a look pass in the GPU shots. Bundle cost after brotli estimated 10-20 KB.

#### 9. Deferred

- "Worked the winch": S8b. **Joined Keystones and Foundation Stones, a joined start of a Work, and Works on a fresh
  dedicated server: a later slice** (calls 10, 11). **"Raise it again together"** (v2's S9-10): with joined Keystones
  (call 7). A joiner starting a stage build and the stage ghost for joiners: S6b. Enforced hand-made cells for joiners:
  C3d. Player-devised Works: later. The Station (id 2): S12b via `live_gift`. The Library (id 3): S18. The Aqueduct
  (id 4): not scheduled.

---

#### 10. Round 1 answers (from v2, still standing unless Round 2 changes them)

| Item | Change | Where |
|---|---|---|
| B1 Persona isolation | `WorkKey` never names a seat; `Holder`; `commit_if_current`; now one `binding_at` read | §3; S9-3 |
| B2 Fork privacy | Washed in both saves; now no byte-copy path | S9-2 |
| B3 Handover and archive | One wash per boundary; receiver refuses leftovers | S9-2 table |
| B4 Keystone authority | Judge before debit; now the judged setter is carried into the commit | S9-5 |
| B5 Keystone coverage | Cell-keyed by id; movers guarded; `socket_lint`; record is the truth; Home loophole closed by the participant rule | S9-1, S9-5, §3 |
| B6 Socket lifecycle | States table; now one `/we` rule | S9-5 |
| B7 Build completion | Epoch from the funnel and chunk hooks | S9-4 |
| B8 Wire compatibility | 111 blocks only; S9-9 its own bump | §1 |
| B9 Save bounds | Blob, cap, decode bounds; now a reservation with a proof | S9-2 |
| M1-M22, m1-m5 | As in v2 §10, with the Round 2 rows below replacing any that changed | — |

#### 11. Round 2 answers

| Item (round 2 status) | Change | Where |
|---|---|---|
| B1 Persona (PARTLY) | `Stamp::at(seat)` takes persona and generation from one `native_signer::binding_at()` (native_signer.rs:546, :433-436); `works/` may not call `Stamp::now`; commits take the key from `commit_if_current`'s binding; single-read test | §3; S9-1 lint; S9-3 |
| B2 Fork (PARTLY) | The byte-copy branch (save.rs:5026-5027) is deleted; every carried save is re-encoded; field-69-only fixture test | S9-2 |
| B4 Keystone authority (PARTLY) | `keystone_judged: Option<Result<Judged, _>>` beside `hearth_judged` (game_loop.rs:18500), carried to `commit_setter` after the write (:18692) like the Hearth's (:18705); joiners never reach a judge in S9, so `validate_block_edit_as` keeps `Result<(), EditRefusal>` | S9-5; S9-1 |
| B6 `/we` (PARTLY) | One rule: `/we` is never refused by a Work; over a Set socket the funnel clears the setter; into an Open socket it only occupies; the lint allows `works::cell_written` by name and lists `worldedit.rs` as the operator path | S9-5 |
| B9 `fits` (PARTLY) | Per-Work reservation covering setters, `Option` growth, `home_as` rewrite, deeds and raisings; refusable appends ask; maximum proven by test and a random-sequence invariant | S9-2 |
| M1 Step order (PARTLY) | `reconcile` grows one line per step with its own test (stone S9-2, anchor S9-4, setter S9-5, garden S9-6, halo S9-7, Ribbon S9-8); no S9-2 test of anchors or halos | §4 |
| M2 / code check 1 (PARTLY) | Work anchors: settled cells excluded from the quote (`paid_cells` + rule), consume nothing at stamp (`settle_by_standing_bit`) and at restore (`presettle_on_restore`), all in S9-4 | S9-4 |
| M3 Stop refund (PARTLY) | Stop only for the starter's participant, into that seat's bag; every other end spills at the anchor | S9-4 |
| M5 / M6 Garden credit and growth (PARTLY) | Planter captured at planting into `planted` (participant, fixed); any write to a counted top cell drops the column, so a same-kind replacement inherits nothing | S9-6 |
| M7 Raising order (PARTLY) | Standalone hook after the falling/machines block (game_loop.rs:8508-8614), before bloom, mobs and deaths; authority after places (server.rs:2600), before mobs; the shared order stated per path | S9-3, S9-7 |
| M8 Life surge (PARTLY) | `Place::lift_life` on the authority's `Place.life` (places/state.rs:322), saved in field 64; `note_feast` kept only for the client effect | S9-7 |
| M9 Keep restore (PARTLY) | `works::reconcile` deferred on the Keep path and run after `retain_sections` / `apply_layout` (authority_checkpoint/restore.rs:131-132), before presettle (:134); pruned-layout test | S9-2 |
| M10 Opening token (PARTLY) | `opening` in `WorkRequest`, `WorkReply` and `ItemAction::Work`; offer-bearing ops need `opening` and `offer` to match | S9-9 |
| M11 Joined start (PARTLY) | Decided: no joined Stone or Keystone in S9; a fresh dedicated server cannot start a Work (stated); a carried Work waits at Keystones (tested) | §0 calls 10, 11; S9-9 |
| M12 Joined conservation (NOT RESOLVED) | No joined Keystone at all: refused in `validate_block_edit_as` before `settle_joiner_placement` (Mirror) and staging (Strict); no refund grant (only `NoRoom` refunds, hosted_server.rs:6544-6547); "no free Keystone" pinned for a refusal and a possession mismatch | S9-1 |
| M15 `from_name` (PARTLY) | Removed from field 69; one resolver `works::names::label` at display for both routes | §3; S9-8 |
| M17 Budgets (PARTLY) | Halo in up to nine buckets, lookup one bucket; garden needs no single-beat full recheck (verified bits, 64 a beat) | S9-6, S9-7 |
| M20 `--no-lend` (PARTLY) | `tick_construction` filter (sim_machines.rs:331-336) skips Work anchors in a `--no-lend` process; both copies | S9-4 |
| M22 Ribbons and plaques (PARTLY) | Authority-only guard for Work Plaque and Ribbon in `validate_block_edit_as` after the Feast Marker guard (hosted_server.rs:7612), all joined modes | S9-1 |
| New 1 Socket credit and solo completion | One participant rule for sockets, holds, sizing, deeds; Home bound to the owner persona or the first acting persona; hands capped at `count - 1 - used` (Raise `hands - 1`) | §3; S9-3; S9-5; S9-7 |
| New 2 Mirror free Keystones | No joined Keystones; refused before any debit, no grant, no block; pinned both ways | S9-1 |
| New 3 Garden deadlock | Funnel-maintained set with verified bits; completion needs no full recheck in one beat; 65+ column test | S9-6 |
| Code check 2 resumed stamps | Confirmed (save.rs:3554, sim_machines.rs:342); the stamp skip covers them | S9-5 |
| Code check 3 refused fall | Confirmed (falling_blocks.rs:83-89); the guard is in `can_fall_into` (:27) | S9-5 |
| Code check 4 crop author | Confirmed (growth.rs:249); credit no longer depends on it (planter captured at planting) | S9-6 |
| Minor: estimates | 19 days total, local-first 17; header and sum match | §4 S9-10 |
| Minor: footer 84 | The exact checkpoint reader (handover/checkpoint/bounded_decode.rs:391-398, `world()`) refuses any footer but `SAVE_FORMAT_VERSION`, so footer 84 is refused once 86 is current; pinned | S9-2 |

##### Where this plan still departs from the review

- **B5's lint** (as v2): the record is the truth; a new writer elsewhere can at most make a socket Occupied.
- **M13 before S9-9** (as v2): the halo death rule is off for joiners until the authority's outcome is on the wire.
- **Joined Keystones** (owner call 10): instead of building Mirror payment reconciliation, S9 refuses joined Keystones
  and Stones outright. This makes most S9 Lighthouses lesser and leaves a fresh dedicated server without Works.

### S10. Machine admin, grants, limits, approved contacts

**Split (2026-11-24).** S10 builds as **S10a** (this section). The part of B24 that needs a **proof of the live
host** left the Tier 3 sprint as its own project, **"join proof"** (a per-host-start key bound to the channel,
locality judged on-link, `wss://` pins, Keep owner proof, invites bound to one persona): two plan attempts were
reviewed and both showed it needs changes in Fray and the Keep as well as the engine. Its evidence and drafts are
kept outside the repository. S10a builds every part of B24 that needs no new proof (decision 16): the host's
doors, and a book check wherever the engine already verifies the host's persona. What S10a cannot check it
refuses for a non-admin on an administered machine, and leaves as today elsewhere. Nothing S10a ships claims that
a join proves who is hosting.

Spec: B §7.3 to §7.5, §7.7 to §7.9, §9's S10 tests. Native only, except decision 11 (web). No `WorldSave` change:
every record is a local profile file. Branch `tier3-s10a`. Safety work is not cut to "light".

#### Decisions
1. **Two pairings with disjoint permissions** (§7.3). The vendored NIP-46 client gains `perms` on the QR URI.
   The player's pairing asks for `sign_event:21236` and `sign_event:30420` only. The **permissions pairing** asks
   for one new kind only, `ADMIN_RECORD_KIND`, picked from the unused range and never published. The verifier
   accepts an admin record only of that kind, only signed by a key in the admin record, and only with a known role
   (`admin-claim`, `admin-add`, `admin-remove`, `grant`, `revoke`, `approve`, `limits`, `approval-switch`,
   `admins-i-know`). A pasted `bunker://` URI cannot carry our `perms`, so the permissions pairing is **QR only**.
   No existing 30420 verifier can accept the new kind.
   **Enforced in the game as well as the signer:** the vendored client's `sign_event` refuses any kind outside its
   session's allow list (play: 21236, 30420; permissions: the admin kind). The dedicated server's **operator
   pairing keeps its own scope** (attestation renewal and kind 27422): the allow lists apply to the play and
   permissions sessions only. On an administered machine player sign-in is **QR only**, and a play session paired
   before S10 or without `perms` (pasted or restored) is ended when the first admin claims, so every player
   re-pairs once.
   **The first claim** is an atomic transition from zero admins (no system and no user record): a self-signed
   `admin-claim` is accepted only then; every later `admin-add` / `admin-remove` verifies against the membership
   trusted before it. A second self-signed claim fails.
   **What the admin sees:** before any record is signed the game shows who, what, once or always, and a four-word
   check phrase; the same phrase is the record's readable content; a record whose phrase does not match the
   request shown is refused.
2. **The permissions pairing** has its own `BunkerSession`, session file `profile/admin_session.json` and state
   (never the global sign-in `MANAGER`), app name "Axe'n'Stax permissions", and never calls `complete_sign_in`.
3. **New personas need an admin's yes, at every way in** (§7.4). Checked after the signer returns the key and
   before anything is persisted, and at startup before a cached identity is published as owner or its stores are
   opened (`init_identity`). **Proof of possession:** on an administered machine a fresh sign-in and a restore both
   end with the signer signing a local challenge (kind 21236, audience tag `axenstax-local-signin`, a fresh nonce),
   verified under the claimed key, before seat 0 is published or any store opens; until then the player is signed
   out (offline means signed out there). A signer that reports a key it cannot sign with gets nothing.
   `verify_auth_event` refuses the `axenstax-local-signin` audience, so the challenge cannot be replayed as a join.
   An admin who chose "Ask on my phone each time I play here" is never restored. A refused persona is signed out
   with "An admin of this computer needs to say yes first" and an "Ask" (an `approve` request over the permissions
   pairing). Nothing is written for it.
4. **Per-persona stores** (D6). The contacts mirror, `keeps.json`, `my_servers.json` and the Signet grant and
   snapshot live in `profile/personas/<npub hex>/`; the Signet worker is re-pointed on every persona change.
   **Migration copies**: on first run the mirror, `keeps.json` and `my_servers.json` are copied into the folder of
   the persona signed in then (or the first to sign in); the install-level files stay, and the client stops
   reading them. **The Signet contacts grant is never migrated** (it names no owner): its files stay in place for
   the dedicated server, the client never reads them again, and that persona re-pairs the sync. **Its blocks are
   carried** as a machine-wide block list, tightening only, applied to every persona until an admin clears it (or,
   with no admin, the persona that re-paired). **Kenspeckle rows are scoped**: the importer keeps `ownerPubkey`; a
   row shows only in the book of the persona it belongs to, and an unscoped row needs approval whatever the
   approval switch says. Signed out = an empty book. Processes with no interactive sign-in (the dedicated server)
   keep the install-level files. `contacts_dirty` is set on every sign-in and sign-out.
5. **Approvals and the book** (§7.4). `approve` records (subject persona, contact npub, or no contact = "may play
   here"). An admin needs none. **The book is the existing play rule** (`Kin` or `Kith`; a `Stranger` visit row
   and a hear-only `Ken` row never count) **and** household approval for a non-admin. Existing contacts of other
   personas count only once approved. "New contacts need my yes" is itself a signed `approval-switch` record: an
   unsigned or non-admin change leaves approval on. "Games on this network" keeps today's rule where LAN play is
   allowed: a signed-in player joins without being a contact.
6. **Capabilities** (§7.5): `can()` as the spec; default deny; every capability its own line; no bulk grant; no code
   outside the verifier can make a grant (private constructor). `LanPlay` is allowed with no grant only on a
   machine with no admin; how it is enforced is decision 16. **`Sats` is reserved only**: no page line, request
   or grant path names it, the verifier rejects a `Sats` grant, and the existing `charter_allows_sats` flag is
   untouched. With no admin, no step-up is offered anywhere.
7. **Revocation takes effect at once**: `can()` is evaluated at each use, never cached at join; a `revoke` record
   re-resolves the host seat's chat level immediately. Disconnecting the permissions pairing stops new records
   only; "Revoke" on the admin page withdraws one.
8. **Chat only tightens.** Delivery checks both parties and every remote seat's ceiling is at most `Approved`, so
   `ChatAnyone` cannot work without the joiner presenting its grant to the server (a wire change). S10a builds the
   `ChatAnyone` capability, verifier and resolver but **no admin line and no request for it**. S10a builds: the
   typed chat limit (`Blocked`), the receive filter (a client drops a line from a non-contact), decision 9, and
   `guardian-policy.json` folded in (the tighter wins; it can never raise). The world room is untouched.
9. **A shared screen takes its tightest seat, per line.** A seat with no persona has no chat, so while one is
   present no chat line is shown on that screen, and the visible history is hidden when seats change.
10. **Limits** (§7.5's eight; signed `limits` records, per player or machine-wide; seats with no persona take the
    machine-wide ones), wired where an entry point exists: every join arm, both host actions and the invite
    re-mint, typed chat, the Grown-up panel (draw site and checkbox; settings stay per device). Railway, Plan
    files and guests: stored and shown; S11, S12 and S15 read them.
11. **The web build has no network join.** A keyless network join is allowed only on the local network (§7.5), and
    a browser cannot tell a local server from a stranger's same-origin one: the wasm "Join Game" arm and the kiosk
    auto-join leave the web build. No admin code reaches wasm (forbidden symbols: `admin.json`, `grants.json`,
    `admin_session.json`, `/etc/axenstax`).
12. **Look-alike warning** on every surface that shows a persona's name: friends column, join toast, approval
    prompt, admin page, the in-world player inspector, delivered chat, the operator roster and command completion.
13. **Whole-computer lock: the reader only** (system record first; Linux `/etc/axenstax/admin.json`, Windows
    `%ProgramData%\axenstax\admin.json`); no writer and no offer on the admin page yet. Recovery text exactly as
    the spec; no steps on any player-facing page.
14. **The hosting panel** (§7.7): sign-in, allow and block lists, chat level and `standing_deeds` on one page.
15. Remove `is_child` everywhere (fixtures included).
16. **Joins and doors without host proof** (B24, B25, B29; the rest is join proof's).
    - **Host side, every machine.** The engine reads the door Fray reports for each peer (`HostEvent::PeerJoined`'s
      `admitted_by`, ignored today) and carries it to admission. "Host Game"'s **code door** (and any Fray invite
      door) admits only a persona in the host's book (decision 5; the joiner's persona is already verified by its
      join auth event); a signed-in stranger with the right code is refused. The **LAN door** keeps today's rule
      (sign-in) where `LanPlay` is allowed and admits nobody where it is not. Fray has no beacon-off mode, so with
      `LanPlay` off the room is still announced on the network but its LAN door admits nobody.
    - **Joiner side, every machine, where the host's persona is already verified:** the online contact and invite
      joins (`JoinStep::Ready{host_persona}`) and a pinned dedicated join (the operator proof) go ahead only when
      that persona is in the joiner's book (for a non-admin, approved). A stranger's genuine invite is refused.
    - **Joiner side, where no host persona is proven** (a room code, an unpinned address, a Keep): refused for a
      non-admin on an administered machine with "An admin of this computer needs to turn this on" (no line opens
      it until join proof); unchanged elsewhere until join proof.
    - "Games on this network": refused where `LanPlay` is off; otherwise today's rule (sign-in, not a contact).
    - The limits "play in other people's worlds" and "host for others" hold at every join arm and host action.

#### Spec amendments (the branch's first commit, with this section)
§7.3: the permissions pairing is QR only, and on an administered machine so is player sign-in; the record kind is
the new admin kind, never 30420. §7.5: a disconnect in the signer stops new grants only ("Revoke" withdraws one);
`ChatAnyone` has no admin line until grants travel on the wire; the web build has no network join; `LanPlay` is
enforced by door until join proof can judge a peer's address; B24's host proof is the "join proof" project, and
until it lands a join with no proven host is refused for a non-admin on an administered machine and unchanged
elsewhere. The whole-computer lock has a reader and no writer.

#### Build steps (one agent each, through the wrapper)
- **G1** records and capabilities: the kind, the `perms` patch, per-session allow lists with the scope persisted
  on the session (old files read as unscoped; the operator scope explicit), the verifier and roles, the
  first-claim transition, the check phrase, `Sats` rejection, `capability.rs`, the system-record reader, the
  `axenstax-local-signin` audience refusal.
- **G2a** per-persona stores: folders, copy migration, the Signet grant left in place, carried blocks, Kenspeckle
  scoping, the dedicated server's install book, `is_child`.
- **G2b** the persona gate: approvals and the switch, the book rule, the new-persona gate at both ways in, the local
  challenge, restore after confirmation, "ask each time", the unscoped session ended at the first claim.
- **G3a** joins and doors (decision 16) and the two play limits at every join arm and host action.
- **G3b** the other limits, chat (8, 9), revocation at use, the look-alike line.
- **G4** the admin page and permissions pairing UI, the hosting panel, the web join rule, the forbidden symbols,
  copy lint, docs (CLAUDE.md, Spec 08, the world-chat foundation doc, the operators guide, "For grown-ups").
Then an independent diff review (3 rounds at most), GPU batches and `./check.sh`.

#### Tests (B §9's S10 names where they exist)
G1: `every_capability_is_denied_without_a_grant` (a `Sats` grant is rejected even from an admin),
`no_code_outside_the_verifier_can_make_a_grant`, `a_grant_signed_by_a_non_admin_is_ignored`,
`there_is_no_grant_that_opens_more_than_one_line`, `a_limit_can_only_turn_things_off`, `once_ends_when_the_game_closes`,
`the_system_record_wins_over_a_per_user_one`, `an_install_with_no_admin_offers_no_step_up`,
`a_play_pairing_cannot_sign_a_claim_or_a_grant`, `the_play_pairing_asks_only_for_play_kinds`,
`the_permissions_pairing_is_qr_only_and_asks_only_for_the_admin_kind`,
`no_30420_verifier_accepts_an_admin_record_and_the_admin_verifier_accepts_no_30420`, `a_second_self_signed_claim_fails`,
`a_restored_operator_session_still_signs_admin_commands`, `the_record_shown_and_the_record_accepted_agree`,
`the_local_signin_audience_does_not_pass_the_join_verifier`, `an_old_session_file_reads_as_unscoped`.
G2a: `contacts_are_per_persona_and_a_sibling_sees_none_of_them`, `the_signet_grant_is_never_migrated`,
`a_carried_signet_block_still_refuses_a_mirrored_contact`, `the_dedicated_server_still_reads_the_install_book`,
`the_dedicated_server_reads_its_book_after_a_client_migration_on_the_same_root`,
`two_siblings_with_approval_off_see_only_their_own_kenspeckle_rows`.
G2b: `a_new_persona_cannot_sign_in_until_an_admin_approves` (and nothing is written for it),
`a_signer_reporting_an_admin_key_it_cannot_sign_with_is_refused`, `a_substituted_identity_cache_opens_nothing`,
`ask_each_time_is_not_restored_on_restart`, `a_restored_unapproved_identity_is_not_published_after_an_admin_appears`,
`a_pasted_session_is_ended_when_an_admin_claims`, `an_unsigned_approval_switch_change_leaves_approval_on`,
`a_former_contact_left_only_as_a_visit_row_cannot_join_or_be_admitted`, `an_unapproved_contact_is_not_admitted`.
G3a: `a_room_code_or_link_admits_nobody_the_host_has_not_chosen` (the room-code and Fray-invite doors; a bound
online invite is join proof's), `a_server_whose_operator_is_not_a_contact_cannot_be_joined` (pinned),
`a_strangers_genuine_invite_is_refused`, `a_server_that_cannot_prove_its_operator_is_refused` (for a non-admin on
an administered machine; everywhere is join proof's), `an_unproven_host_is_refused_for_a_child_and_unchanged_elsewhere`
(room code, unpinned address, Keep), `lan_play_is_off_on_an_administered_machine_until_its_line_is_on` (both
doors), `a_machine_with_no_admin_plays_on_the_local_network_as_before`, `two_signed_in_non_contacts_play_on_an_allowed_lan`,
a test per play limit at each arm.
G3b: `a_revoked_grant_stops_at_once`, `chat_with_strangers_is_off_until_its_own_line_is_on`,
`an_operator_can_still_tighten_chat`, `no_chat_anyone_line_or_request_exists_yet`, `a_shared_screen_takes_the_tightest_seat`,
`an_unidentified_seat_hides_all_chat_and_history`, `a_look_alike_name_is_called_out` (each listed surface), a
test per other wired limit.
G4: `the_web_client_cannot_join_an_arbitrary_url`, `the_hosting_panel_reaches_every_built_operator_control`, the
forbidden-symbol entries, copy lint.
Not S10: the guest and travelled-grant names (§7.6, S15) and `the_web_build_contains_no_plan_file_or_gate_code`
(S11, S12).

#### Known limits
No join proves who is hosting (join proof): a verified host persona is the one the existing join already verifies,
and a sibling's still-valid runtime attestation on a shared machine can stand for another (join proof's first
item); on a machine with no admin a room code, an unpinned address and a Keep join as today; a Fray LAN token can be
passed on beyond the house by someone in it; with `LanPlay` off the room is still announced on the network;
`ChatAnyone` has no admin line until grants travel on the wire; a signer that ignores `perms` can still be asked
for an admin record by a modified game (an unmodified game never asks the play session); a disconnect in the
signer stops new grants but does not revoke old ones (Revoke does); the whole-computer lock has a reader and no
writer; a forwarded online invite or Keep guest pass admits its first holder (join proof, and the Keep lane).

### S11. Maker's mark, world names, Plan files, folio, refused marks (plan, 2026-11-24, rev 4: final; round 3 answered by the session as T<n>)

Spec: B §3 (all of it; this plan follows it and lists only what the spec leaves open) and §9's S11 tests.
Evidence: the S11 code survey kept with the session notes (E.<section>). Builds after S10 merges (its limits) and S6a
(the wash, the keep, `design_hash`). Branch `tier3-s11` from journey-spec. Marks and files native only.

**Status (2026-11-29): S11 is BUILT on branch `tier3-s11`, independently reviewed once (0 blockers, 2 majors, 6 minors) and
fixed (the one deferred minor, m4, is in S6b's "From S11" list). What was built is B §3 "As built (S11)"; protocol 108,
save layout revision 14, `WorldSave` fields 66 and 67.**

**Scope: local seats.** A joined capture reaches the authority only as a marker (E.0.1) and plaque rows never reach
a joiner (E.0.2). These go to S6b, named there: (a) the authority records a joiner's maker row only from the body
uploaded **at that joiner's own capture** (an upload of a held or file Plan never credits the uploader);
(b) "Drawn here by" and "holds this mark" reach a joined viewer through S6b's plaque view; (c) the joined "Open a
Plan file" upload; (d) the joined "Show this is mine" request and reply; (e) **the authority checks a joiner's
reported capture against its own world** (the cells must be what that area holds; today the server mirrors a
client's mint even when its checks disagree, `hosted_server.rs:3139-3154`), with the test
`reporting_a_held_plan_as_a_capture_never_writes_a_maker_row`. S11 has one wire change: the `PlanData` version that carries the mark key (T1).

#### Decisions (session, owner-delegated; each answers E.I<n> or a round-1 review item R<n>)
1. **Field numbers at merge** (E.0.4): the two tables take the next free `WorldSave` numbers when S11 merges.
2. **`plan_makers`** (§3.1; R4, R5; round 2 items 2, 3, 13): `BTreeMap<DesignHash, MakerRow { drew:
   Option<AuthorKey>, holds: BTreeMap<MarkKey, AuthorKey> }>`. `drew` is the world-local key of the first capture
   in this world, set once, never overwritten (§3.8), and may be absent (a Plan that only arrived). `holds` binds
   each proven claim to the particular mark it proved, so two independent captures of one shape keep separate
   claims. The plaque **and** the Plan's inspect window show "Drawn here by <name>" and "<name> holds this mark"
   for the mark that item or plaque carries. <name> is the roster name when present; otherwise "someone who played
   here" (an npub key) or "player <n> on this computer" (a local seat key); no name text is saved. **World export drops the table and
   import clears any incoming rows** (R1); handover maps seat 0 to the source npub and drops rows of seats with no
   proven identity (credit, not ownership, so the row goes rather than refusing the handover as
   `places_save::neutralise` does for ownership).
3. **`plan_marks`** (§3.2; R3; round 2 items 1, 2, 4): keyed by the Plan item's **body marker** (`plan::marker`,
   the key `plan_store` uses), so each body carries its own marks and two captures of one shape never share a slot:
   `Marks { mark: Option<Mark>, ancestors: Vec<Option<(DesignHash, Mark)>> }`, ancestors in derivation-chain order,
   **each with the design hash its mark signed**, so a parent mark verifies in a world that never saw the parent.
   Save As appends the parent's own (design hash, mark); a plaque copy, a file and a folio entry carry the whole
   set. Export keeps the table but **verifies every mark against its design hash and drops a bad one**. A mark
   shows as **two words only** (§3.2), never hex. Spec §3.2 and §3.3 are amended to this shape.
4. **The mark travels by default** (R2): S11 never asks for `NameTravels`. That grant only gates attaching a
   persona name (S14).
5. **Mark secrets** (R6; round 2 item 11): `profile/personas/<npub>/plan_marks.json` for a signed-in persona (D6).
   A signed-out native capture still gets a fresh mark (credit travels) and records the local seat as `drew`, but
   its secret is **not kept**: signed-out seats share one device and cannot be told apart later, so only a persona
   can claim a mark or keep a folio. Atomic 0600 writes; at most 8,192 rows (oldest dropped); the read is bounded
   (2 MiB) before parsing; missing or corrupt starts empty (R14).
6. **The `.axeplan` file as §3.3** (R7, R8; round 2 item 5): magic, version, PlanData, mark, ancestor (design hash,
   mark) pairs; every text field blanked and `captured_at` zeroed on write **and again on read**; **every chain
   link's `plan_hash` is zeroed too** (it is a content hash over the private title, so a guessed name could be
   confirmed against it; lineage across worlds rides the ancestor pairs instead); at most **512 KiB**, checked before the
   read; the bounded decoder rejects trailing bytes and bad lengths; every mark is verified against the recomputed
   design hash and a failing one is dropped; `plan_wash::is_sound` must hold before the body is stored, shown,
   rotated or paid for. The generated name is shown after import, never written.
7. **"Show this is mine"** (§3.4; R5; round 2 item 10): the host sends a fresh nonce; the client signs
   `SHA-256("AxeNStax/plan-claim/v1" || nonce || mark key || design hash || world session id || claimant key)` with
   the secret for the mark on the displayed item or plaque; a proof is used once. On success `holds[mark] =
   claimant`; `drew` is untouched.
8. **The folio** (§3.3; R12): per persona only (`profile/personas/<npub>/folio.json`; signed out: none),
   every Plan the player has held: own captures, opened files, gifts and plaque copies, recorded on acquisition for
   the seat that acquired it. An entry holds design hash, body marker (to find the body in `plan_store` after a
   restart), generated name and mark set. At most 1,024 entries; bounded read (R14).
9. **The Drafting Table gets its own action** (R11): "Open a Plan file" and "Draw from your folio" work with no
   Builder present, cost 1 Blueprint Paper through the payment and inventory steps F3 built (shared, not
   `take_local` itself), and a failure debits nothing and adds no folio entry. A drawn body is washed and not a
   Master.
10. **File actions are checked when they happen** (R10; round 2 items 6, 7, 8): the picker's request carries the
    seat, world and persona that asked; the worker re-checks them, and the limit, **immediately before any I/O**
    (a stale or denied export creates or overwrites nothing); reads go through a capped reader (the stream, not
    only the size first seen). "Bring Plans in" gates every incoming route, **the `/import` command included**
    (checked before it reads; its compressed read is bounded too); "send Plans out" gates writes; the two are
    independent. `plans_from_outside` governs admission only (file opens and folio draws), never export.
    Refused marks (decision 12) are checked on a file open and a folio draw **before payment**.
    **Naming your copy** (§3.5; round 2 item 14): the inspect window gains "Name your copy" for the holder; the
    name lives in this world and is blanked on file write.
11. **`plans_from_outside: host | members | anyone`** (§3.6; R9): default `anyone` on a home host, `host` on a
    dedicated server; `members` is the host's contacts at Kin or Kith plus local seats. It applies to file opens and
    folio draws alike. A home host sets it on the hosting panel; a dedicated server by flag.
12. **Refused marks** (§3.6; R13): `refused-marks.txt` lines are two words or hex (two words refuse every mark with
    those words: the host's choice, stated on the panel). The hosting panel has an entry box and a "Refuse this
    mark" button on the plaque window for the host. A Plan is refused when its mark **or any ancestor mark** is
    listed; the check runs at the copy action and at upload, against the list as it is then (an open window does
    not keep a stale answer). The read is bounded (64 KiB); an oversized or unreadable file keeps the last good list.
    **Removing a refused build** (round 2 item 12): the ordinary block edit under the world's ordinary rules; a
    Commons still protects its authors from everyone, the host included. Spec §3.6's "always allowed" is amended
    to say so (a host who wants it gone can remove the Commons Stone first, as today).
13. **Web and Android** (E.I14, I16): web makes and reads no marks or files; a web capture travels unmarked. Android
    makes marks; its file actions are absent (no picker there).
14. **Accepted as they are** (E.I15): `design_hash` ignores `kind`; the first capture of a shape is its maker.
15. **Which worlds hold the tables** (E.I19): `Keeps` keeps them; `Asleep` saves them back byte for byte; `Off`
    holds none. Both tables enter `sim_digest` and the Keep checkpoint (E.I18).

#### Round 3 answers (session, final; these override the decisions above where they differ)
- **T1, T2: the mark rides the item, not the body.** Two identical bodies share a marker, and developing a Plan
  changes its marker, so a mark is never found by marker. The Plan item and the plaque row gain an optional
  `mark: Option<MarkKey>`. **True cost (checked 2026-11-24):** `Item::Plan` holds the whole `PlanData`
  (`item.rs:616`) and bincode is positional, so the key is a new trailing `PlanData` field behind a bumped
  `PlanData.version` with a version-aware decode for old bytes. That is **a save layout revision and a protocol
  bump at S11's merge** (bags, chests, graves, the joiner's window sync and Plan files all carry `PlanData`), and
  the `.axeplan` contract's "PlanData, unchanged layout" is amended. H1 owns the migration and its tests
  (`an_old_save_and_an_old_plan_file_load_with_no_mark`).
  `plan_marks` becomes `BTreeMap<MarkKey, MarkRow { design_hash, sig, ancestors: Vec<Option<(DesignHash, Mark)>> }>`:
  the row holds its own signed design hash, so export verifies it with no cached body. Developing a Plan keeps the
  item's mark key. Test: `identical_bodies_with_different_marks_survive_develop_and_reload`.
- **T3, T4: admission rebuilds the chain.** A file open **and a folio draw** both go through one admission path,
  which replaces every chain `plan_hash` with `SHA-256("AxeNStax/plan-file-link/v1" || design hash)` (the
  ancestor's design hash where its pair is carried; else `|| child design hash || link index`). Build counts
  stay distinct per design and no value can confirm a private title. Tests:
  `two_file_designs_keep_separate_build_counts`, `a_folio_draw_carries_no_private_title_hash`.
- **T5:** the admission path runs `is_sound` on every body (file or folio) before preview or payment.
- **T6, stated limit:** refusing descendants holds for the ancestry a Plan carries; a maker can strip it, and an
  unmarked file escapes. The hosting panel and operator page say so in plain words.
- **T7:** `drew` records the persona key when the capturing seat is signed in, else `Anonymous`; handover maps only
  persona keys, never a seat. Test: `a_signed_out_capture_stays_anonymous_after_handover`.
- **T8:** the web build drops every incoming mark on import (it cannot verify) and exports none; a native world that
  passes through the web loses its marks (stated limit).
- **T9: bounded tables.** `plan_makers` and `plan_marks` together are capped at 2 MiB encoded and ancestors at 32
  generations (the oldest dropped). The check runs before a capture or claim commits: past the cap a capture still
  captures but gets no mark and no row, and a claim is refused with a message. Test:
  `a_capture_past_the_table_cap_is_unmarked_and_the_world_still_reopens`.
- **T10:** `/import` rejects a schematic whose declared size passes the Plan bounds, or whose index count does not
  equal its declared volume, before any allocation beyond the header.
- **T11 (to S6b):** the authority's capture check uses a bounded scan that stops as soon as it leaves the capture
  envelope. Test there: `an_oversized_connected_wall_costs_the_host_a_bounded_scan`.

#### Build steps (one agent each, through the wrapper)
- **H1** `plan_mark.rs` (keys, sign, verify, two words, secrets files), both tables and fields, capture writes the
  row and the mark, Save As carries ancestors, export/import/handover rules, digest.
- **H2** plaque and inspect lines, "Show this is mine".
- **H3** `.axeplan` read and write, the folio, the Drafting Table action, the limit checks at the action.
- **H4** refused marks, `plans_from_outside`, the panel controls, web gates and forbidden symbols, docs (B §3 as
  built, the operator page), the S6b items above written into S6b's plan section.
Then the independent diff review (3 rounds at most), GPU tests in batches, `./check.sh`.

#### Tests (beyond B §9's S11 list)
`an_exported_world_has_no_maker_rows_and_keeps_marks`, `an_imported_world_brings_no_maker_rows`,
`a_marked_plan_exports_its_mark_with_no_name_or_key`, `a_derivative_carries_its_parents_marks_through_file_and_folio`,
`a_descendant_of_a_refused_mark_whose_parent_never_reached_this_world_is_refused`,
`drawn_here_by_shows_on_the_plaque_and_the_inspect_window`, `a_claim_in_a_second_world_sets_holds_and_keeps_drew`,
`a_reused_proof_is_refused`, `a_signed_out_capture_gets_a_mark_and_records_the_seat`,
`the_plan_file_has_no_text_and_rereading_blanks_again`, `a_file_of_512_kib_plus_one_is_refused_unread`,
`a_small_malformed_file_is_refused_and_nothing_is_stored`, `a_renamed_local_copy_exported_again_carries_no_name`,
`dedicated_defaults_to_host_and_home_to_anyone`, `a_folio_draw_obeys_plans_from_outside`,
`a_denied_file_action_and_a_stale_picker_result_change_nothing`,
`the_drafting_table_draws_without_a_builder_and_a_failed_draw_debits_nothing`,
`a_gift_and_a_plaque_copy_enter_the_folio_of_the_right_persona`,
`an_oversized_refusal_file_keeps_the_last_good_list`, `a_refusal_added_while_the_plaque_window_is_open_applies`,
`a_two_word_refusal_refuses_every_mark_with_those_words`,
`a_parent_mark_verifies_with_different_cells_in_a_world_that_never_saw_the_parent`,
`two_captures_of_one_shape_keep_separate_marks_and_claims_after_reload`, `a_claim_before_any_capture_then_a_capture_keeps_both`,
`an_export_drops_a_hand_edited_bad_mark_and_keeps_a_good_one`, `two_files_with_different_private_titles_are_byte_identical`,
`the_import_command_obeys_bring_plans_in_and_reads_nothing_when_denied`, `a_stale_export_writes_no_file`,
`a_refused_folio_draw_costs_nothing`, `an_export_is_allowed_when_imports_are_restricted`,
`a_claim_signature_is_domain_bound`, `a_signed_out_capture_is_marked_but_not_claimable`,
`the_maker_line_after_the_maker_leaves_or_the_seat_changes_hands`, `naming_a_copy_then_exporting_and_drawing_it`, `a_joined_capture_writes_no_maker_row`,
`an_asleep_world_saves_the_tables_back_byte_for_byte`, `handover_maps_seat_0_and_drops_unproven_seats`.

#### Known limits
Joined players get no maker rows or plaque lines until S6b; a Plan's mark can be shown as yours only on the device
(and persona) that made it, and never if it was made signed out; a Commons protects a refused build's blocks; one maker per shape whatever its kind; a web capture stays unmarked; a two-word
refusal is broad by design.

### S12. The Station and the Gate

**Status (2026-11-29): S12a (the crafted arch and the Gate between two home hosts) is BUILT on branch `tier3-s12a`, independently reviewed once (0 blockers, 1 major, 9 minors) and fixed; what was built is B §5 "As built (S12a)" (blocks 386 and 387, `WorldSave` field 68, save layout revision 15, protocol 109, in place of the 392, 393 and 70 below). S12b, the Station, waits on S9.**

- [ ] **Read first:** the join handshake, sidecar saves, contacts storage and visible-identity sections of the
      as-built identity survey were not read when this plan was written; S12 leans on all four. Re-survey
      `online_prep`, `online_join`, `online_admission`, `world_exit::leave_world`, `contacts.rs` and the sidecar
      save before writing code, and correct B §5 where the code differs.
- [ ] The crafted arch and the one-working-arch-per-world rule (B28); this part needs S10 and S11 only, not S9,
      so two friends can join worlds before any Great Work exists.
- [x] The Station Work definition (id 2) and its gift (4 more arches for its place, 2 for a lesser Work); needs S9.
      **Built 2026-12-08 (S12b)**: `assets/works/station.json` + `works::station_gen`, gift kind `Junction`, the working
      arch became a set (`gates::working_arches`); no save or wire change. B §5 and W §3.7 "As built (S12b)".
      S12b reads the gift with `works::raise::live_gift(world, place, 2) -> Option<u8>` (built in S9-7: the size code, lesser or full, while
      the stone stands and the Place is that incarnation and alive).
- [ ] `ItemAction::Gate`: set or clear an arch's destination, host only, contacts only (B §5.5).
- [ ] The host-with-guests refusal, the home line file and the way home (B §5.3).
- [x] Blocks 386 and 387, `World.gates` (field 68), destination picked from the host's contacts, per-viewer naming
      (S12a as built; corrected 2026-12-06 from the planned "Blocks 392 and 393, field 70": 389 to 392 and field 69
      are S9's).
- [ ] `arriving_from` in the offer, `NoLine` in the answer, the join field; arrival seating in a cart.
- [ ] Client `Transit`: background preparation on the run-up, per-viewer lamp, `begin_transit`, the failure path
      back to the lobby with a return button.
- [ ] The admin's "Railway travel" limit honoured. Forbidden symbols for web.
- [ ] The Keep arch (B26): the lit keystone and steady lamp drawn when the world runs on a Keep. B §5.2 to §5.5
      stand for worlds hosted from a player's own computer; add the Keep case (the world stays up when its owner
      rides out; the way in is the Keep's) after re-reading the Keep join code.
- [ ] Owner test between two home hosts who have chosen each other; a second with a Keep end when one exists.
### S13. Letters and visas
- [x] B §5.6 as decided on 2026-12-09 (decision 09 option A, owner: "go with your recommendation"): letters are
      host-side passes (`<world dir>/letters.json`, 30 days, no signature), written from the arch window with
      `TravelBeyondContacts`; visas are not built. See B §5.6 "As built (S13)".

### S14. Names that travel
- [x] A name on the Plan file, written only with `NameTravels` (decision 09 option B: a persona-signed statement,
      kind 27425, on the play pairing; `.axeplan` version 2). See B §3.4 "As built (S14)".
- [ ] Public claiming of past marks (B §3.4): not built.

### S15. Guests on a shared machine
- [ ] **Read first:** how a signed-in persona reaches its own Keep and its Stash from another machine, and
      `leave_world` and sign-out, to see what must be wiped. Local-game guests can be built before the Keep is
      finished; carried profiles and grants cannot.
- [ ] The guest policy (Off, Local only, Local plus grants); guest sign-in gated on an approved contact.
- [ ] Travelled grants: scope "home", 30-day expiry, renewal, accepted only when the signer is in the host
      admin's "admins I know" list (keys only); the tightest-seat rule.
- [ ] Wipe at sign-out. Tests: the B §9 list from
      `a_guest_with_no_grant_has_the_local_game_only` to `a_shared_screen_takes_the_tightest_seat`. A guest's
      profile, worlds and travelled grants come only from the guest's own Keep; with no Keep the guest plays the
      local game.

### S17. No storage on servers the player does not own
- [x] The read-first survey of B §1a, written into the spec as a table before any edit.
- [x] Remove or disable public storage paths; keep handshake and sign-in; the backup switch points at a Keep or is
      absent (absent: the Stash surface removed, kind 1099 expires; B §1a "As built (S17)"). The outbound-writes
      test, `nothing_is_stored_on_a_server_the_player_does_not_own` (B §9).
- [ ] Open: the backup to a Keep ("Back up to my Keep") once the Keep pipe carries a backup message; the owner
      calls on KithMoot `/room` and the Server Card's relays (B §1a).

### S18. The Library (needs the Keep finished, S6b and S9)
- [x] Work id 3 definition and its gift (W §3.7 "As built (S18, the building)"): no new block; the shelf is read at the
      plaque on the lectern, and `works::library::standing` gives its room.
- [ ] The shelf holds the drawings their makers chose to leave (W16, §3.7a); anyone admitted may take a copy through `ItemAction::PlanCopy` with a Library slot as the source
      (B §2). It uses the world's Plan keep from S6a and the joined copy from S6b.
- [x] Offered only in a world that lives on a Keep (B25). In any other world the Cornerstone's window shows it greyed with
      "A Library needs a Keep to stand on."
- [ ] The Library's list holds Plans, never names: a Plan's maker shows only as the two-word mark (B §3).
- [ ] Tests: a Library in a Keep world lets an admitted joiner take a copy; a world not on a Keep cannot start it;
      an exported world keeps the Library and drops any names.
- [ ] Also test: only the maker can leave a drawing; a Library copy can be a capture's parent and a plaque copy
      cannot; taking a drawing down leaves copies and buildings alone; a lost save leaves nothing on the shelf; the
      shelf survives the last plaque, a quiet place, a broken Library and a lesser Work becoming full.

### S16. Voice (parked)
Do not build. The owner parked voice until the rest of this plan and the Keep are settled; it is then specified
afresh from the parked draft and built as its own piece of work. The draft's `VoiceKey` tag 82 now belongs to the
Hearth view (S1); voice takes the next free tag when it is specified.

## How detailed this plan is
S0 to S4 have files, tasks and done-when and can be handed to a builder as written. S5 to S15, S17 and S18 are
task outlines against a full spec; each needs its file list and done-when written by the session that starts it,
after a short re-read of the code it touches (the engine will have moved by then).

## What to tell the owner at each merge
Per slice: what a player can now do, in two lines; which checks ran (`./check.sh`, and any `HeadlessGame` tests run
locally); what to look for in play; any number that looked wrong. Packaged builds (deb, AppImage, APK and web all
carry gameplay slices) are made for a tester release, not per slice, one build at a time, with the Android and
split-screen checks of the Gates constraint.
