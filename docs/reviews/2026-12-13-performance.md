# Millrace performance rehearsal · 13 December 2026

The [ten-minute route](../testing/performance-route.md) ran three times on
development revision `014d33a9`, in an optimised native build. The machine
used an i5-1135G7 and Intel Iris Xe graphics with Mesa Vulkan on Linux.
The 1920 × 1080 scene used settings based on Medium with contact shading,
a view distance of seven chunks, audio muted and automatic quality disabled. The renderer
ran offscreen with one local authority and one player.

| Run | Frame P95 | Frame P99 | Longest frame | Tick P99 | Ticks/s |
|---|---:|---:|---:|---:|---:|
| 1 | 9.74 ms | 12.02 ms | 306.5 ms | 3.96 ms | 19.997 |
| 2 | 9.72 ms | 12.12 ms | 306.0 ms | 4.35 ms | 19.997 |
| 3 | 9.65 ms | 12.10 ms | 306.1 ms | 4.38 ms | 19.997 |

All three P95 results met the proposed 16.7 ms frame target for this
setup. The measured entries took about 5.03 seconds. There were 3 stalls over
100 ms at the five-minute autosave boundary and 0 elsewhere.
The save-time stalls are the next frame-pacing problem to measure.
The route now records the frames that attempt an autosave and can time
the native write phases. It will take a fresh comparison to identify
which phase needs reducing.

## Hosted smoke

The [hosted smoke](../testing/hosted-soak.md) used the same optimised build.
Guests were separate clients attached through local test transports.
The 240 measured ticks in each run were unpaced.

| Guests | Tick P99 | Longest tick | Measured throughput |
|---|---:|---:|---:|
| 5 | 22.27 ms | 25.32 ms | 136.7 ticks/s |
| 10 | 33.10 ms | 41.82 ms | 104.3 ticks/s |

Both cases exercised movement, streaming, departure, rejoin, periodic
saves and a cold reopen. The eight-hour paced run is a separate check.
These timings do not establish presentation latency on a real display
or latency over a network.

## Paced ten-guest follow-up

The first eight-hour attempt ended about 92 seconds into the workload.
The walking test client installed the initial progression snapshot and
left a later snapshot pending. The server reached its delivery deadline
and released the guest. The updated test client retains its actor,
advances the corresponding numbered window event, installs the snapshot
through the client inbox and sends the acknowledgement produced there.

The optimised `04dcfa72` rehearsal completed 3,600 of 3,600 ticks in
180.06 seconds on the same machine. Tick P95 was 23.95 ms, P99 was
28.58 ms and the maximum was 70.37 ms. There was one host tick over
50 ms and four work cycles over 50 ms, including client intake and
save verification. Three guests disconnected and rejoined their freed
seats. One later progression snapshot was applied. Four saves succeeded,
including the final recovery point. Cold reopen and the next tick took
1.71 seconds. The peak process memory was 300,812 KiB. The measured
world used ext4 and the test ran with in-memory transports.

## Native autosave phase timing

One additional full route on optimised `04dcfa72` measured 9.49 ms at
frame P95 and 11.96 ms at P99. The only frame over 100 ms was the
313.87 ms frame at the five-minute autosave, during the build leg.
The native save occupied 298.80 ms of that frame on ext4.

| Save phase | Elapsed |
|---|---:|
| Compare sections | 0.20 ms |
| Prepare the recovery journal | 28.58 ms |
| Write replacements and sync live folders | 263.25 ms |
| Finish the transaction | 6.41 ms |

The replacement phase also includes preparing joiner recovery records
and writing the world metadata. A more detailed trace can distinguish
per-file data sync from directory sync and record how many files each
phase handles. Any speed-up must keep the durability and rollback
boundaries in [Spec 02 §8.4](../spec/02-world-format.md).

## Longer hosted attempt

