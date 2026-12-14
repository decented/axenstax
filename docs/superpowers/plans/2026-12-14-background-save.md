# Autosave in the background · plan

14 December 2026. Written by reading revision `3c31139f`. Nothing was built or timed for this plan.
Corrected as it was built, after the 0.6 branch was merged in. Corrections are marked *as built*.
Figures marked *est.* are reasoned and must be measured. Others come from
[the performance review](../../reviews/2026-12-13-performance.md).

## Recommendation

Build it, for the client's five-minute autosave only. The game thread copies the world in one tick,
and one worker thread runs today's save transaction on the copy. Every other save stays where it is.
Allow about four days.

Large pauses are more common than the review suggests, for two reasons found while reading:

1. **The first autosave after opening a world or after a manual save rewrites every saved section.**
   An autosave compares sections with `autosave/chunks/`, and a manual save clears that folder. A world
   holding 2,000 saved sections should therefore pause for roughly half a second about five minutes into
   each session, even if the player changed one block.
2. **Every autosave reads and compares every saved section.** That took 60 ms for 2,000. It grows with the
   age of the world, so no cut in disk waits brings it under a tick.

Cheaper changes considered:

| Change | Why it is not enough |
|---|---|
| Link unchanged files from `chunks/` into `autosave/chunks/` | Helps reason 1, to about 100 to 150 ms *est.* The comparison still breaks a tick. |
| Remember which sections changed and skip the comparison | One missed mark loses a player's work silently. The comparison with the disk cannot be wrong. |
| Spread one save over several ticks | Breaks the rule below: the bag and the world would come from different ticks. |
| Wait for a quiet moment | There may not be one. |

## The rule

An item mined during a save is never both in a bag and back in the world after a crash, or in neither.

It holds because of three orders:

1. Sections, `world.dat` (bags and chests), metadata and joiner records are captured in one call on the
   game thread, with no tick between them.
2. The existing undo journal makes that capture land whole or not at all.
3. The next capture starts only after the previous save has finished, so it knows every file that save
   wrote and can record a section mined out since.

## Who saves today, and what each relies on

All paths are under `game/engine/src`.

| Caller | Relies on | Decision |
|---|---|---|
| `game_loop.rs` tick, every 6,000 ticks, through `autosave_live_world` | Only that failure reaches the player and the size figure updates | **Moves** |
| Blueprint capture and Workshop reset, which set `autosave_counter = 6000` | A save soon after | **Moves**. Keep the request if a save is running |
| `pause_save` (Save), including a new world's first save | "Couldn't save" or silence before play resumes | Stays |
| `leave_then`, `close_window`, `exit_app`, Android `onDestroy` | The world is on disk before teardown. A failure keeps the player in it | Stays |
| `works_shelf_native.rs`, leave and take down a drawing | The drawing shows, or goes, only once `save_live_world` returns `Ok`. Failure puts everything back | Stays |
| `gameplay_attachment.rs`, first quest scope | Reads the saved `world.dat` back straight away | Stays |
| `start_scenario`, `start_replay_recording` | The second exports the folder it has just saved | Stays |
| `GameServer::try_save`: dedicated autosave, final save, Keep persist, joined shelf | Returned bytes feed the Keep checkpoint. "Taken" is sent only after `Ok` | Stays |
| Imports, forks and `write_world_snapshot` | Run outside play, or while a world is opening | Stays |
| The browser | Has its own path in `web_save.rs` | Untouched |

These touch the same files without being saves. Each assumes today that no save is half done:

| Reader or writer | What would go wrong during a save |
|---|---|
| `save_world_meta` (Genesis Block, `/gamemode`, pin, difficulty) | Calls `recover`, finds the lock held and returns "world save in progress". The flag is lost. Before the journal appears, the write lands and the save then replaces it with older metadata |
| `load_joiner` (a player joins) | Its `settle` fails the same way and the player is refused |
| `save_fence::raise` (handover freeze) | Waits for one rename, not a whole save. Every later rename is then refused, the rollback too, and the journal is left behind |
| `joiners_published` | Clears **every** departed player's record, including one who left after the copy. A crash is then safe, but the next save leaves that player out |
| `clear_autosave` (Quit without saving) | Could delete the folder under the worker |
| `eligibility::saved_record_keys` (handover check) | Sees `joiners.new/` and refuses for no lasting reason |

## Design

### The copy

`World::save_copy(&self) -> World`, in `world.rs`: a new `World` holding only what a client save writes.

