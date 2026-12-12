# Axe'n'Stax code review, 12 December 2026

**Review target** `74080d47` on main, source 0.5.1, protocol 118, native save format 87. Line numbers refer to that revision. Paths below start in `game/engine/src/` unless given from the repository root.

The [bugs and gaps index](README.md) tracks the changes made after this review, verification and remaining limits.

**Recommendation** — prioritise saving, restoring and reopening a world before expanding the railway or promising long-lived towns. A refused import should never replace an existing world. A successful save should give the player a world they can actually reopen. The most important design question is whether a town can stop producing for a while *because it has enough*.

This is a repository-wide, risk-based review. I inventoried the sources and traced selected paths through engine, clients, persistence, game rules, operator tooling, sites, release and tests. It is not a line-by-line audit of all 1,229 Rust files under `src/`, a security certification or a hardware playtest. The cases below are static findings unless a result is explicitly marked as run. The checks proposed for each finding are acceptance tests for future fixes. No engine behaviour or spec decision changes here.

## Fix first

### R1 · High · Browser Restore can overwrite a world

`worlds_ui.rs:140–141`, `menu.rs:604–606`, `wasm_save.rs:242–254,696–711`, `tools/sites/game/static/world_store.js:58–73,203–207`.

Restore names a file from its basename. A failed world listing becomes an empty list, so the name looks available. Even when the list succeeds, two tabs can choose the same free name before either writes. The shared save operation uses IndexedDB `put`, which replaces a matching key. The player asked for an import and can lose their original.

**Ran** the repository's `world_store.js` in a temporary Chrome 159 profile. Two reads both saw an empty list. Two concurrent saves to `local:valley` with distinct single-byte test payloads both reported success. Only one record remained, containing the second byte. Aborting a third write rejected its promise and preserved the second byte. This exercises the storage bridge. The Rust file picker and choice of name were reviewed in source.

**Change** — propagate list failures. Give imports a create-only transaction, retrying a collision with the existing suffix policy. Keep replacement for ordinary saves. **Prove** — seed a distinct world, reject the listing, then race two imports of the same basename in two tabs. Reopen after each case. The original bytes must survive and every reported success must have a distinct key.

### R2 · High · Save and Quit on web can discard the only live copy before storage answers

`save.rs:2801–2824`, `wasm_save.rs:213–228`, `world_exit.rs:507–523,643–660`, `tools/sites/game/static/world_store.js:55–83`. Compare Spec 02 §8.4.

The JS bridge waits for transaction completion and reports aborts. Rust starts that future, returns success immediately and only logs a later rejection. The session marks the save successful and can tear down the world. A missing bridge also returns success. A full browser store can therefore look just like a completed save.

**Change** — carry pending, committed and failed results through to the UI, scoped to the right world and save attempt. Keep the live world through a failed manual save, offer retry or local export, and update cached metadata only on commit. **Prove** — delay completion, abort for quota, remove the bridge and retry. Check the old blob, displayed status, unsaved edits and the reopened world. A late result from an earlier save must never close a later session.

### R3 · High · A failed native save can still allow deletion of the recovery copy

`world_exit.rs:158–171,184–200,458–474,522,573–578,647–659`, `handover/live/personal_adapter.rs:658–671`, `quest_npcs.rs:161–189`, `game_loop.rs:7876–7890`.

The session records failure only after several fallible checks. A personal-player mismatch, for example, returns before `note_save(false)`. The pause menu still shows a failure. After a normal open and a later autosave, choosing Quit without saving can now clear that autosave despite the failed manual save. The personal and quest checks on the periodic path also return with only a log entry.

**Change** — record the result around the entire attempt. Route periodic failures through the normal autosave reporting path. Preserve deliberate abandonment of a retired world. **Prove** — start from a manual save, create a newer autosave, inject each early refusal, press Save then discard. Check the keep label and identical recovery bytes. Retry successfully and check the guard clears. Extend the existing policy tests to call the real driver.

### R4 · High · A save can report success after failing to remove a mined-out chunk

`save.rs:2071–2088,2750–2754,5316–5320`, `server.rs:4570–4583,4633–4638`.

A non-empty section becomes empty. There will be no replacement file, so deleting the old one is the edit. Manual and automatic writers discard the deletion result. Dedicated logs the failure but excludes it from the returned error. A file still present on reopen can restore the mined blocks alongside the player's newer inventory.

**Change** — accept a missing file, propagate all other deletion failures and preserve the previous generation until publication. **Prove** — make only the removal fail while other writes succeed. Test manual, autosave and dedicated saves, reopen, retry and check the block and inventory together. Include an already absent file and an evicted section.

### R5 · High · Later saves can mix generations even when each file is intact

`save.rs:2373–2424,2745–2758,5312–5339`, `server.rs:4215–4230,4592–4619,4775–4815`, `joiner_stage.rs:118–159`.