The next paced ten-guest attempt ran for about two hours and 34 minutes
on `04dcfa72`. It made 154 periodic saves. Both hourly read-only
reopens matched the running machines. The test stopped when a guest
drifted beyond the side of the raised walk. The next fixture adds
solid sidewalls and checks both edges with normal sprint and jump
physics before another long run.

The machine ran other builds and tests during this attempt, and the
host was later confined to one physical core. More ticks exceeded
50 ms than the proposed eight-hour P99 budget allowed. Use the quiet
three-minute run for the separate short-duration timing evidence.

The bounded walk passed a direct test that sprinted and jumped towards
each sidewall using Survival movement. The optimised `a7c3186d`
three-minute run completed all 3,600 measured ticks at 19.99 ticks/s.
Tick P99 was 46.52 ms and the maximum was 75.80 ms. Three reconnects,
one later personal installation and the cold reopen passed. The new
eight-hour run started at 08:37:54 UTC on that revision.

## Eight-hour hosted result

The bounded walk on `a7c3186d` finished all 576,000 ticks at 16:38 UTC,
after 28,800 seconds at 20.000 ticks/s, with ten guests on ext4.

**Stability and recovery passed.** The host made 480 periodic saves and
a final one. Saves at the first minute and at each of the eight hours
were reopened read-only and matched the running machines. All 480
departures rejoined. The final cold reopen and its next tick took 3.15
seconds. Every queue ended empty. Peak memory was 301,716 KiB, 44 KiB
above its level at tick 327,600, and the world folder stayed at 21.26 MB.

**Tick timing failed.** P50 was 1.27 ms, P95 62.75 ms, P99 111.43 ms
and the longest tick 353.56 ms. The target is P99 below 50 ms. In all,
41,185 ticks took longer than 50 ms, and the limit for this run is 5,760.

| Part of the run | Ticks over 50 ms | Share | Median save write |
|---|---:|---:|---:|
| Before other builds, to tick 327,600 | 6,041 | 1.8% | 84 ms |
| With other builds, from 13:11 UTC | 35,144 | 14.1% | 107 ms |

Development builds and a short disk benchmark shared the machine from
13:11 UTC, and an unrelated endurance test joined them at about 15:03 UTC.
That load coincides with the rise in the second row. The first row was
over the 1% allowance without them. The first and third hours were
inside it at 0.7% and 0.6%, and the second and fourth were outside it
at 2.3% and 3.0%.

This revision still read every cell round every guest for falling sand
five times a second. The next section measures the replacement.
A repeat of the full eight hours has not been run on it.

## After the save and falling-block changes

Revision `c8e22ad0` repeated the ten-minute route three times and the
three-minute ten-guest run twice on the same machine and disk. No other
project build ran. The load average was between 3.4 and 5.4 at the
checks, so some other desktop work was present.

| Route run | Frame P95 | Frame P99 | Longest frame | Native save | Tick P99 |
|---|---:|---:|---:|---:|---:|
| 1 | 9.73 ms | 11.99 ms | 78.9 ms | 66.0 ms | 0.77 ms |
| 2 | 9.49 ms | 12.52 ms | 78.9 ms | 66.6 ms | 0.95 ms |
| 3 | 9.93 ms | 12.96 ms | 79.2 ms | 66.5 ms | 0.93 ms |

No frame passed 100 ms. The longest frame in each run was still the
five-minute autosave, down from about 306 ms. Writing the replacements
fell from 263 ms to about 31 ms. Preparing the recovery journal is now
the larger single part of the remaining work at 28 ms.
The route changes only a few sections. Time a save after a large
build separately.

| Ten guests, 3,600 paced ticks | Tick P95 | Tick P99 | Longest tick | Over 50 ms |
|---|---:|---:|---:|---:|
| Before, `04dcfa72` | 23.95 ms | 28.58 ms | 70.37 ms | 1 |
| After, first run | 1.78 ms | 8.22 ms | 30.95 ms | 0 |
| After, second run | 2.38 ms | 12.37 ms | 28.99 ms | 0 |

