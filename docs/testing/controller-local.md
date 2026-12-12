# Desktop controller check

Use a disposable local profile, no sign-in and a supported controller. Connect
a second pad for the couch check. Start with the first pad connected. Leave
the keyboard and mouse alone until the last step.

1. From an empty Home, use one D-pad direction and **A** to open Create.
   Check **Create & Play** has the gold outline. Use **B** to back out and
   check the list is still empty. Repeat and choose the automatic name.
2. Scroll the first-spawn Controls card with the D-pad. Close with **A**.
   Check there is one player, both triggers work, and closing the card
   neither jumps nor opens inventory. Open inventory with **B**, move the
   slot cursor, take and replace a stack and close. The right stick should
   leave the view still while the panel is open.
3. **Start** should highlight **Resume**. Check **A** resumes without a
   jump. Reopen Controls and try **B** to close it. In Settings, **B**
   should go back to Pause. Back out of the quit confirmation and check
   that leaving Pause with **B** does not open inventory.
4. Use **A** on the second pad to join. Check each stick moves only its
   own player or view. Turn one player while the other's inventory is open.
   Try a short jump between frames, then check Creative flight with two
   deliberate taps. Unplug a pad while turning. On reconnect and resume,
   check for a drifting view or stuck trigger. Repeat after switching windows.
5. Save and quit. Check that one D-pad direction on Home highlights
   **Play**. For comparison, use mouse and keyboard to open Create and
   type a world name with the pad connected. Cancel the draft.

The library tests matching `controller_` include ordinary input and egui
checks. The ignored `game_harness_controller_` pair needs the block atlas
on a real GPU. One case drives Home through world entry and Pause. The
other supplies 30, 60 and 120 frame timestamps per second over half-second
walks, checking ten real simulation ticks and each seat's pitch, yaw and
travel. These are deterministic input checks. They do not measure how many
frames the device can render or the latency of a physical stick.
