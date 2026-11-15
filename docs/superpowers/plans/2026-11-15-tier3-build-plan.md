# Living World Tier 3 and Between Worlds: build plan

Status: READY TO BUILD, not started. 2026-11-15. Nothing in this plan is built until the owner says "build it"; when
they do, start at S0 and work down. Revised later on 2026-11-15: the PIN Family lock is replaced by the machine
admin and signed grants, and guests (S15) are added. Voice (S16) is **parked by the
owner** until the rest of this plan and the Keep are settled.

**Specs** (read the one a slice names before starting it):
- T: `docs/superpowers/specs/2026-11-15-living-world-tier3-the-turn.md`
- W: `docs/superpowers/specs/2026-11-15-living-world-tier3-works-and-blimp.md`
- B: `docs/superpowers/specs/2026-11-15-between-worlds-and-safeguarding.md`
- V: `docs/superpowers/specs/2026-11-15-voice.md` (parked draft)

**Goal:** a world that starts scarce and turns plentiful place by place through what its players build, with open
Plans, shared Great Works, and travel between self-hosted worlds that moves people and ideas and never materials,
safe by default for every player.

## Owner calls (the spec picked a default for each; change any before its slice starts)

1. **Editions: settled by the owner, one install.** No record existed of a decision for an 18+ build and an
   under-18 build. What a player may do is decided on the machine by the admin's signature (B §7).
2. **The Place is 9 x 9 chunks round a Hearth** (T J16), and worldgen villages are Places from the start.
   Owner: fine for now, to be judged in play.
3. **"Free" means no cost to place and no drop when broken, inside the place** (T J19); nothing is conjured.
   Owner: accepted, to be tested.
4. **A member roll at the Hearth and a deed list on a Work's plaque show names** (T §7.4, W §4.2). This revises
   "never shown per person" to "never a number about a person". Confirmed by the owner.
5. **A Great Work comes in two sizes** (owner; W §3.5): a lesser one a player can raise alone with villager
   hands, and the full one that needs at least two real players, with a greater gift and a fuller plaque.
6. **Typed chat with people who are not contacts is an admin line, off by default** (owner, B22). This replaces
   the September ruling.
7. **A family with no identity app has no in-game admin** (B §7.9, confirmed by the owner); no PIN lock. A player
   with no persona cannot play online by contact or chat at all.
8. **A name travels only when the admin turns that line on** (owner). Every step up is its own line, off by
   default; there is no "open everything". No parent link is ever proved to the game.
9. **A server is reached through contacts or a Keep** (owner, B24); this applies on every machine. Local
   network play is left as it is.
10. **Voice is parked** (owner): specified and built after everything else here and the Keep.
11. **Existing worlds get no turn and no migration** (owner; T §2.4). The turn is for new worlds.
12. **Numbers** (needs, rise times, deed thresholds) are first guesses for play to correct. Owner: start with
    them and adjust after testing.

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
  state must survive a Keep checkpoint and restore). A Keep's world runs with nobody in it; a place nobody is
  near holds steady (T J8), so an empty Keep neither rises nor slips. A slice is not done until an
  integration test proves the first three, and a Keep-world test is added once restore is wired there. No rule may depend on a villager entity existing (T J20).
- **Joiners.** Every rule that changes what a body may do is decided by the authority and predicted by the client
  from what it was told. Mirror and Strict inventory modes must both agree. No new believed-items path.
- **Append-only.** New blocks after the last id; `WorldSave` fields appended last, `#[serde(default)]`, with the
  field-count tripwire, footer row, digest, checkpoint, export and handover decisions; packet tags and enum
  variants appended; `PROTOCOL_VERSION` bumped with a note. Follow the built procedures (add a block, add a field,
  add a protocol field) and edit the Spec 02 sentence the test checks.
- **Identity-bearing save data is dropped by world export.** Every new field says which of its parts name players.
- **Copy.** UK English. No money or earning word on any text surface (`copy_lint`). Player copy says "plenty",
  "short", "of this place", "guest"; never "abundance", "scarcity", "economy", "anonymous" or "untraceable".
- **Specs are the source of truth.** Each slice appends an `**As built (Sx).**` paragraph to its spec section and
  updates the numbered specs (01, 02, 04, 05, 06, 08), `CLAUDE.md`, the player guide and the AI guide per T §12.
  Site copy under `tools/sites/` changes only with the release that ships the slice, never ahead of it.
