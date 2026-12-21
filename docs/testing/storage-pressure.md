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
copy while the deleted name stays free. The second test aborts a transaction
after its write request succeeds, then checks a retry and simultaneous imports
reserving the same name. Reopening must retain both copies independently.
These tests check the storage bridge.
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
| 9,216 bytes | Writing `world.dat` beside the old one, with both sections staged and none replaced |

Each limited worker checks an actual short write on a probe, then `EFBIG`.
The production save must report the same error on the expected temporary
file (the manifest has no temporary name) and leave the repairs and bag intact in memory. The runner compares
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

## Losing a process during a save or recovery

Opt in on Linux from `game/engine`, using the checkout’s build wrapper
where present. Use a writable temporary filesystem with ordinary file
locking. No Python, mount or elevated privileges are needed.

```sh
cargo test --lib millrace::tests::town::pressure::crash::town_survives_process_loss -- --exact --ignored --nocapture --test-threads=1
```

Expect **one test**, with eight abrupt stops in the manual run and seven
in the automatic run. Each run creates a separate private Millrace Return
world. Only a freshly launched copy of the disposable worker can arm the
test hook. It calls Linux `_exit(86)` inside the transaction, skipping
destructors, exit handlers and error handling. The runner requires that
exact status and checks the live files before launching the next worker.
It never accepts a PID, sends a signal or opens a player’s world.

Start with two paid planks in separate high sections. The newer autosave
has already lifted one into the bag. The older manual save still has both.
Only the fixture sets the older file’s timestamp, before any interruptions.
Each attempt moves the other plank to a new section, changes the player’s
position and selected slot, and repeats the chest transfers and two Millrace
repairs above. These are fixture edits without travel or reach checks.

The automatic run saves as the game does. It takes one moment, then loses the
process on the save’s own thread while the first one goes on placing and
removing planks and counting ticks. None of that later play may appear in
either reopen.

| Stop inside the writer | Expected on the next two fresh opens |
| --- | --- |
| Backups synced, before publication of the undo journal | Previous autosave |
| Undo journal ready, before section changes | Previous autosave |
| Empty sections deleted, manual save only | Previous autosave |
| First actual section replacement, with the others still staged beside their live files (two for a manual save, three for an autosave), and the new `world.dat` and metadata staged too | Previous autosave, with no staged file left |
| New `world.dat` in place | Previous autosave |
| Metadata replaced, including retirement of the old autosave record on manual save | Previous autosave, even after a second interruption during recovery |
| Commit directory synced, before backup cleanup | New manual save or new autosave, according to the writer |

For the metadata case the next worker stops after restoring just
`world.dat`. The runner checks that the metadata and repairs are still
new and the undo journal still exists. The next two workers must each
open the original autosave. After every rollback compare all paths and
file digests with the original tree. Before journal publication and
after a commit compare them with the tree seen at the stop. In both
cases inert `.save-preparing` backups can remain until the next save.
Finish with a clean manual save and reopen. Both emptied sections,
the autosave and both journal directories must be gone.

Each reader checks which copy opened, the Town and its mill, the player
and chest, the single marked Plan and its signature, and every moved plank.
On the new generation it also lifts the repairs in memory and checks the
paid and free returns. A second reader must see the same stock and repairs.

These Linux rehearsals use one local seat in an existing world. The process
test exercises the client save functions, the autosave’s thread included, and copy selection with a test
seat. The kernel and storage device keep running. Physical power failure,
other filesystems and the client’s recovery screens need separate checks.

## Filesystems without hard links

The journal links the files a save will replace and copies them where a link is
refused. The ordinary tests refuse every link and repeat each interruption for all
four kinds of save, in the save and again in the recovery. They also fail the sync of
each copied file in turn. Both run in `cargo test --lib save_transaction::`.

## Timing a save after a large build

From `game/engine`, with `TMPDIR` on the kind of disk worlds live on. It refuses a
folder in memory on Linux. Run nothing else heavy.

```sh
cargo test --lib save_transaction::timing::a_save_after_a_large_build -- --exact --ignored --nocapture --test-threads=1
```

It rebuilds 4, 64, 512 and 2,000 whole sections, five times each, and times the manual
save, the autosave and the dedicated save. Each row gives the load average, the total
and the time in each stage. Compare revisions only within one session.

## Timing what an autosave leaves on the game's thread

See [the plan](../superpowers/plans/2026-12-14-background-save.md). Both tests use
generated worlds in a temporary folder and open no player's world. Run them in an
optimised build, with nothing else heavy running. The first needs about 600 MB of memory.

```sh
cargo test --release --lib save_transaction::timing::the_parts_of_a_save_that_must_stay_on_the_game_thread -- --exact --ignored --nocapture --test-threads=1
cargo test --release --lib save_transaction::timing::the_first_autosave_after_a_manual_save -- --exact --ignored --nocapture --test-threads=1
```

The first times the copy of the world's sections, the build of its record and the encoding
of that record apart, at 500, 2,000, 5,000 and 10,000 sections nobody placed. It repeats
2,000 sections with one cell in eight placed by players, and then with every cell placed.
The last is an upper bound, since the record keeps who placed each block.

The second saves a world of 2,000 sections by hand, changes one block and autosaves, then
changes one more and autosaves again, five times over. Each row gives how many section files
that autosave wrote, how long the game was held while it took the world's moment, how long until
the save had landed, and each stage. A stage named `save thread: ...` ran beside the game. The test needs `TMPDIR` on a real disk, as above.
