# Offline hosted simulation run

Use this native test for the [simulation and scale proposal](../roadmap.md#5-bring-the-whole-game-up-to-the-standard-of-that-valley). Run five guests first, then ten on a host with enough headroom. The dedicated server supports both counts. Its usual limit is eight. This test attaches in-memory channels directly, with zero listener slots. It opens no network connection and needs no GPU, login, personal world or credentials.

## Running it

Run one command at a time from `game/engine`. Follow the checkout’s build wrapper instructions where present. Keep the machine awake and use a release build for timings. Run each guest count in a separate process so the process memory peak starts afresh.

With `AXENSTAX_SOAK_SECONDS` unset, each smoke case runs 240 measured ticks without pacing, plus startup, warm-up and recovery. Check that the test runner reports one executed test for each command.

```bash
cargo test --release --lib test_integration::hosted_soak::hosted_soak_five_guests -- --exact --ignored --nocapture --test-threads=1
cargo test --release --lib test_integration::hosted_soak::hosted_soak_ten_guests -- --exact --ignored --nocapture --test-threads=1
```

For a paced run, set a whole number of seconds from 15 to 28,800. The first example is a one-minute check. The second requests the full eight hours. Substitute either guest count as needed.

```bash
AXENSTAX_SOAK_SECONDS=60 cargo test --release --lib test_integration::hosted_soak::hosted_soak_five_guests -- --exact --ignored --nocapture --test-threads=1
AXENSTAX_SOAK_SECONDS=28800 cargo test --release --lib test_integration::hosted_soak::hosted_soak_ten_guests -- --exact --ignored --nocapture --test-threads=1
```

Keep the console output locally with the revision, hardware, OS, power mode, free memory and storage type. The temporary world is removed on normal exit. No result is uploaded.

## What runs

The dedicated host uses seed 4242, Peaceful, a clear sky, simulation radius eight and full chunk pushes (`--chunk-sync all`) at client radius three. Sixteen furnaces and sixteen hopper lines work alongside a raised walk with two-block stone sidewalls. The fixture replenishes inputs and collects outputs every 400 ticks. Each guest is placed once on entry. Subsequent movement, turns and jumps use normal client inputs and server physics. The clients receive and acknowledge chunks and unload distant columns. They retain their initial inventory window and apply later progression snapshots through the client inbox before acknowledging the matching frontier. The output counts those later installations.

Initial joins and 48 further warm-up ticks are timed separately. After 50 measured ticks and every 1,200 ticks thereafter, one guest disconnects. Three ticks later a fresh guest joins through the normal handshake. The fixture checks that the freed slot is reused. Guest sessions carry no signed identity or persistent bag.

The dedicated server's periodic save starts every 1,200 ticks and is written on a thread of its own while the guests play on. Runs of at most a minute also save halfway through. Once a save has landed, the run checks that its clock and seed are those of the moment it was taken. The first and each 60th save also reopen the chunks read-only and compare all working machines and both ends of each hopper line. A final save outside the measured interval is followed by dropping the host and clients, reopening the host from disk, checking the clock and machines, and advancing a tick.

## Reading a result

- **Tick times** measure `HostedServer::tick`, including input processing, simulated guests, streaming, machines, per-client state and the reconnect handshake ticks. P50, P95 and P99 use nearest rank over every measured tick. The first overrun includes its one-based tick number and duration.
- **Phases** (`phase=`) split that tick time by the work done, largest mean first, with the worst single tick for each. Some work runs only every fourth tick or less often, so its mean hides its cost: read `max_ms` and the `slowest=` line, which averages the split over the slowest 1% of ticks. Each `slow_tick=` line names one slow tick and its main phase. Phase timing exists only in test builds.
- **Work counts** (`count=`) give the total and the worst tick for work that does not depend on the machine's speed: chunks encoded for guests, and chunks read for falling blocks. Compare these between revisions when the timings are noisy.
- **Delivery** (`delivery=`) counts the columns that were in a guest's range at the end of a tick and not yet sent. `wait_ticks_mean` and `worst` are how long those columns waited, and `nearest_unsent` is the closest such column to the guest, in columns. A column sent in the tick it came into range is not counted. `walking` is the ordinary case. `joining` covers a new guest's first view.
- **Throughput** divides completed ticks by elapsed wall time. It includes client intake, what each save held the game for, output and any pacing sleeps. `work_over_50ms` counts cycles that exceeded 50 ms before sleeping. The 20 Hz schedule keeps absolute deadlines and allows catch-up. A single stall can make multiple completions late. Runs stop at the requested wall time or tick count, allowing an operation already under way to finish.
- **Queues** show starting, peak and final totals and signed growth. The periodic arrays give queued state bytes, unacknowledged chunk packets, pending edits, waiting movement inputs, inbound packets and loaded server columns, in that order. Compare several points to distinguish a join burst from sustained growth.
- **Saves and memory** report three times for each save. `write_ms` runs from the moment it was taken until it was settled, rounded up to a tick. `held_ms` is all the game waited: taking the moment, then settling it. `save_start` gives that first part by stage. `check_ms` is the test reading the save back, which no server does, so the 50 ms schedule and the wall time leave it out. Runs before 14 December 2026 counted it, and wrote the save on the server's thread. File sizes are logical bytes for `world.dat` and the entire world folder. Linux `VmHWM` includes the host, all clients, the test runner and read-only verification. Other systems may report `unavailable`.

The proposed target is 20 ticks per second with full tick P99 below 50 ms. A green test checks the workload and recovery assertions only. Compare the measured numbers separately and mark any partial run. Smoke throughput cannot establish an eight-hour result. This fixed route omits rendering, physical network latency, real player behaviour, signed-player recovery and loss of power. Pair it with the [device run](performance-route.md) and separate live and recovery exercises.

For an earlier failure, repeat the same number of simulated ticks with
`AXENSTAX_SOAK_UNPACED=1` and the original `AXENSTAX_SOAK_SECONDS`.
This is a diagnosis run for the workload. Use the paced form for the
eight-hour result.
