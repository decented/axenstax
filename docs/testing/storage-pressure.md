# Saving Millrace under file size pressure

Opt in on Linux with system Python 3, ordinary file size limits and a temporary
filesystem that supports hard links. From `game/engine`, use the checkout’s
build wrapper where present. Expect **one test** and three short-write reports.

```sh
cargo test --lib millrace::tests::town::pressure::town_save_under_file_pressure -- --exact --ignored --nocapture --test-threads=1
```

The runner creates a new private temporary directory and removes it on exit.
Each step starts a fresh copy of just the disposable worker with a clean
environment, private home, temporary and world folders, and no account or
listener. It accepts no world path. Only the three pressure workers have
their soft `RLIMIT_FSIZE` lowered by a Python wrapper before execution.
They ignore `SIGXFSZ` so the kernel can return a write error. The runner
and shell keep their limits. No mount, elevated privileges or disk filling
are needed.

The test accelerates the earlier stages of Millrace Return. The mill fills
the last space and a local visitor arrives after the founder has left.
The test puts a marked, two-course foundation Plan in the bothy chest beside
a sample of cobblestone from the mill. Each attempt moves these goods and
the pick into the bag, then repairs two holes. The Town provides one stone
freely and the other placement costs one block across the boundary.

| Per-file limit | Expected failure in the native GameServer save |
| --- | --- |
| 32 bytes | Preparing the undo manifest |
| 9,215 bytes | Writing the section with the free block, one byte short |
| 9,216 bytes | Writing `world.dat` after both sections were replaced |

Each limited worker checks an actual short write on a probe, then `EFBIG`.
The production save must report the same error on the expected temporary
file and leave the repairs and bag intact in memory. The runner compares
every path and file digest against the original save, both immediately and
after a fresh process reopens it. Expect the original chest, no repairs
and no leftover journal or temporary file.

A fresh worker repeats the moves and repairs under normal limits. Only
`world.dat` and the two sections should change in content. Reopen once more
to check the mill stock, exact paid count, Plan body and mark signature,
and who placed each block. Lifting the free repair should return nothing.
Lifting the other should restore the original count.

This covers a Linux per-file limit on an existing world with one local seat.
Disk exhaustion (`ENOSPC`), power loss, other filesystems and the client’s
autosave and recovery screens need separate checks.