The staged first save and the size guard solve narrower problems. Later saves replace live chunks before committing the new world record. On a host even stale file deletion precedes the joiner staging callback. Dedicated deliberately writes the new record after a partial chunk failure, returns an error and settles the staged joiner data against the record on disk. A chest moved between sections can thus have its blocks and contents saved at different moments. Returning an error alone cannot restore already replaced files.

**Change** — make chunks, deletions, world state, relevant metadata and companion player records addressable as one recoverable generation. Choose a journal or immutable changed files and one durable manifest after measuring disk headroom. Keep the existing first-save and size protections. **Prove** — extend `test_integration/chunk_records.rs`, `plan_cut_matrix.rs` and the server's intentional partial-write test. Interrupt every publication step, including a failed stage before the first write. Reopen twice. Require the complete old or new state, one copy of each paid item, no yield from free blocks, intact Plan identity and no stale player record. Test fallback from a damaged autosave separately.

### R6 · High · Native import assumes ownership of a directory it has not reserved

`native_world_io.rs:72–100,149–164,211–228`, `save.rs:2341–2359,2373–2403,5198–5222`.

The importer checks that a path is absent, then writes it and recursively removes it on failure. Another local instance can create the directory between those steps. The losing import could write into or clean up the other instance's world. The fork path already uses exclusive directory creation.

**Change** — reserve each candidate atomically, preserving the import naming conventions. Clean up only a directory reserved by that attempt. **Prove** — synchronise two imports after name selection, fail one after reservation and verify that the other's files remain identical. Include single worlds and profile bundles.

## Quality and delivery

| ID and priority | Finding and evidence | Change and acceptance check |
|---|---|---|
| R7 · Medium | **Right-stick turn speed follows frame rate.** `gamepad.rs:18,215–229` multiplies by time. `game_loop.rs:13331–13351` supplies 1/60 once per rendered frame. `camera.rs:565–570` applies it directly. At full horizontal deflection this gives 1.25, 2.5 and 5 radians per second at 30, 60 and 120 fps. The Workshop also assumes 60 fps at `game_loop.rs:4691`, `lib.rs:1025–1036`. | Use bounded elapsed time for continuous stick input and limb easing. Keep mouse and touch displacement separate. Replay the same second at each rate, including two controllers, pause/resume and a hitch. Compare yaw and time to full separation. |
| R8 · Medium | **The performance display misses expensive work.** `game_loop.rs:13016–13029,13110–13138,20750–20769` excludes frames of one second or more, includes menu samples in the rolling display and records tick time before the hosted simulation. The catch-up timer measures a different interval. | Separate playing, loading and menu samples. Keep long stalls in a diagnostic series even if the quality governor ignores them. Time through the host step. Inject a 1.2 s frame and a 40 ms server step and require both to appear in local evidence. |
| R9 · Medium | **The last guardian copy is best effort on exit.** `world_exit.rs:622–624` flushes a buffer. `guardian_copy.rs:225–246,259–289,323–330` detaches the sending thread. `lib.rs:3265–3284` can end the process immediately. The buffer test proves removal from memory, not delivery. | Avoid a completeness promise. Give shutdown a bounded chance to finish outstanding work and distinguish local queueing from a confirmed send. With a fake delayed transport, test ordinary leave, immediate quit and timeout. Keep the existing recipient and no central logging. |
| R10 · Medium | **A desktop can advertise another platform's update.** `tools/sites/docs/app.py:323–357,403–412`, `versioning.py:106–141`, `update_check.rs:198–213,289–299`. **Ran** the pure manifest function with a 0.5.0 AppImage and 0.5.1 APK. It returned version 0.5.1 with no AppImage. Without a signed event the client compares the global version for notification. This does not authorise an install. | Preserve the global manifest contract, add per-platform availability and test both directions of a staggered release. A Linux 0.5.0 client should see no newer Linux build in this example. Signed release authority must stay unchanged. |
| R11 · Low | **One shared walking cadence covers every seat.** `game_loop.rs:13141–13150` always passes false, and `audio.rs:364–370,492–498` uses one timer. Sprint timing is unreachable here and one walker can mask another. | Track cadence by seat or distance and mix with a deliberate cap. Listen to solo walking, sprinting, staggered split-screen movement and one seat stopping. |
| R12 · Medium | **The railway cannot take some imported worlds' owners home.** A profile import keeps both copies as `valley` and `valley (web)` (`native_world_io.rs:72–94,183–225`). The space and brackets fail `home_lines.rs:85–116`. No home line can be made and the same check rejects the in-memory fallback, including Go back after a failed visit (`gate_travel_game.rs:240,290,391,820–858`). The world remains in the lobby. | Separate the friendly suffix from a valid unique folder name. Handle existing imports without weakening path or ownership checks. Import a profile twice, host the second copy, ride out and return immediately, then after restarting away. Also test Go back with a closed destination. Check that the first copy never opens in its place. |

## Where the design and code pull apart

