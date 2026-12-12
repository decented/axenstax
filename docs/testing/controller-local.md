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
checks. The ignored `game_harness_controller_` cases need the block atlas
on a real GPU. One drives Home through world entry and Pause. Another checks
Steps ownership and paging. The third supplies 30, 60 and 120 frame timestamps per second over half-second
walks, checking ten real simulation ticks and each seat's pitch, yaw and
travel. These are deterministic input checks. They do not measure how many
frames the device can render or the latency of a physical stick.

## Large guide text

1. At 1080p and in a short desktop window, open **Pause → Settings** and
   tick **Large guide text**. Check **Back** stays visible. In **Controls**,
   read the last Survival field guide line and scroll back to the first.
2. Start a Trial. Read its opening Steps for at least 15 seconds. Check the
   words stay put, the clock continues and the map does not cover the text.
   Open and close inventory. Use D-pad right to advance and wrap, including a
   held press. D-pad left closes and opens on page one. Check the second pad
   cannot advance it. Try each seat in split-screen and check the boundary.
3. Bind Page Down to Help. Check it now opens and closes Steps and **F2**
   advances one page per press. Restore the binding. Check the wheel still
   changes slots in play. Start another world with the preference on.
4. On a cut-out phone and a 4:3 tablet, scroll Steps to the last hint and
   back. Try both orientations and the left-handed layout. Check **Hide**,
   **Got it**, **Rig Studio** in Bouncer and **Paint** in Fresh Coat remain
   reachable. Dragging the text must leave the editor closed and camera still.
