# Moving a world into the Millrace build

The 0.6.0 development build uses protocol 121 and save format 90. Builds 0.5.4 and 0.5.5 use
protocol 120 and format 89. Keep the older installation and an untouched backup until the
whole group has tested the move. **An autosave can make the world unreadable in the old game.**
This applies even if nobody has chosen the Aqueduct yet.

## Before opening a copy

1. Let riders come home. Finish any pending handover on matching old builds. Keep the old
   host available until the handover is settled and the new host has saved successfully.
2. In the old build, save and quit. Stop the server. Keep an untouched private copy of the
   full world folder on systems where the folder is accessible. Include the manual save,
   recovery files, player records, Plans and all the sections. Keep the same account and profile.
3. On the web, save in the old game and use **Your worlds → Save everything to a file**
   there if you want a file that the old desktop game can open. Check the download, then
   close every older game tab. The new page offers a second opportunity to export before
   updating. That file opens in **desktop 0.6 or later**. Check that the backup succeeded.
   If a file is missing or the download failed, leave the update for later and keep site data.
   Updating moves the browser database to version 2 without rewriting its worlds. Older tabs
   can no longer read or write them. Do this only once all open changes are saved.
4. A shareable world export leaves private information behind. Do not rely on it to restore
   the original host’s private records. If the only copy is on a phone with no accessible
   private backup, leave that installation alone and try a disposable world on a test device.

## Rehearse the return

Use a **copy**. Write down what is in the bag, other hand, a shared chest and a stopped or
part-built project. Keep one marked Plan and a dug-out section as landmarks.

- Open in 0.6.0, check the landmarks, save, quit and start again. Compare with the old
  inventory. Check for both lost items and unexpected extras.
- Have a matched guest join. Check the visible details at a Hearth, the project and the
  guest’s own bag. A 0.5.5 guest should be refused at version negotiation.
- If an Aqueduct stands, read the Hearth at a different place within reach. Leave the giver
  unoccupied, restart and return. The cue should still be there while the giver is lively.
- Try opening a second copy of the new save in 0.5.5. Expect a newer-version refusal,
  including when only the autosave is newer. Stop there. Never delete a newer file in
  an attempt to open an older one.

For a return to the old build, set the entire newer copy aside, close all new clients and
restore the untouched older copy into its own location. Changes made since the upgrade
stay with the new copy. Never run two hosts for the same world.

The [world format](../spec/02-world-format.md), [network protocol](../spec/04-networking.md)
and [recovery tests](storage-pressure.md) cover the version guards and failure cases.

## Check a real browser backup on desktop

Use a small, disposable, single-player world from 0.5.5. Walk, change the bag, place
a block and save. Keep a local `.axeworld` copy. Build the new taster and serve it
with the matching game site on loopback. Run from the repository root with the
smoke dependencies installed. Set `CHROME_BIN` if using an installed Chrome.

```sh
export AXENSTAX_PREVIOUS_WORLD=/absolute/path/to/valley.axeworld
export AXENSTAX_UPGRADE_PROFILE="$(mktemp -d)/landing.axeprofile"
AXE_SMOKE_BASE=http://127.0.0.1:8094 node tools/smoke/profile-upgrade.mjs \
  "$AXENSTAX_PREVIOUS_WORLD" "$AXENSTAX_UPGRADE_PROFILE"
cd game/engine
cargo test --lib native_world_io::profile_upgrade::reopen_the_browser_backup_from_the_upgrade_prompt -- --exact --ignored --test-threads=1
```

The smoke uses a temporary browser profile, the old storage script and the actual new game.
It tries a backup alongside a deliberately truncated second world, then removes only that
fixture and tries again. It checks the original bytes before and after database approval.
The native test unpacks the downloaded file, imports it and opens the new folder. Check for
one executed test. It compares the character, inventory, other hand, sections, free cells,
card edits and world time. It also checks that the export left the original world secret
behind and the import created a fresh one. The separate worker rehearsal covers the cached page.