- **Concrete, not cards.** Files under about 500 lines; one responsibility per module; anything temporary is marked
  `// BRIDGE: <what it becomes> — replace when <trigger>`; never build on a bridge.
- **This laptop crashes when the CPU is maxed.** One cargo job at a time: `CARGO_BUILD_JOBS=4 nice -n 10 cargo …`,
  own `CARGO_TARGET_DIR`, `CARGO_INCREMENTAL=0`, `TMPDIR` on the main disk. `./check.sh` in the foreground, green
  before merge. Ask any other running session before a compile.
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
| `WorldSave` fields | 64 `places` (S1); 65 `blimps` (S8); 66 `works` (S9); 67 `plan_makers`, 68 `plan_marks` (S11); 69 `gates` (S12) |
| `WorldMeta` | `pace` (S1) |
| Packet tags | 80 `PlaceState` (S1); 81 `PlanBody` (S6); 82 reserved, parked, do not use |
| `EntityKind` | 40 `Blimp` (S8) |
| `SimSystem` | `Places` (S1), `Blimps` (S8), `Works` (S9) |
| `PowerDeviceKind` | `Sawmill`, `StoneMill` (S3); `Bloomery` (S5); `GasWorks`, `Winch` (S8) |
| `ItemAction` | `Hearth` (S2), `PlanCopy` (S6), `Blimp` (S8), `Work` (S9), `Gate` (S12; set or clear an arch's destination, B §5.5) |
| `PROTOCOL_VERSION`, save layout revision | one bump each per slice that adds a block, field or wire item; take the next number at merge time |

If slices land in a different order, keep each slice's ids as allocated here.

## Slices

| # | Slice | Spec | Depends on | Save / wire | Review |
|---|---|---|---|---|---|
| S0 | Privacy fixes | B §1 | none | none | **review** |
| S1 | Places, pace, Life, the Food turn, freedom from hunger | T §2 to §4, §5.1, §6.1, §11 | none | block 381, field 64, packet 80, `WorldRules.pace` | **review** |
| S2 | Standing: deeds, welcome, the roll, Works protection | T §7 | S1 | extends field 64, `ItemAction::Hearth`, `BlockView::Hearth` | **review** |
| S3 | Sawmill, Stone Mill, freedom from hauling | T §5.2, §5.3, §6.2 | S1 | blocks 382, 383 | **review** |
| S4 | Freedom from fear | T §6.3 | S3 | none | **review** |
| S5 | Bloomery and the Village stage | T §5.4 | S3 | block 384 | check |
| S6 | Plan bodies on the authority; take a copy; joiner auto-build | B §2 | none | packet 81, `ItemAction::PlanCopy` | **review** |
| S7 | Crews | T §8 | S5, S6 | anchor field | check |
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
playable order is S0, S1, S2, S3, S4: after S4 a tester can found a place, turn Food, Wood and Stone, feel all
three freedoms a guest gets, and watch a place slip. That is the first build to put in front of a player.

---

### S0. Privacy fixes

**Files:** `world_archive.rs`, `save.rs` (neutralise helpers), `commands/builtins/workshop.rs`,
`commands/dispatch.rs`, `game_loop.rs` (publish arm), `open_stash.rs`, `plan_ui.rs`, `vendor_ui.rs`,
`tools/smoke/forbidden-symbol.mjs`, tests.

- [ ] Write the failing test `an_exported_world_names_nobody`: build a world holding a Plot, Vendor, Tip Jar,
      Auction, Market Hub and pet each owned by an npub, a host player row, a commissioner plaque, and
      `owner_pubkey` + `published_to`; pack for export; assert the archive bytes contain neither the 64-hex key nor
      its `npub1` form.
- [ ] `pack_world_for_export`: clear `owner_pubkey` and `published_to`; neutralise each owner row (reuse the
      handover copy's neutral form); `unpack_world_for_import` tolerates the neutral form.
- [ ] Confirm by test that the importer's first signed-in save claims the world (`claim_owner`).
- [ ] Delete `/ws publish`, `CommandResult::PublishOverrideSet`, its executor arm and `beacon_publish`; keep the
      read-only catalogue constants. Add the forbidden symbol.
- [ ] Sanitise Plan and plaque text on display (roster-name sanitiser, 32 characters).
- [ ] Add `no_production_plan_has_an_author` and `the_tip_button_cannot_appear_for_a_marked_plan`.
- [ ] Spec 02 (export), Spec 08 (privacy) and the safety page sentence about exported worlds, in the release that
      ships it.

**Done when:** the new tests pass and `./check.sh` is green. No save or wire number moves.

### S1. Places, pace, Life, the Food turn, freedom from hunger

**Files (new):** `places/{mod,state,capacity,step,boons,tests}.rs`, `places_client.rs` (the `RemotePlaces` map and
edge toasts), `hearth_ui.rs`, `test_integration/places.rs`. **Files (changed):** `block.rs`, `crafting.rs` and the
catalogue (Hearth), `save.rs`, `save_format.rs`, `world.rs` (`apply_meta_rules`, the table), `menu.rs` (create
dialog, world detail), `protocol.rs` (`WorldRules.pace`, packet 80), `sim_lend.rs`, `server.rs`, `game_loop.rs`
(standalone phase, HUD leaf), `hosted_server.rs` (per-joiner `PlaceState` planning, modelled on `region_people`),
`remote_client.rs`, `combat.rs` and `item_actions.rs` (`fed` argument), `health_sync.rs`, `village_gen.rs` (village
places), `tick_determinism_lint.rs`, `sim_digest.rs`, `world_archive.rs`, `server_main.rs` (`--pace`), `satoshi.rs`
(three lines), `tally_ui.rs` (Places block).

- [ ] Pure core first, with tests and no engine wiring: `PlaceKey`, `Place`, `Rung`, `step` (T §4.3 to §4.5),
      `tide`, `capacity::food` (T §5.1), stage (T §4.6), `Boons` and `boons_at`. All the pure tests of T §14 that
      do not need a world.
- [ ] `WorldMeta.pace` end to end: field, `WorldMeta::new`, create dialog, fork, archive, `apply_meta_rules`,
      `WorldRules`, digest, `--pace`; the two immutability tests (T §2.2). No migration and no offer for an
      existing world (T §2.4): it loads with no turn.
- [ ] Block 381 Hearth: registration, recipe, catalogue card, placement refusal on overlap, break rule, founder.
      Layout revision and protocol bump, pins, Spec 02 sentence.
- [ ] Village places: a Place per village anchor at generation and for already-populated villages on load.
- [ ] Authority Life: run `bloom::scan` and `bloom::eco` over a loaded Place one column per 8 ticks; people term
      from authority tables; ease; add `places/` and the two bloom files to the determinism lint.
- [ ] `SimSystem::Places` on all three paths; `lived_ticks`; daily capacity recount; rung stepping; pause in
      Creative; no stepping of unloaded Places.
- [ ] Save field 64 (members and deeds empty in this slice), every writer and reader, digest, checkpoint, export
      rule, footer, tripwire, the "saved before Places" test.
- [ ] Packet 80 and the joiner's `RemotePlaces`; the exhaustive-destructure size test.
- [ ] Freedom from hunger: `fed` through `eat` and `tick_metabolism` at the local, lent-host and joiner call
      sites; HUD leaf.
- [ ] Hearth window (stage, five materials, quiet line), edge toasts, Satoshi lines, Grown-up panel block.
- [ ] Docs per T §12 (the "presentation only" revisions land here).

**Done when:** the T §14 pure tests and these integration tests pass: `food_fills_more_and_hunger_comes_slower_in_a_camp_for_a_joiner_and_a_host_seat`,
`a_place_view_carries_a_stage_and_bits_and_nothing_that_names_anyone`, `a_world_saved_before_places_loads_with_no_turn`,
`the_places_system_runs_standalone_lent_and_dedicated`, `a_creative_spell_freezes_a_place_and_does_not_pump_it`;
`./check.sh` green; in a Sprint world played by hand, a place reaches Camp within about 15 minutes of a mixed farm
(three crop families, two kinds of animal) and a kitchen standing (rise time 12 minutes at exactly the need, plus
up to a minute for the recount; sooner with more variety).

### S2. Standing

- [ ] Deed detection on the authority from existing events: authorship counts (Built), planting (Tended), Shelf
      deposits (Gave), Feast guest lists (Feasted). "Lent a hand" is wired in S9.
- [ ] Members, pending deeds, welcome; `standing_deeds` operator setting and hosting-panel control.
- [ ] `ItemAction::Hearth { cell, op: Welcome(guest index) }`; `BlockView::Hearth` roll (sanitised names, cap 64).
- [ ] `EditRefusal::NotOfThisPlace` for the Hearth (and, from S3, Works blocks); Creative bypass.
- [ ] Villager greeting line (client presentation from `you_are_member`); toast and lit Hearth on joining.
- [ ] Export drops `members`, `deeds`, `welcomed`; handover neutralises seats.
- [ ] Guide page "Guests and people of a place"; revise `who-built-it.md`.

**Done when:** `two_deeds_make_a_guest_of_the_place_and_a_welcome_makes_it_one`, `a_guest_cannot_break_a_hearth_and_a_member_can`,
`an_exported_world_keeps_the_turn_and_drops_the_members` pass; check green.

### S3. Sawmill, Stone Mill, freedom from hauling

- [ ] `places/materials.rs` class lists and the exhaustive registry test.
- [ ] Blocks 382 and 383 as `PowerDevice` consumers: felling and replanting (reusing leaf decay and
      `tree_shapes`), the natural-stone rule, output to the container below, `worked_today`.
- [ ] `capacity::wood`, `capacity::stone`; rung order gate.
- [ ] `places::free_here` at every site in T §6.2: client take sites, Mirror `check_placement(_hand)`, Strict
      `place_window`, `break_drops::break_yield`, `plan::lock_materials_for_mode`. One integration test drives the
      same placement through Mirror and Strict and asserts identical inventories and digests.
- [ ] Hearth window shows which classes are free; a brief note on the hotbar the first time a free block is placed.

**Done when:** `a_free_block_takes_nothing_to_place_and_drops_nothing_when_broken`, `the_joiner_shadow_and_the_client_agree_on_a_free_placement_in_mirror_and_in_strict`,
`every_block_is_classed_or_explicitly_left_out`, `a_guest_cannot_break_a_mill_and_a_member_can` pass; check green.

### S4. Freedom from fear

- [ ] `places::targetable_pos` generalising the spawn-protection idiom; apply to the brigand pre-pass and
      `mob_ai` target lists on every path.
- [ ] Spawn skip in `tick_mob_spawning`; raid skip; hostile-contact no-damage on host seats and joiners.
- [ ] Death in a safe place keeps the inventory and makes no grave (local and joiner paths).

**Done when:** `no_hostile_spawns_or_chases_in_a_hamlet`, `dying_in_a_hamlet_keeps_everything_and_makes_no_grave`
pass on standalone, lent and dedicated; check green. **This is the first build for a tester** (write the test sheet
with concrete numbers from the code: sizes, counts, waits).

### S5. Bloomery and the Village stage
- [ ] Block 384, fuel slot, the Stone Mill adjacency rule, `capacity::iron`, the Iron class becoming free.

### S6. Plan bodies on the authority
- [ ] Authority `plan_store` with caps and reference-aware eviction.
- [ ] Packet 81 upload after `PlanMinted` (chunking, marker check, limits, strikes); download for `PlanCopy`.
- [ ] "Take a copy" on Architect Plaques for anyone admitted; stop reading and showing `PlanLicense`.
- [ ] Remove `JOINED_AUTO_BUILD_TOAST`: a joiner's auto-build starts an authority construction anchor.
- [ ] Tests: `a_wrong_marker_upload_is_closed_and_counted`, `anyone_admitted_can_take_a_copy_from_a_plaque`,
      `a_joiner_can_auto_build_once_the_host_holds_the_body`.

### S7. Crews
- [ ] `ConstructionAnchorData.crew`; pace 4, never scaled by head count; free-class cells need no materials;
      villager site animation where villagers exist; works with none on a dedicated server.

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
      unchanged behaviour; every capability is its own line (the `Sats` slot is reserved only: build no page line,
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
afresh from the parked draft and built as its own piece of work.

## How detailed this plan is
S0 to S4 have files, tasks and done-when and can be handed to a builder as written. S5 to S15, S17 and S18 are
task outlines against a full spec; each needs its file list and done-when written by the session that starts it,
after a short re-read of the code it touches (the engine will have moved by then).

## What to tell the owner at each merge
Per slice: what a player can now do, in two lines; the build (deb, AppImage, APK and web all carry gameplay
slices); what to look for in play; any number that looked wrong.