- Every non-empty section from `saved_chunks()`, with its free mask.
- Every emptied section that is `persist` and known on disk, so the save can record it as air.
- Each copied section is marked `persist`. `save_transaction::write` then picks the same files as it
  would from the live world, and **that function does not change**. It needs `Chunk: Clone`.
- `disk_chunks` becomes an `Arc<Mutex<..>>` shared with the copy. The transaction already notes written
  sections at the moment they become live, so the session learns it then, even if the worker fails
  afterwards. `forget_disk_chunks` installs a new `Arc`, so a late note can never reach another world.

### In the tick

`autosave_live_world` does this in one call, in the present order:

1. The existing refusals: frozen or retired world, personal record, quest capture, newer save, metadata.
2. Build and encode `world.dat` once, then the size guard. (A host encodes it twice today.)
3. Settle any earlier joiner stage, then take the joiner rows and a copy of the departures list.
4. Load the metadata and set its work and tick totals.
5. `save_copy()`.
6. Mark the folder busy and start the worker.

Split steps 1, 2 and 4 out of `autosave_world_with` and let that function call them too, so there is one
way to prepare an autosave. It stays as the route for tests and for a world too large to copy.

*As built:* `save::ready_autosave` is that split. The refusals and captures that need the live session had
already moved into `GameState::write_native_save`, which the manual save shares, so they are split out of
there as `live_parts`. `joiner_stage::settle` already takes a closure that hears what it publishes, so it
did not change. The settle of an earlier stage sits inside `ready_autosave`, after the size guard, and the
joiner rows are taken after it.

*As built:* the copy is taken **first**, not last. It is the only step that can say "too large", and by
then nothing else has been done. The order makes no difference to the moment, as no tick runs between
them. `background_save::take` is the whole of steps 1 to 5 after the session's own refusals.

### On the worker

One thread per save, named `world-save`, owning its folder path, the copy, the bytes, the metadata and the rows:

1. `save_transaction::write(.., Target::Autosave, ..)`, with joiner staging as its `before_commit`.
2. `joiner_stage::settle`, collecting what it publishes instead of noting it.
3. Return the result, the byte count and the collected notes. The copy is freed here.

The review proposed publishing joiner files on the game thread. That costs four or five disk waits (about
25 ms *est.*), so the files are published here and only the bookkeeping returns. The busy mark covers both.

The worker gets its path from the game thread. `worlds_root()` is thread-local in tests, and a worker
asking for it would reach the real folder.

### Back on the game thread

`poll_background_save()` runs at the top of `update_and_render_frame`, so it also works while paused. It
passes the notes to `stored_records`, removes a departure only if it still equals the copy taken in step
3 (*as built:* the rows come back from the worker and are compared with each held record, so no second
copy of the departures list is kept), and calls `saved_size(bytes, true)` or `autosave_failed(why)` as now. `lock_unsaved` only changes the
wording of an error, so leave it set.

`finish_background_save()` is the same with a join first. *As built:* `poll` is `finish` once the thread
is over, so there is one way to settle a save.

### Waiting for a save in progress

- **Explicit:** `finish_background_save()` runs first in `save_live_world`, `leave_then`,
  `prepare_local_gameplay` and the start of a handover. *As built:* also before each handover pump
  (`poll_handover`), because the handover can freeze on any of them and its checks before that read
  `joiners.new/`, and in `begin_load`, before the last world's session lock is let go. The field sits
  above that lock in `GameState`, so dropping the game waits for the save first. `save_live_world`
  now sorts its failures by what the disk holds (`SaveFailure`), so it joins a failed autosave without
  showing it: the manual save's own answer is the one the player needs.
- **Backstop:** a small list of busy folders with a condition variable (*as built:* its own file,
  `save_busy.rs`, as `save_transaction.rs` is already long). `recover`, `write`, `read_world_meta` and
  `save_fence::raise` wait on it. A thread-local flag exempts the worker. The mark is set before the thread starts and cleared by a drop
  guard, including on panic or if the thread cannot start.

*As built:* `generic_copy_guard` waits as well, for fork and export. It would otherwise
have refused a world with joiner records staged.

The backstop covers every row in the second table without a list of call sites to keep up to date. The
worker never waits for the game thread, so the two cannot deadlock. `raise` must wait **before** it takes
the fence lock.

The cost is that opening the pause menu, joining, or finding the first Satori during a large save can
still wait for it, for no longer than today's pause.

## Failure and shutdown

