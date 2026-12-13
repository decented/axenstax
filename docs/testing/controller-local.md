# Desktop controller check

Use a disposable local profile without sign-in. Begin with two supported
controllers. Leave the keyboard and mouse alone until the last step.
Repeat the Create steps in a short window where world choices wrap.

1. Unplug the first controller at Home. On the remaining pad, press a
   direction and **A** to open Create. Check **Create & Play** has the gold
   outline. Back out with **B** and check the list is still empty.
2. Open Create again. Press **Down** for Survival, **Down** for Normal,
   then **Left** to wrap to **Millrace Crossing**. The gold outline and
   whole label should be visible. Press **A** to select it. Check the fixed
   seed message. Press **Up** twice, then a separate **A** to start with
   an automatic name. Check the view opens above the cart and broken span.
3. Scroll Controls with the D-pad. Hold both triggers, close with **A**
   and look down at the first grassy step on the left. Check there is one
   player, no jump, no inventory and no digging. Release both triggers.
   Hold RT to dig a single block. Open inventory with **B**, move the
   slot cursor, take and replace the stack and close. The right stick should
   leave the view still in inventory. Place the block with LT beside the hole.
4. **Start** should highlight **Resume**. Check **A** resumes without a
   jump. Reopen Controls and try **B** to close it. In Settings, **B**
   should go back to Pause. Back out of the quit confirmation and check
   that leaving Pause with **B** does not open inventory.
5. From **Resume**, go down twice. Verify **Save and Quit** is highlighted,
   then press **A**. Check one D-pad direction on Home highlights **Play**.
   Reopen the world with **A**. Look for the changed step and empty hand.
   Try RT and LT immediately, before opening a panel or using the mouse.
6. Connect a second pad. If available, use a different device to get a
   fresh hardware index. Press **A** on it while the first player backs
   out of Pause. Check it takes a fresh press in play to join. Each stick
   should move only its own player or view, even with the other bag open.
   Unplug a pad while turning. Check the game stays paused if the other
   player presses Start at the same instant. Reconnect and resume. Check
   for a drifting view or stuck trigger. Repeat after switching windows.
7. In a separate Creative world check short jumps and flight with two
   deliberate taps. Finally open Create by mouse, type a name with the pad
   connected and cancel.

The ordinary library filter `controller_` includes virtual input and egui
focus checks. The ignored `game_harness_controller_` cases need a GPU
adapter holding the block atlas. Run them serially. The specific filter
`game_harness_controller_millrace_dig_place_save_quit_resume_and_join`
uses a temporary world. It replaces the mined block in its original cell,
checks the saved player-placed bit, and reopens through Home in the same
session. Other cases cover the panels, Steps and stick movement over ten
ticks at 30, 60 and 120 simulated frames per second. Physical mapping,
latency, reconnect behaviour of a particular driver and real frame rates
still need a device check.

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


## Containers and the Site Board

At the Millrace bothy, aim at the chest and open it with **LT**. Move
the outlined slot with the **D-pad**. Press **A** to transfer that stack
to the other container. Scroll down into the bag and move a stack back.
Check the selected slot scrolls into view before confirming. Press **B**
to close. No item should drop when moving the selection.

On a chest showing Stop Auto, left and right still choose the job.
Up or down switches to the item grid. **Y** returns to the job picker.
Try both paths and confirm once on a visible selection.

Open a Site Board with **LT**. Scroll with the right stick or the
**D-pad**. If there is an open bridge job, press **X** to compare the
two crossings, left or right to choose, and **LB/RB** to change length.
Try both with the original job still open. Press **Y**, choose a
visible job with the D-pad and tick it with **A**. On a read-only board,
repeat the presses and confirm the job stays as it was. Press **B** to close. In
split-screen, try both panels while the other player plays. The other
seat should keep its own controls and drawing choices.
