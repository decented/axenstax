# Saving under storage pressure

## Browser storage

After installing the Playwright dependencies in `tools/smoke`, run
`CHROME_BIN=/path/to/chrome npm --prefix tools/smoke run storage`.
Leave out `CHROME_BIN` to use Playwright's Chromium. The test gives a
temporary browser profile a 512 KiB origin quota and uses the game's
IndexedDB code with two pages. All requests stay inside the test.

Check that a 4 MiB replacement and import both fail with a quota error,
the old bytes and card survive reloading, and the same visit can save
after the limit is removed. Two tabs saving the same visit must keep
both results. An old tab saving after deletion must get a recovered
copy while the deleted name stays free. This checks the storage bridge.
Also exercise the compiled game, its refusal message and Save and Quit.

## Millrace under file size pressure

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

## Saving on a full filesystem

On a Linux machine that permits unprivileged user and mount namespaces,
run the following from `game/engine` as a regular user. The test needs
`unshare`, `mount` and `sh`. If the machine disallows private mounts,
leave this case unverified there. Do not elevate privileges.

```sh
cargo test --lib millrace::tests::town::pressure::volume::town_on_full_storage -- --exact --ignored --nocapture --test-threads=1
```

Only the test children see the 8 MiB temporary filesystem. A bounded
write fills it. Leave space for zero files, then for the manifest and
one section, then for the manifest and both sections. Expect `ENOSPC`
on the next write each time. Compare the complete directory with the
original, reopen in a new process, retry with room and count the items
as above. The parent's temporary mount point should remain empty.

Both native runs use one local seat in an existing world. Power loss,
other filesystems and the client's autosave and recovery screens need
separate checks.