| Event | Result |
|---|---|
| A write, sync or rename fails | The worker rolls back as now. The toast comes at the next frame. The autosave guard is set |
| The final folder sync fails after the commit | Reported as a failure. The written sections are known, departures are kept |
| The worker panics | The join fails, reported as a failed autosave. The next save or open rolls back the journal |
| The thread cannot start, or the copy is over the bound | Not started: report it. Over the bound: save on the game thread as now |
| Autosave due while one runs | Keep the counter at 6,000 and try each tick. No second copy is made |
| Save, or Save & Quit | Wait for the worker, then save as now. A failed background save does not block it |
| Quit without saving | Wait, then apply today's rule for keeping or clearing the autosave |
| Handover freeze | Wait, then raise the fence. The capture sees the finished save |
| `GameState` dropped | The handle's `Drop` joins the worker |
| Process killed or power lost | The previous complete save opens, or the new one if it had committed |

Save & Quit can take up to twice as long if an autosave has just begun.

## Cost on the game thread

A `Chunk` is about 12.8 KB in memory (8 KB blocks, 4 KB light, 0.5 KB placed bits).

| Saved sections | Copied | Time *est.* |
|---:|---:|---:|
| 500 | 6 MB | 2 to 4 ms |
| 2,000 | 26 MB | 8 to 15 ms |
| 5,000 | 64 MB | 20 to 40 ms |
| 10,000 | 128 MB | 45 to 75 ms |

The estimate adds a cold memory copy to first use of the new pages. Building and encoding `world.dat` was
under 1 ms in the Millrace route, but that world is small.

**Who placed each block is the bigger risk** (found while writing step 1). `Authorship::to_saved` copies and
sorts every placed cell on each autosave, and a host does it twice. A section players filled completely adds
16 KB to `world.dat` and perhaps 0.1 to 0.2 ms *est.*, so 2,000 such sections could hold the game for 0.2 to
0.4 s before any file is written. Moving the encode to the worker would not help. The live table cannot
simply be copied instead: at about 40 KB for a full section it is three times the size of the section. If
step 1 confirms this, share the per-section tables (`Arc`, cloned on change) and sort them on the worker.
*As built:* step 1 measured 24 to 36 ms for 2,000 sections with one cell in eight placed, nearly all of it
the sort. The table now keeps each section's cells in order (`authorship::Cells`), so there is nothing to
sort, and the record stays on the game thread with the size guard where it was.

**Budget:** the whole call within 25 ms at 2,000 sections, leaving half the tick. If it misses, store
sections as `Arc<Chunk>` inside `world.rs` and clone on write. The map is private to that file, with about
twenty places that change it. The copy would then take under 1 ms at any size. It also adds a check to
every block and light write, so do it only if the measurement asks for it.
*As built:* the measurement asked for it. Copying 2,000 sections took 10 to 16 ms, so `World` now holds
its sections behind an `Arc` and the copy shares them.

**Memory** (as planned; since the sections are shared the bound is 32,768): one copy at a time, at most 8,192 sections (about 105 MB, plus unused map space). A larger
world saves on the game thread as now. The worker also holds `world.dat` (at most 64 MiB) and the rows.

## Tests

"Today" is what the test would do against the present code.

| # | Test | Today |
|---|---|---|
| 1 | `save_copy` writes the same files, byte for byte, as the live world: live, evicted, emptied, free-cell and pristine columns | Cannot compile |
| 2 | An autosave makes no disk wait on the game thread (`count_syncs`) | **Fails** |
| 3 | `save_world_meta` during another thread's save waits, and both changes survive | **Fails**: "world save in progress" |
| 4 | `load_joiner` during a save waits and admits the player | **Fails**: refused |
| 5 | `save_fence::raise` during a save waits. No journal is left | **Fails**: recovery pending |
| 6 | A player who leaves after the rows are taken is still held after they are published, and is in the next save | **Fails**: cleared |
| 7 | Build in a new section, hold the save, mine it out, let it commit, save again, reopen: one item, in the bag | Passes, as nothing overlaps. Guards order 3 |
| 8 | As 7, with the final folder sync failing | Passes for one thread. Extend `final_sync_failure_then_mining_and_retry_cannot_duplicate_a_paid_plank` |
| 9 | As 7, with a joined player mining and a chest transfer during the save | Passes. Guards bag, chest and world together |
| 10 | The process-loss rehearsal's seven autosave stops on the worker while the world keeps changing. Two fresh opens each give one whole generation | Passes on one thread |
| 11 | A stop between the commit and the joiner publish, then reopen | Passes. Repeat on the worker |
| 12 | Save, Save & Quit, Quit without saving and window close, each during a held save | Cannot overlap |
| 13 | A blueprint captured during a save is in the save that follows | Cannot overlap |
| 14 | Worker panic, thread refused and world over the bound: one message, next save works | Cannot compile |
| 15 | A shelf drawing left during a held save shows only after its own save, and a failure withdraws it | Cannot overlap |

