# Bugs and gaps

**12 December 2026 · Review of v0.5.1 (`74080d47`) and changes through 0.5.5**

The [original review](2026-12-12-code-review.md) records the failure scenarios and source locations at that revision. The [design reading](2026-12-12-design-reading.md) links the transition to abundance to the [AAA roadmap](../roadmap.md). This register tracks what changed and where evidence is still needed. The [0.6.0](2026-12-14-release-0.6.0.md), [0.6.1](2026-12-14-release-0.6.1.md), [0.6.2](2026-12-15-release-0.6.2.md), [0.7.0](2026-12-16-release-0.7.0.md), [0.7.1](2026-12-17-release-0.7.1.md), [0.7.2](2026-12-18-release-0.7.2.md), [0.8.0](2026-12-20-release-0.8.0.md), [0.9.0](2026-12-20-release-0.9.0.md) and [0.10.0](2026-12-21-release-0.10.0.md) release notes cover the versions after it. The merged 0.5.5 release uses protocol **120** and save format **89**. Use matching clients and hosts. The two earlier builds that used protocol 119 had different packet layouts. Both are refused at join.

## Phone and tablet review for 0.5.5

The [device sheet](../test-sheets/2026-12-12-mobile.md) covers a new world,
an upgrade and a second visit. The [rendering](../spec/03-rendering.md) and
[gameplay](../spec/05-gameplay-systems.md) specs describe the shared layout
and input rules.

| ID | Evidence on 0.5.4 or during the 0.5.5 device review | Change and checks |
|---|---|---|
| M1 · High | On a 1536 × 1152 Android 14 emulator at 2× density, Sneak covered the ninth slot. Tapping the slot centre at (1184, 1072) left slot two selected. | Size the hotbar and action group together. Test the painted slots at their centres and edges in both orientations. |
| M2 · High | On a Pixel 8 and OnePlus 8T the stick covered the other hand. View and Zoom sat over the map. Empty hands showed an extra label. The phones handled the left cut-out differently. | Apply the window edges once to drawing and input, move the stick clear of the swap control, place the map beside the corner controls and show Zoom only when usable. |
| M3 · High | Commands off still allowed a touch prompt in a local test world. The first shortcut skipped a permission check. No message was sent. | Check at entry, reply and dispatch. Exercise the pending reply and direct command paths with a live game state. Keep applicable room and guardian notices visible. |
| M4 · Medium | Reading the code showed a short Jump could fall between two simulation ticks. A second finger could replace a held action. | Exercise the gesture and tick paths separately, including an interrupted double-tap, focus loss and handover. |
| M5 · Medium | Items below a short window and actions bound only to keys made parts of crafting, building and Trials difficult to reach. | Drive the panels with touch press, drag and lift. Check the ninth column, searches, cancelled prompts, scrollable Plan costs, Steps and the route back through each layer. |
| M6 · High | In an early 0.5.5 build the OnePlus opened First Light on a picture. It took four swipes to reach Play. The game then asked a touch player to press H. A long objective occupied the view by the map. | Put the objective first and keep Play and How it works below the scrolling text. Open Steps on entry and keep a short progress line when hidden. Test a swipe ending on Play, a second press of Enter, the timed clock and the actions after finishing. |
| M7 · Medium | On the phone, Back from a recipe could dismiss the bag as well. Searching for “wood” missed logs and planks. Some arrows and clothing icons appeared as missing glyphs. | Close the guide first. Match the material and the recipe ingredients. Draw the affected marks with shapes or item art and inspect them on a device. |
| M8 · Medium | The Pause background ended early on the wide phone. The difficulty selection and some loading tips were hard to read. | Shade the whole surface and keep the controls inside its clear area. Outline the selected difficulty. Exercise every loading tip at several densities. |
| M9 · High | After completing Quarry Run on the OnePlus, **Try again** aborted the test app. The GPU rejected a draw that referenced the destroyed postcard texture. | Submit the frame before releasing images. Read back a cached and a newly uploaded image on the last draw, then check that each was released. Complete the Trial and exercise both exits. |
| M10 · Medium | After two digs in First Light, Steps showed two blocks while the compact counter still read 0/4. Quarry Run could open facing leaves with the stone pile off to the side. | Count each action beside its instruction. Name ordered single steps and keep whole-step totals in the card. Let the two introductory digs specify their first touch view. |
| M11 · Medium | The phone suggested pressing F5. A tick was missing from the next task message. During the browser download, every tip lost text and the progress bar collapsed at 766 × 336, 580 × 320 and 640 × 280. | Eleven touch instructions cover mining, flying, movement, inventory and menus. The step message uses words. A compact browser header leaves room for the complete tip. [Chrome checks](../../tools/smoke/loading-screen.mjs) cover 26 cards at seven sizes including 4:3, short landscape, portrait and desktop. |
| M12 · High | At the last step of First Light on the OnePlus, a hungry player aimed at the fire and tapped Place twice. Both porkchops were eaten, leaving nothing to cook. | Let the campfire take raw food before the eating action. Check a cold and a lit fire, a last possible cook, a refused visitor action, eating elsewhere and the event on collection. |
| M13 · High | The same fire asked for a right click over the last three slots. It counted 20 fuel units per second although the machine spends five. Other target panels also used screen pixels as interface points. | Use the space beside the map for the next touch action. Keep an empty slot available for collection. A plank lasts about 48 seconds and a portion takes about 40. Check desktop scaling and the visitor view separately. |
| M14 · Medium | Following a Plan put a material list over the touch controls. A drag beside a short line of text did nothing on a 765 × 344 point screen. Rail Rider left the rider holding a spare cart at the boarding step. | Show progress above play and scroll the full width of Steps to the final material. Name the empty slot before boarding. |
| M15 · High | The dispenser, repair bench and some trade windows could leave world controls active. Back could pause behind a workstation. | Share the per-seat dialog check and dismiss one panel at a time. Test the visible dispenser and dropper mirrors on both sides of a connection and keep the site preview interactive. |
| M16 · Medium | On a OnePlus 8T in First Light, rain overprinted the cooking percentage and collection prompt. The held planks hid the campfire under the crosshair. | Keep the rain tint and drops. Leave the touch message clear and move the held name left of the target on short screens. |
| M17 · High | Touching the Trials island briefing could act on the world behind it. A held stick could carry a player straight past the doorway. | [Doorway controls](../../game/engine/src/touch_input.rs) stop movement on entry. Pause and a fresh stick drag remain available. [Layout tests](../../game/engine/src/trials_gallery_ui/layout_tests.rs) exercise scrolling and Play on phones and tablets. |