**D1 · Full store, failing town.** `places/mill.rs:504–532` stamps output only on success. `places/works.rs:29–30,94–97` stops counting it after 24,000 ticks (20 minutes at 20 Hz). `places_reads.rs:314–330`, `places/capacity.rs:81–102` and `places/step.rs:117–146,231–267` feed that into the next recount. With all Stone Mill destinations full, zero working mills eventually means zero Stone supply. In an active place progress can then slip. This follows the written rule. It creates pressure to throw away surplus.

Compare two otherwise identical living Hamlets for more than a working window and a recount. Only one has room for output. Also test absent power, removed natural stone, a missing chest and an unrelated item filling the chest. Consider counting *demonstrably ready with sufficient matching stock* separately from blocked or idle. Never create items, award extra output for shuffling, or turn a full chest alone into proof of supply. This needs a design decision and playtest before any rule changes.

**D2 · No useful instruction when only time can help.** At the start of Saga on neutral land Food needs 24 and can supply at most 15. From `places/step.rs:22–60`, `places/state.rs:143–151`, `places/capacity.rs:60–78` and `places/land.rs:138–185`, the first attainable rounded need is 15 after just over 42½ lived hours at 20 Hz. With all four Food conditions met and the place alive, the ask list can be empty throughout that wait. This is a pace choice. Test a plain Hearth cue that the fields are doing enough and the place needs time. No countdown. Compare with genuine missing capacity, all three paces and the first return after a break.

**D3 · The guide conflates local seats with remote guests.** `places/standing.rs:38–46`, `hearth_game.rs:66,164` and `places/tests_hearth.rs:37–41` use a local seat key even offline. A remote guest without a verified key has none. `docs/player-guide/guests-and-people-of-a-place.md` says everyone needs sign-in. Check the same distinction in the Hearth guide and remove the obsolete browser-on-dedicated example in `docs/player-guide/places.md`. Test the explanation with solo, second local seat and remote guest.

**D4 · The builder cannot change their mind after committing.** The [Plan guide](../player-guide/plan-copies.md) describes the current rule. Cancelling an upload in `plan_build_panel.rs:166` does not stop an accepted job. A later Plot claim can leave materials unused. The tests at `hosted_server/plan_build_tests.rs:444,563` expect those blocks to drop at the site. If the builder left and the world closes, uncollected drops are gone. This is documented behaviour. Before offering a way to stop, decide who may stop whose job and where the unused portion will be kept. Test a stop coinciding with the last placement, a repeated request, disconnection and restart. Preserve completed work and settle the remainder exactly once, with no refund for a free placement.

## Foundations to retain and work to sequence

- **Survival and the Turn.** Keep the pure integer ladder, active-place rule, per-cell free provenance, no-drop checks and saved scan order. A full sweep takes 27 seconds per continuously active place at three columns a second before recount latency. Profile the per-column heat-source by chest search in `places_reads.rs:169–215` and the all-machine walk per recount before increasing settlement counts. No measured slowdown is claimed.
- **World authority.** Treat the existing Mirror inventory, incomplete pack and quest recovery, internal Strict mode and `--no-lend` as known debt. First prove R5 with paid, free and marked Plan cases. Compare solo, solo-hosted, lending host and dedicated results. Only then consider changing defaults or extending transactions. Keep villager quests and dedicated population separate acceptance items.
- **Travel and permission.** Retain the save-before-leave check in `gate_travel_game.rs:231–255`, the distinction between home and onward transit, and the local home-line check. Test failed save, closed destination, restart away, return and a third-world onward ride using the [scripted rider](../testing/scripted-rider.md) and two actual computers. An arrival marked unconfirmed is inconclusive. Contact identity is not proof of the live host. Keep the web build local.
- **Structure.** A count of tracked Rust under `game/engine/src` gives 675,622 lines including tests. 367 files exceed 500 lines and 40 exceed 2,000. `game_loop.rs` alone has 28,284. First extract the save outcome and frame timing paths under behaviour tests, then inventory settlement. Keep one authority for each rule. Avoid a simultaneous crate split, format change and renderer upgrade.
- **Distribution.** Keep the manual CI policy, version parity, signed updater boundary, browser exclusions and rider checks in `check.sh`. Add a check that the two roadmap summaries agree with the canonical source snapshot and that every roadmap route renders. A source version alone says nothing about the signed artefact available for each platform.

## Verification during this review

The docs site passed 32 unit tests, the game site 79 tests, marketing 106 and the Node login suites 11. All five console test scripts also passed. The Python site checks reported test client deprecation warnings. Local requests to the docs, project and player versions of `/roadmap` returned HTTP 200. Chrome showed no page overflow at widths of 360, 768 and 1,440 pixels.

The repository requires an explicit build request. I did not run `./check.sh`, compile the engine or play through these scenarios on devices. The site tests give no assurance about Rust save recovery. Before accepting fixes, run the regression gate and the interruption, browser and two-machine exercises above.

The [roadmap](../roadmap.md) turns these priorities into player-facing acceptance criteria. The [design reading](2026-12-12-design-reading.md) explains why having enough should change what a player can choose to do.