Test hooks (`CUT`, `PROCESS_LOSS`, refused links, sync faults, timings) are thread-local. Add one test-only
closure that runs first on the worker to arm them, and one way to hold a save at a `Cut`.

*As built:* `background_save::tests::first_on_the_save_thread` is that closure. The hold is the one
`save_fence` already had, which stops a save at its first change to the folder. Play runs on from there,
so every cut needs no hold of its own. Test 10 is in two parts: every cut, every file sync and each
folder sync in `background_save_tests.rs`, and real process loss in the rehearsal's automatic run.

The source guard in `test_integration/save_guard.rs` must learn the new preparation function: the size
check before settling, the settle before the thread starts. Keep its existing lines. About nine tests set
`autosave_counter = 5999` or call `autosave_live_world` and then read the disk. Each needs
`finish_background_save()` first. Most need a GPU and are ignored by default, so list and run them.

## Left out

- Keep saves. The checkpoint and the joined shelf both need the result in the same call. *As built:* the
  dedicated server's periodic save was left out too, and added the same night, because nothing in its loop
  needs the result (`GameServer::save_in_background`). Its other saves finish one under way first.
- Manual saves and quitting. The player is waiting for the answer.
- Change tracking, a save queue, a permanent worker, a progress display, and linking from the manual save.
- Any change to the save format, protocol, journal, order of syncs or browser save.

## Build steps

Each step passes its own tests and can be reviewed alone. Steps 1 to 4 change nothing a player sees.

| Step | Work | Size | Time |
|---|---|---:|---:|
| 1. Measure the copy | `Chunk: Clone`, shared `disk_chunks`, `save_copy`, test 1. Time copy, record build and encode at 500, 2,000, 5,000 and 10,000 sections, and with placed blocks. Confirm `World` can move to a thread | 80 lines + 150 test | ½ day |
| 2. Make others wait | The busy list and its four waits. Tests 3 to 5, using a plain test thread | 60 + 150 | ½ day |
| 3. Departures | Take and release exactly the captured rows. Test 6 | 50 + 80 | ½ day |
| 4. One preparation | Split `autosave_world_with`, let `settle` hand back its notes, update the source guard. Behaviour unchanged | 80 + 40 | ½ day |
| 5. The worker | `background_save.rs`, poll, finish, the four explicit callers, fallback. Tests 2, 7 to 9, 12 to 15 | 220 + 400 | 1 day |
| 6. Crash rehearsal | Tests 10 and 11, with play continuing | 150 test | ½ day |
| 7. Measure and write up | See below. Update Spec 02 §§8.1, 8.2.1 and 8.4, and Spec 04 "The late-save fence", which states there is no save worker | docs | ½ day |

**Stop after step 1** if the record build and encode alone exceed 25 ms at one placed cell in eight. Moving
that work to the worker is then the first job, and the size guard would run there before the settle.

*As built:* steps 2 to 7 were written before that timing could be run. If it misses, only
`save::ready_autosave` and `background_save::take` change: `take` would hand the thread what the record is
built from, and the thread would build, encode, check and settle before it writes. The waiting, the
bookkeeping, the copy, the transaction and their tests stay as they are. One thing to keep: a host's
joiner rows are checked against the stored records, so an earlier stage must be settled before they are
taken, and the size guard must come before that. If `joiners.new/` is there (an earlier save failed
partway), use the route for a world too large to copy that once.

## Measure before release

1. `the_first_autosave_after_a_manual_save`, which reports the game's wait and the whole save apart, and
   `a_save_after_a_large_build` for the saves that stay on the game thread.
2. The Millrace route, three runs, including frame times **while** the worker runs. Its syncs and up to 64
   waiting threads share the disk and cores with the game. Reading cannot show the effect.
3. The first autosave after opening a world with at least 2,000 saved sections.
4. A lending host with ten guests, for the cost of taking their rows in the tick.
5. Peak memory, and the copy on the slowest supported Android phone.
6. One Windows run. Renames and folder syncs behave differently there.
