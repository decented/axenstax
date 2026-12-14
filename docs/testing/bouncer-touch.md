# Bouncer on a phone or tablet

Use a disposable local profile with Bouncer unlocked through **Skybox Studio**.
Stay offline and disconnect the keyboard. Try both a short landscape
phone with a cut-out and a 4:3 tablet. Check portrait if rotation is
available. Use the normal screen scale and leave system gestures enabled.

1. Open **Trials → Bouncer**. Check that the introduction mentions the
   hotbar and **Steps → Rig Studio**. Play. Select a block in the hotbar.
2. In Steps, drag the instructions across the **Rig Studio** button, then
   drag back. Check that the editor stays closed and the camera stays put.
   Hide Steps, pause and resume. Open Steps again.
3. Tap **Rig Studio** once. Check the screen edges, cut-out and gesture bar.
   Close and Spawn should stay in sight while you scroll down to the
   skeletons. Dragging across Spawn must leave the editor open.
4. Choose a different skeleton, then **Biped**. Spawn should be disabled.
   Tap **Head**, then **Bounce**. Close the editor and select a different
   block. Reopen from Steps and add **Body**. Check the two block names.
5. Use Android Back to leave the editor. Reopen it and tap **Spawn**.
   Expect a single animated creature and the usual completion card. Check
   the creature's bounce and that **Try again** restores the shortcut.
6. In another Trial and in ordinary play, check that no Rig Studio shortcut
   appears. On desktop, check **Y**, the three motions, a held block,
   **Spawn** and **Esc** with the original mouse and keyboard controls.

The automated touch tests exercise the painted controls with finger
events. The ignored GPU test
`game_harness_bouncer_steps_and_keyboard_share_the_rig_studio` also
checks the placed rig and Trial event. Device checks cover the actual
touch routing, physical reach, safe area, animation and system Back.