World play on the devices uses an isolated offline package with its own data.
Its native library and Java bytecode come from the APK under test. The package
name, manifest and test certificate differ. Use the original signed APK to
check updates. An emulator can verify layout and input. Measure frame times
on hardware.

## Verified 0.5.5

The [device report](2026-12-12-mobile.md) records the Android survey and
checks on the final signed APK. All 14 default gates passed, with 11,409
Rust tests passed and 511 skipped. A further 32 native graphics tests
passed. The Debian package supplied the verified Linux binary and four
lobby renders. The unsigned Windows installer and portable game were
checked by extraction on Linux.

The packaged browser build passed world creation, save refusal, retry,
cold reopen and two concurrent restores. Both restored copies kept
distinct names and the original was preserved. The compressed client
measured 5.70 MiB Brotli, 718.5 KiB over target.

## Published 0.5.4

The [release at `ea2df8a1`](https://github.com/decented/axenstax/releases/tag/v0.5.4)
includes the tester branch. All 14 checks passed. Rust reported 11,308 passed,
0 failed and 500 ignored. Five graphics cases and 30 Signet tests passed
separately. The downloaded files matched the local packages and GitHub
digests. Android used the existing signing certificate. The Windows files
were checked by extraction on Linux. The extracted browser package passed
offline, smoke, save refusal, retry and concurrent restore checks. Its Brotli
size was 5.67 MiB, 690 KiB above target. Apt stayed unchanged.
The [website job](https://github.com/decented/axenstax/actions/runs/48977776663)
built the browser client and failed to authenticate before synchronisation.

## Verification before integration on 12 December

The results in this section refer to `97417e9a`, the reviewed development build with protocol 119 and save format 87. Integration also brought in the 0.5.3 tester changes at `be5097b7`, including Plan orientation, books, new terrain and phone fixes.

**All 14 default checks passed** in `./check.sh` on Linux. Rust reported **11,193 passed, 0 failed and 495 ignored**. Three of the ignored GPU tests passed separately. The site tests, 15 Node checks, Clippy with warnings denied, native build, licence audit, browser build and checks for native-only code in the browser all passed. The optional smoke run is described below.

**Size warning.** The release HTML, JavaScript and WebAssembly measured **5.65 MiB** with Brotli compression, 661 KiB above the 5 MiB target. The debug bundle measured 6.36 MiB. These figures exclude the site's separate static assets.

**Local release builds.** Linux, Windows x64 and the browser taster built from the reviewed working tree based on `74080d47`. The packages are unsigned and unpublished. The [playtest sheet](../test-sheets/2026-12-12-protocol-120.md) covers the remaining hands-on checks.

- **Linux.** The executable extracted from the Debian package matched the release binary. It rendered the lobby at desktop, television, tablet and phone sizes on Intel Iris Xe. All four were renders on the same Linux machine.
- **Windows.** The installer and portable archive passed integrity checks and contained identical 64-bit game executables. Installation and play on Windows remain untested.
- **Packaged browser.** The extracted ZIP served the game in Chrome using a fresh Python environment. The native-only and offline checks passed. A separate run on the extracted package simulated a delayed save, quota refusal and missing storage bridge. The old bytes survived. Retrying committed once and reopening restored the player's new position. Concurrent restores in two tabs preserved the original and two distinct copies through reload.

The following checks were also run during development.

- **Chrome 159, Intel WebGPU, disposable local profile.** The earlier client left the world while a save was pending. In the rebuilt client the pending screen held. A simulated quota error, a missing bridge and an aborted IndexedDB transaction each kept the game open and the saved bytes unchanged. One retry advanced the version once. Reopening restored the moved player.
- **Restore in two tabs.** A rejected list left the original untouched and produced no empty profile download. Two concurrent restores of a valid archive chose `valley (imported)` and `valley (imported 2)`. All three records survived reload. The first check supplied file-picker input and the quota error at the browser bridge. A second check used the actual download and an automated selection in the browser picker. The first run exposed identical card titles. With the fix, the two restored titles retained their suffixes through separate saves, reopens and reloads. Each save left the original and the other copy unchanged.
- **Native save and retry.** Three additional GPU-backed cases passed, covering early refusal, metadata rollback during preparation and solo-hosted retry. All five journal tests also passed with 371 hard link calls forced to return `EXDEV` on Linux. A separate `ENOSPC` injected when opening the metadata temporary file preserved the previous world and autosave, then allowed a retry. These are controlled failures on disposable worlds.
- **Browser smoke.** The optional Playwright smoke checks passed against an isolated loopback copy of the game site. The temporary launcher used installed Chrome because the managed Chromium executable was unavailable. The assertions were unchanged.
- **Updates.** The local download service advertised both packages in each release order. Newer Android and newer Linux cases each retained the installer for the other platform. The client and service share both fixtures.

## Technical findings

| ID | Change in this checkout | Regression evidence and limits |
|---|---|---|
| R1 · High | Browser Restore and profile imports use create-only writes. A name collision retries under a fresh suffix, also shown on the restored world card. A list failure stops the operation. | [Store tests](../../tools/sites/game/test-world-store.mjs) and Rust name selection cover collisions, listing errors and transaction aborts. Normal saves can still replace their own record. Two tabs editing the same already-open world have no merge facility. |
| R2 · High | [Browser saves](../../game/engine/src/web_save.rs) wait for the storage result before leaving, running a follow-up action or updating cached metadata. Failure keeps the live world open to retry. | Request, delayed result, failure, stale reply and retry tests. A browser or OS closing the tab can still interrupt an outstanding transaction. |
| R3 · High | A shared [native save path](../../game/engine/src/world_exit.rs) records the whole attempt, including capture and identity failures. A periodic success preserves the guard until a successful manual save. | Session tests and the GPU test `game_harness_early_save_refusals_protect_recovery_and_allow_retry` cover refusal, discard and recovery. |
| R4 · High | A failed deletion of a mined-out section fails the save. A previously removed file already satisfies the request. | [Journal tests](../../game/engine/src/save_transaction_tests.rs) block the actual path, include an evicted column, check adjacent files and retry. |
| R5 · High | A [native undo journal](../../game/engine/src/save_transaction.rs) protects changed and removed sections, world data and metadata. A refused joiner record stops the save. An autosave keeps [both versions of affected joiner records](../../game/engine/src/joiner_stage/copies.rs). | Interruption matrix, Plan and free-block tests, missing backups, second interruption, damaged autosave, copy switching and retry. See the limits below. |
| R6 · High | [Native imports](../../game/engine/src/native_world_io.rs) reserve directories exclusively and clean up only their own reservation. | Concurrent single-world and profile imports, a failed writer and a check that the surviving world's bytes remain intact. |
| R7 · Medium | The controller and Workshop camera use elapsed play time, capped after a hitch. | Equal-duration 30, 60 and 120 fps input and pause/resume tests. Check the feel with real sticks. |
| R8 · Medium | [Play timing](../../game/engine/src/play_timing.rs) retains long stalls in local measurements, resets between sessions and includes hosted simulation in tick time. | Stall, reset and rolling-window tests. Compare with an independent trace before accepting the roadmap budgets. |
| R9 · Medium | [Guardian copy](../../game/engine/src/guardian_copy/pending.rs) tracks queued work and distinguishes relay acceptance from unknown or failed outcomes. Shutdown allows up to two seconds within its remaining budget. | Local fake transports cover delay, failure, timeout and the final batch. Relay acceptance cannot establish that anyone read a message. No live family messages were sent. |
| R10 · Medium | The [download service](../../tools/sites/docs/versioning.py) publishes package versions by platform. The [client](../../game/engine/src/update_check.rs) compares the package it can use. | Shared fixtures and a local HTTP test of both staggered release orders. Check real signed packages on each advertised system before release. |
| R11 · Low | Each seat tracks walking and sprinting separately. | `staggered_seats_keep_their_own_walk_and_sprint_rhythm` tests alternating walkers and a stop. The final mix needs listening on speakers and headphones. |
| R12 · Medium | Profile imports keep familiar display names and use safe folder names. [Home lines](../../game/engine/src/home_lines.rs) recognise exact historical suffixes while retaining ownership and path checks. | A duplicate import can return to the same copy after restart. Run the two-machine journey and failed connection with an older profile too. |

### Recovery limits

- [Spec 02 §§8.2.1 and 8.4](../spec/02-world-format.md) describe the commit points. When an undo directory exists, use the writing build to recover before downgrading. Keep a separate private backup. A journal cannot reconstruct a mixed save or absent manual joiner baseline left by a previous version.
- **R13 · High.** A [regression test](../../game/engine/src/save_transaction_tests.rs) reproduced a stale mined-out section after recovery and an interrupted manual save on 0.5.4. This can return a block already in the player's bag. In 0.5.5 native autosaves retain known removals as ordinary empty sections. Older autosaves with missing evidence cannot identify the removed blocks.
- **R14 · High.** In 0.5.4 a departing visitor could leave a personal record on disk ahead of the world and its chests. In 0.5.5 the [pending records](../../game/engine/src/joiner_save/departures.rs) stay with the running world until saved together or returned to an admitted player. The [disconnect checks](../../game/engine/src/hosted_server/departure_tests.rs) count planks and a marked Plan across a crash, a refused return and seat reuse. A crash can lose work since the last commit. Real travel and independent transfers still need separate proof.
- **R15 · High.** When the final directory sync failed after renaming the journal, a new section was already visible on disk. Mining its last plank and retrying restored the plank alongside the one in the chest. The [regression](../../game/engine/src/save_transaction_tests.rs) failed on `7cf24d9d`. Track visible sections at the rename and still report the sync error. A retry must confirm the directory before reusing the backup. The test passes for manual saves, supersession, autosaves and dedicated worlds.
- **R16 · High.** Two visitors can trade while the main world file stays identical. A failed first manual save could therefore apply its visitor records to a previous autosave. The [stage](../../game/engine/src/joiner_stage.rs) now identifies a first manual save explicitly. A previous stage that has only a digest is still ambiguous. [Tests](../../game/engine/src/joiner_stage/copy_tests.rs) cover a restart, a legacy autosave and repeated sync failure.
- **R17 · High.** A second read error while applying committed [visitor records](../../game/engine/src/joiner_stage_tests.rs) could cause them to be discarded. The game now keeps the records for retry if it cannot read the marker or inspect a player file. A missing or malformed digest still counts as incomplete. The [recovery exercise](../../game/engine/src/joiner_stage/custody_tests.rs) counts one signed Plan and 60 paid planks across local bags, a chest, a placed block and two visitors.
- **R18 · High.** In the 0.5.5 candidate a temporary read failure on return could block all later saves even after restoring the previous player file. A failed first read could admit a replacement bag that could never be saved. [Signed guest tests](../../game/engine/src/hosted_server/departure_tests.rs) cover both cases, including a foreign record, a truncated file and a restart. First reads now refuse admission for that player until reopening. A trusted pending bag survives a failed return. Saving it or rejoining requires a fresh check.
- **R19 · High.** A restart could lose loose crafting items on a local seat with no personal record. Saves now return the grid and cursor to a copy of that seat's bag. If anything will not fit, make room and retry. [Recovery tests](../../game/engine/src/save_crafting_tests.rs) cover a process exit with two players, a full bag and a bound host whose personal record already keeps those items.
- **R20 · High.** Two fast writes can have the same modification time. Recovery chose the old manual copy even if the newer autosave had committed. [Native transactions](../../game/engine/src/save_transaction.rs) now order the generation before committing and preserve older saves if they cannot order it. [Recovery tests](../../game/engine/src/joiner_stage_tests.rs) exercise a manual clock ahead of the autosave and interrupted publication.
- Live and pending verified remote players share 256 places. Save to clear pending records before admitting a new identity at capacity, making a Keep checkpoint or changing host. An unreadable departing record holds its seat for retry. An identity conflict can require reopening the last complete save.
- The tests interrupt actual file operations at controlled points. Real power loss, storage exhaustion, filesystems without hard links, large worlds and end-to-end recovery on another machine still require rehearsal. Measure disk headroom and save time, particularly when many sections change at once.

## Design and guide decisions

| ID | Decision in this checkout | Regression coverage and remaining checks |
|---|---|---|
| D1 | A [mill](../player-guide/sawmill-and-stone-mill.md) or Bloomery that produced before can keep counting when its own output blocks the next batch. It must still have power and the inputs for that batch. | `works_mill` and `bloomery_step` check actual output, a blocked batch, fresh machines, wrong stock, lost power, lost bed, grove, fuel and feed. Try leaving a store for a second player and watch the next recount. |
| D2 | The [Hearth](../player-guide/the-hearth.md) says when the fields or machines have done enough and the world needs time. The three paces, including the 42½-hour early Saga wait on neutral land, are unchanged. | `places::tests`, `hearth_ui` and `hearth_view_joined` cover the paces, a missing condition, a return after a break and an open joined view as need eases. Check with players whether the words help them decide what to do next. |
| D3 | The [guest guide](../player-guide/guests-and-people-of-a-place.md) distinguishes each offline or split-screen seat from a remote visitor without a verified sign-in. The browser taster is local. | The standing and guest-list rules in `places::tests_hearth` and `places::standing` distinguish local seats, verified joins and keyless visits. The guides now match these rules. |
| D4 | Only the starter can [stop an ordinary Auto build](../player-guide/plan-copies.md#stopping-an-auto-build). An ordinary chest must fit all unused paid materials. Completed cells stay. A full chest leaves the entire job running. | `plan_stop`, `plan_review_c3c`, `hosted_server/plan_build_tests.rs` and `chest_ui::stop` cover the last beat, restarts, free placements, stale requests, disconnects and selecting the site. Check on physical controllers and in a live joined game. |

The [gameplay rules](../spec/05-gameplay-systems.md#1613-places-and-the-turn-tier-3-s1-to-s5-s8a-and-open-plans-s6a-s6b-1-s6b-2) and [protocol 120](../spec/04-networking.md) record these changes. The clock only advances with play. A Stop can return supplies while the build is under way. **Normal completion still drops any unused blocks at the site.** Collect them before closing the world. That limit follows the existing completion rule, O-B21.

## Other work needed for the roadmap

These are existing engineering limits and missing evidence, separate from the 12 findings. See [known technical debt](../../CLAUDE.md#known-technical-debt-fix-before-building-on-top) and the [engineering dependencies](../roadmap.md#engineering-dependencies).

| Area | Evidence still needed |
|---|---|
| Multiplayer | Account for every item and marked Plan across pack and quest exchanges, refusal, disconnect and restart. Verify villager quests and dedicated population separately. |
| World integrity | Check edits to unloaded sections, local ownership after a seat change and recovery as a world approaches the 64 MiB world record limit. |
| Simulation | Compare solo, solo-hosted, lending host and dedicated play for the same town. Include chest collection and Builder jobs. |
| Travel and release | Run the [two-machine missions](../missions/latest.md), including restart away, then restore a private backup on a clean machine. Verify the signed package on each advertised platform. |
| AAA quality | Measure the proposed frame and tick budgets on named machines. Test access with different controls and without sound. Observe whether newcomers can use and adapt a town after its founders leave. |

For release, record the packaged revision and attach the device and playtest results to the relevant IDs. Keep the dated review as the original evidence.