Both runs passed three reconnects and a cold reopen. The dedicated
save's own write took 75 to 137 ms, outside the timed tick, and the
work cycle passed 50 ms three times in each run, at the saves. A guest
can still notice that pause. The full eight hours has not been repeated
on this revision.

## Overnight check of the whole Library build · 14 December 2026

On `3c31139f` (save format 91, protocol 121), release build.

**Stability and recovery.** The paced hosted run with ten guests was planned for
eight hours and was stopped by choice after 4 hours 7 minutes (tick 296,400). It did
not fail. All 247 saves succeeded, the saved sections were read back and verified at
every 60th save, there were no panics, and peak memory settled at 298,548 KiB. It
stopped before its closing checks, so it is not an eight-hour result.

**Timing.** No tick ran late. A save took 76 ms at the median and 130 ms at the worst
in the first 235. The last 12 reached 195 ms after other builds began on the same
machine, so they say nothing about the game. Another project's network test ran beside
the whole run at about 9% of one core.

**The Millrace walk, once.** 600 seconds, worst frame 51.9 ms, P99 10.7 ms, none over
100 ms, worst tick 43.2 ms. The three earlier runs had a worst frame of about 79 ms.

**Graphics tests.** 43 of 47 passed. One failure is the known `--no-lend` limit. The
other three led to fixes after this revision.

The work merged after `3c31139f` changes saving, hosting and the Great Work windows, and
has had no long run of its own.

## Saving after a large build

A new opt-in test rebuilds whole sections and times the save. Compare
`decce284` with `5a919f70`, ten saves each, alternating in one session on
the same ext4 disk. These are test builds, so treat the sizes of the
differences as the result. The load average was between 4.2 and 9.5.

| Changed sections | Autosave before | Autosave after | Range after | Load before | Load after |
|---:|---:|---:|---:|---:|---:|
| 4 | 45.5 ms | 32.5 ms | 32.0 to 33.1 | 4.5 to 8.4 | 4.9 to 7.3 |
| 64 | 68.3 ms | 42.8 ms | 42.7 to 45.9 | 4.9 to 8.4 | 4.9 to 7.3 |
| 512 | 293.6 ms | 156.1 ms | 153.9 to 160.2 | 4.9 to 8.4 | 4.7 to 7.0 |
| 2,000 | 1,028.1 ms | 524.0 ms | 513.7 to 552.8 | 4.6 to 8.5 | 4.6 to 7.0 |

Manual and dedicated saves were within 4 ms of these medians up to 512
sections and within 3 ms at 2,000 after the change.

The journal already linked the old files instead of copying them. Its
28 ms went on separate waits for the disk. One was unnecessary, and so
was a separate wait for the world record. A third cost grew with the
build: each file's sync flushes the drive, and only flushes that wait
together are merged. Eight threads kept most of them apart.

The process-loss rehearsal at all 15 stops and the file-size and
full-disk rehearsals passed on `5a919f70`. The Millrace route and the
ten-guest run have not been repeated on it.

### Would a background save be worth it?

Yes, for large builds. Five waits of about 6 ms each remain however little
changed, so a small save still misses a frame or two at 60 frames a second.
A save of 512 sections still takes longer than three 50 ms ticks. Merging
more waits cannot fix either. It needs:

- A copy of the changed sections, the world record and the joiner records,
  all taken in one tick. Encoding and comparing 2,000 sections took 60 ms
  here, so the comparison with the disk must move off the tick too.
- One save at a time. Quitting, a manual save and a world handover wait for
  the one in progress. The handover fence assumes today that no save runs
  on another thread.
- The session to learn which sections reached the disk only after the
  commit. A section mined out while the save runs must still be deleted by
  the next one, or a player could keep the goods and get the block back.
- Joiner records published, and any failure shown to the player, after the
  commit and on the game's own thread.
- The same journal, order and rehearsals, with stops added while play
  continues.

That changes who owns a save, so build it as a separate piece of work.
