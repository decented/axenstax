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
