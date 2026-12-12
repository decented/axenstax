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
3. On the web, download a backup and check that the old build can open a separate copy.
   Close **every** tab of the old game before playing the new version. An old tab already
   playing can still write over a record without reading the new version.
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
