# Ten-minute performance run

Use a local stopwatch and notes. The [roadmap budgets](../roadmap.md) are
proposals. A complete run means ten minutes were measured.

1. Record the build, hardware, OS or browser, graphics preset, frame cap,
   automatic quality setting, test seed, save revision and player count.
   Time cold launch to playable separately. Warm up once and reset to the
   same start, weather and time of day for each measured pass.
2. Choose **Pause → Performance → Start 10 min run** on the device being
   measured. On a phone, scroll the pause controls. Starting resumes play.
   Keep the app in focus. Leave F3 off and keep the same display orientation.
3. Walk the agreed wet route for three minutes. Build at the shelter for
   three, then take the cart through the town at night for four. Play a
   few extra seconds to finish the last interval. Keep stalls during normal
   streaming and autosaves in the result.
4. Open **Pause → Performance**. Copy the row below into local notes. Open
   the slow frame list and note each frame number, time and duration. Record
   the result before starting again or leaving the world. Repeat three warm
   runs in total. Keep partial results separate and repeat interrupted runs.

| Run | Duration | Screen / world px, scale changes | Frames, P95 / P99 / worst ms | Frames over 100 ms | Ticks, local server ticks, ticks/s | Tick P99 / worst ms |
|---|---|---|---|---|---|---|
| 1 | | | | | | |
| 2 | | | | | | |
| 3 | | | | | | |

For the hosted comparison measure on the host and verify the local server
tick count. Repeat in a busy town with five, then ten players where supported.
A joining device can only report its own work. Keep the long soak and memory
checks separate. No names or addresses are needed.

## Local Millrace rehearsal on a desktop

This optional native library test exercises the three legs above on the same
map and reports completed offscreen frames. Use it to compare changes between
builds on one machine. Keep the windowed, phone, hosted-group and cold launch
runs on the sheet above. Only a device run measures what the player sees on
the display.

Run in a clean checkout on a Vulkan adapter with room for the block atlas.
Allow the machine to settle, keep the power mode fixed and record the CPU
model alongside the results. Run one build at a time. The examples below
assume a standalone checkout. Where the maintainer's build wrapper is
installed, use that for the Cargo invocation.

```sh
cd game/engine
export AXENSTAX_REHEARSAL_REV="$(git rev-parse HEAD)"
AXENSTAX_REHEARSAL=smoke cargo test --release --lib game_harness_millrace_performance_rehearsal -- --ignored --nocapture --test-threads=1
```

**Smoke** measures one 40-second pass of 12, 12 and 16 seconds. A **full**
run measures three ten-minute passes. Each has legs of 180, 180 and 240 seconds. From
the same directory, with the same revision set, run

```sh
AXENSTAX_REHEARSAL=full cargo test --release --lib game_harness_millrace_performance_rehearsal -- --ignored --nocapture --test-threads=1
```

Set `AXENSTAX_REHEARSAL_RUNS` to 1, 2 or 3 to change the repetition count.
Full runs require a release build. Keep shortened and debug runs separate.
An ignored test run without the mode variable does no rehearsal. Count only
complete output records. Each pass prints one JSON line prefixed with
`AXENSTAX_REHEARSAL ` to local standard error. Keep the records locally with
the build revision and notes. There is no upload or player-build command.

### What runs

Every repetition starts a new headless engine and private temporary worlds.
It warms the renderer by driving all three legs for 20 seconds in a practice
world, discards that world, then loads a fresh Millrace Crossing on the same
device. Both copies use Survival, Peaceful, mobs disabled, seed 5, generator
v4, normal pace and one player. The solo-hosted server runs locally without
a network transport. The fixture repairs two sleepers and connects the rail
to the quarry before play. Medium supplies the quality settings at 1920 ×
1080 with seven columns of view distance, automatic quality off and audio
muted. Removing Medium's 60 Hz cap makes the settings label Custom.

- **Rain.** Walk from the west bank through the bothy doorway and out along
  the repaired crossing, then back. Fixed daylight and rain continue through
  building.
- **Build.** At the bothy, put up a two-by-two oak screen with two stacks of
  planks in the hotbar. Mine it back by hand, then repeat.
- **Cart.** At clear night, board the waiting cart and ride over the crossing
  to the quarry, then back. Reboard at each terminus.

The fixture sets the starting position for each leg and steers the camera.
The game processes movement, mouse presses, placements, mining, boarding and
cart motion. The clock runs continuously across leg changes. Ordinary chunk
streaming, rebuilds, tick catch-up limits and autosaves remain enabled. Read
`actions` for distances, turns, placed and mined blocks and arrivals. The
test checks movement in and out of shelter, actual edits, riding, draw calls
and local authority ticks. A failed test or a missing record is inconclusive.
The route is short, with a few buildings. Measure a busy town separately.

### Reading the evidence

- `init_s` covers creation of the game and GPU device. `practice_load` and
  `measured_load` give world entry and the first submitted play frame
  separately, outside the timed samples. Loading screens are unpainted.
  Process launch, driver caches and the desktop compositor need independent
  measurement.
- `measured.rain`, `build`, `cart` and `total` give seconds, frame, wait and
  logical tick counts, nearest-rank P95, P99, worst time and counts over
  100 ms. Tick rates use the measured seconds. The live Performance recorder
  supplies the tick durations, including the local server. The test checks
  the server's own tick counter and rejects interruptions and sample limits.
- Frame intervals run from one completed frame to the next, starting at
  the timed loop entry. A long frame stays wholly in the leg that began it.
  `stalls` lists every frame **strictly over 100 ms**, with its one-based
  frame number and start time from the timed loop. The separate
  `live_frame_intervals` use the game's start-to-start clock, which has one
  fewer interval and ends before the last frame finishes. Join
  `autosave_attempts` to `stalls` by frame number to see which long
  frames included an autosave. Each entry records the whole frame and its
  save timings. An entry with `attempted` true is the frame that took the
  world's moment: the copy of the sections and the record. A later entry
  with `attempted` false is the frame that heard the save had ended, and
  carries the save thread's own stages, each named `save thread: ...`:
  section comparison, recovery preparation, replacement writes and commit.
  Those ran beside the game, so add them to no frame. An entry alone does
  not establish that the save committed.
- The test encodes the live world and HUD to an sRGB target, submits them
  together and waits for GPU completion on every frame. It never takes a
  screenshot. `wait` is time spent waiting after submission, which can
  include scheduling delays. The GPU can already be executing during
  submission. This serialises frames and skips window acquisition, present,
  display pacing and scanout. Report this separately from live device frame
  pacing and the roadmap targets.
