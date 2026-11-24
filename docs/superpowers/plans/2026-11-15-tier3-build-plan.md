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

## Global constraints (every task implicitly includes these)

- **Red lines** (`CLAUDE.md`): no directory; no AxeNStax-operated server or relay in any path; no central data; never
  positioned as a social product; no bypass path for a safeguard. Each spec has its own red-line section; a slice
  that touches networking, identity, discovery, data or public copy re-checks it before merge.
- **The web taster stays anonymous and offline.** Nothing from S6, S10 to S15 and S17 may appear in the wasm
  bundle; add each new native-only symbol to `tools/smoke/forbidden-symbol.mjs`. Places, Works and freedoms (S1 to
  S5, S7 to S9) are gameplay and do compile for web single-player.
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
  Site Board is read-only (its job requests are untyped). No new believed-items path.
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
| Blocks | 381 Hearth (S1); 382 Sawmill, 383 Stone Mill (S3); 384 Bloomery (S5); 385 Gas Works, 386 Mast (S8); 387 Foundation Stone, 388 Keystone, 389 Work Plaque, 390 Ribbon (S9); 391 Gate Arch, 392 Signal Lamp (S12); the Library block (S18) takes the next free id after 392 at merge time |
| `WorldSave` fields | 64 `places` (S1, its whole layout: T §11.2); 65 `blimps` (S8); 66 `works` (S9); 67 `plan_makers`, 68 `plan_marks` (S11); 69 `gates` (S12) |
| `WorldMeta` | `pace` (S1) |
| Packet tags | 80 `PlaceState` (S1); 81 `PlanBody` (S6); 82 `HearthView`, request and reply (S1; voice is parked and no longer holds it); 83 the Work Plaque view (S9), reserved |
| Wire fields | `WorldRules.pace` (S1); `InputPacket.edit_free`, and an appended `free` on `ActionIntent::Edit` and on `ActionIntent::DoorPlace` (S3); `PlaceView.asks` and `PlaceView.closed_asks` appended (S5) |
| `EntityKind` | 40 `Blimp` (S8) |
| `SimSystem` | `Places` (S1), `Blimps` (S8), `Works` (S9) |
| `PowerDeviceKind` | `Sawmill`, `StoneMill` (S3); `Bloomery` (S5); `GasWorks`, `Winch` (S8) |
| `ItemAction` | `Hearth` (S2), `PlanCopy` (S6), `Blimp` (S8), `Work` (S9), `Gate` (S12; set or clear an arch's destination, B §5.5) |
| `EditRefusal` | `NotOfThisPlace` (S1); `NotFree`, `NeedsNaturalStone` (S3, appended) |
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
| S6 | Plan bodies on the authority; take a copy; joiner auto-build | B §2 | none (built before S3 it always charges the paper; whichever of S3 and S6 lands second adds the free-Wood paper exemption) | packet 81, `ItemAction::PlanCopy` | **review** |
| S7 | Crews | T §8 | S5, S6 | the `crews` list S1 reserved in field 64 | check |
| S8 | Gas Works and the blimp | W §1, §2 | S5, S2 | blocks 385, 386, entity 40, field 65 | **review** |
| S9 | Great Works engine, the Lighthouse, deeds, plaque, thanks | W §3, §4 | S8, S2 | blocks 387 to 390, field 66 | **review** |
| S10 | Machine admin, grants, limits, approved contacts | B §7.3 to §7.5, §7.7, §7.8 | none | none (profile files, an optional system record) | **review** |
| S11 | Maker's mark, world names, Plan files, folio, refused marks | B §3 | S6, S10 | fields 67, 68 | **review** |
| S12 | The railway Gate (one arch per world), then the Station Work (a junction) | B §4, §5.1 to §5.5; W §3.7 | S10, S11 for the arch; S9 for the Station (the Keep arch's look and Keep joins follow when the Keep is finished) | blocks 391, 392, field 69, join field | **review** |
| S13 | Letters and visas | B §5.6 | S10, S12 | two local files, offer field | **review** |
| S14 | Names that travel; public claiming | B §3.4 | S10, S11 | Plan file field | **review** |
| S15 | Guests on a shared machine | B §7.6 | S10; carried profiles and grants need **the Keep finished** (local-game guests do not) | none | **review** |
| S17 | No storage on servers the player does not own | B §1a | none to remove public storage; backup to a Keep needs **the Keep finished** | none | **review** |
| S18 | The Library | W §3.7; B §2 | **the Keep finished**, S6, S9 | one block id; Work id 3 in field 66 | **review** |
| S16 | Voice | V | **PARKED** (owner): after the rest of this plan and the Keep | — | — |

**Order (owner, 2026-11-15).** (1) The first tester build: S0, S1, S2, S3, S4, none of which needs a Keep.
(2) Finish the Keep, its own work outside this plan, while that build is being played. (3) The later slices, which
can then use the Keep where they need it (the Library, S18; carried guest profiles, backups, the Keep
arch). (4) Voice, specified afresh and built last.

S0, S6 and S10 depend on nothing, and neither does S17's removal half, so each can be built at any time. The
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
- [ ] S6 pending. The free-Wood Blueprint Paper exemption for `PlanCopy` (B §2, through
      `class_free_at`) and its test.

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

### S6. Plan bodies on the authority
- [ ] Authority `plan_store` with caps and reference-aware eviction.
- [ ] Packet 81 upload after `PlanMinted` (chunking, marker check, limits, strikes); download for `PlanCopy`.
- [ ] "Take a copy" on Architect Plaques for anyone admitted; stop reading and showing `PlanLicense`. The copy costs
      1 Blueprint Paper; built before S3 it always does, and the free-Wood exemption (B §2, through
      `places::class_free_at`) is added by whichever of
      S3 and S6 lands second, with a test that the paper is free in a free-Wood place and charged outside it.
- [ ] Remove `JOINED_AUTO_BUILD_TOAST`: a joiner's auto-build starts an authority construction anchor.
- [ ] Tests: `a_wrong_marker_upload_is_closed_and_counted`, `anyone_admitted_can_take_a_copy_from_a_plaque`,
      `a_joiner_can_auto_build_once_the_host_holds_the_body`.

### S7. Crews
- [ ] The crew flag as a row in field 64's `crews` list (reserved in S1; `ConstructionAnchorData` must not grow);
      pace 4, never scaled by head count; free-class cells per T §6.2's Plan-build rule; villager site animation
      where villagers exist; works with none on a dedicated server.

### S8. Gas Works and the blimp
- [ ] **Verify first:** whether a body in a riding seat may place and break blocks. If not, add a seat kind that
      allows edits before anything else in this slice.
- [ ] Block 385 and the Air rung. Block 386 Mast and the three winches.
- [ ] `EntityKind::Blimp`, rigs, reach (convex hull), target and parking, `SimSystem::Blimps`, field 65.
- [ ] The seat: clip on, line length and swing, line stops at solid cells, no fall damage while clipped; the
      authority pins the body; the joiner speed check is satisfied because the body is a seat.
- [ ] Rigging (Platform, Hoist, Lantern). Storm behaviour for each winch; adrift, tangled, re-float.
- [ ] Coming down when `air` is lost and floating again.
- [ ] Client: lines, hull map, entity mirror.

### S9. Great Works and the Lighthouse
- [ ] `works/` engine: JSON definitions, `works_lint`, the four step kinds, `SimSystem::Works`, field 66.
- [ ] Blocks 387 to 390; the Site Board row; the Foundation Stone window with the two-sizes statement.
- [ ] The two-size engine rule (W §3.5): the villager-hand allowance for `Keystones` and `Raise` (one hand a world day
      the place stays alive, never more than half of a step for a full Work), the lesser and full outcomes, and
      "Raise it again together".
- [ ] `gift_lesser` and `gift_full` in every definition, with `works_lint` failing a Work that lacks either; the
      Lighthouse's both sizes (W §3.7).
- [ ] The Lighthouse definition and its three bundled stage Plans; the `SafeNights` gift and the beam.
- [ ] Deed recording, the Work Plaque, thanks, Ribbons, visitors' garlands; export rule.
- [ ] "Lent a hand" deed for standing (S2).
- [ ] An `docs/authoring/works.md` guide in the shape of the trials guide.

### S10. Machine admin, grants, limits, approved contacts
- [ ] **Read first:** `native_signin.rs` (what the pairing can be asked to sign, and whether a second, grant-only
      pairing with the admin's signer can be held beside the player's), `contacts.rs`, `online_admission.rs`,
      `comms.rs` and the tightening policy file, the Grown-up panel setting. Contacts are stored per install today,
      not per persona: decide what that means for siblings on one machine before building the approved list.
- [ ] `admin.rs`: the record, the claim, add and remove, the "ask on my phone each time" option, the optional
      system record (Linux and Windows writers behind one trait; read order system then user), recovery text.
- [ ] `capability.rs`: the enum, `can`, the signed grant (private constructor, signature verifier), `Once` and
      `Standing`, revoke, the request and "don't ask again"; move the comms BRIDGE reader behind it with
      unchanged behaviour; the `LanPlay` line (owner, 2026-11-16; B29, B §7.5): play on the local network, hosting
      or joining there, off by default on a machine that has an admin, allowed with no grant on a machine with none;
      every capability is its own line (the `Sats` slot is reserved only: build no page line,
      request or test for it, and leave the existing flag as it is); no bulk grant exists; remove the
      unused `is_child` field from the contact row.
- [ ] The contacts-or-Keep join rule (B24) on every join path, with the server's operator proof checked.
- [ ] Limits: the eight switches, each wired at its entry points, per player and machine-wide.
- [ ] New-persona approval, the look-alike warning, the interim approved-contacts list and its switch.
- [ ] The admin page in Settings (beside sign-in), the hosting panel page and operator doc (B §7.7), the "For
      grown-ups" guide page (B §7.8). Update `CLAUDE.md`, Spec 08 and the world-chat foundation doc (B §7.9).
- [ ] Tests: the B §9 list from `every_capability_is_denied_without_a_grant` to
      `an_unapproved_contact_is_not_admitted`. Test PINs, where any signer under test needs one, are 123456.

### S11. Maker's mark and Plan files
- [ ] `plan_mark.rs`: key generation, sign, verify, two-word names, the local secrets file.
- [ ] Fields 67 and 68; "Drawn here by" on plaques; generated names for Plans from outside.
- [ ] `.axeplan` read and write, the folio, "Draw from your folio"; the admin's file limits honoured.
- [ ] `refused-marks.txt`, `plans_from_outside`, descendants refused.
- [ ] "Show this is mine" inside one world.
- [ ] Web: none of it compiled in; forbidden symbols added; `the_web_build_contains_no_plan_file_or_gate_code`.

### S12. The Station and the Gate
- [ ] **Read first:** the join handshake, sidecar saves, contacts storage and visible-identity sections of the
      as-built identity survey were not read when this plan was written; S12 leans on all four. Re-survey
      `online_prep`, `online_join`, `online_admission`, `world_exit::leave_world`, `contacts.rs` and the sidecar
      save before writing code, and correct B §5 where the code differs.
- [ ] The crafted arch and the one-working-arch-per-world rule (B28); this part needs S10 and S11 only, not S9,
      so two friends can join worlds before any Great Work exists.
- [ ] The Station Work definition (id 2) and its gift (4 more arches for its place, 2 for a lesser Work); needs S9.
- [ ] `ItemAction::Gate`: set or clear an arch's destination, host only, contacts only (B §5.5).
- [ ] The host-with-guests refusal, the home line file and the way home (B §5.3).
- [ ] Blocks 391 and 392, `World.gates` (field 69), destination picked from the host's contacts, per-viewer naming.
- [ ] `arriving_from` in the offer, `NoLine` in the answer, the join field; arrival seating in a cart.
- [ ] Client `Transit`: background preparation on the run-up, per-viewer lamp, `begin_transit`, the failure path
      back to the lobby with a return button.
- [ ] The admin's "Railway travel" limit honoured. Forbidden symbols for web.
- [ ] The Keep arch (B26): the lit keystone and steady lamp drawn when the world runs on a Keep. B §5.2 to §5.5
      stand for worlds hosted from a player's own computer; add the Keep case (the world stays up when its owner
      rides out; the way in is the Keep's) after re-reading the Keep join code.
- [ ] Owner test between two home hosts who have chosen each other; a second with a Keep end when one exists.
### S13. Letters and visas
- [ ] B §5.6 as written, opened per player by `TravelBeyondContacts`.

### S14. Names that travel
- [ ] A name field on the Plan file, written only with `NameTravels`; public claiming of past marks (B §3.4).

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
- [ ] The read-first survey of B §1a, written into the spec as a table before any edit.
- [ ] Remove or disable public storage paths; keep handshake and sign-in; the backup switch points at a Keep or is
      absent. The outbound-writes test, `nothing_is_stored_on_a_server_the_player_does_not_own` (B §9).

### S18. The Library (needs the Keep finished, S6 and S9)
- [ ] Work id 3 definition and its gift (W §3.7): a Library block where every Plan first drawn in the place is
      kept; anyone admitted may take a copy through `ItemAction::PlanCopy` with a Library slot as the source
      (B §2). It uses the authority's `plan_store` from S6.
- [ ] Offered only in a world that lives on a Keep (B25). In any other world the Site Board shows it greyed with
      "A Library needs a Keep to stand on."
- [ ] The Library's list holds Plans, never names: a Plan's maker shows only as the two-word mark (B §3).
- [ ] Tests: a Library in a Keep world lets an admitted joiner take a copy; a world not on a Keep cannot start it;
      an exported world keeps the Library and drops any names.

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
