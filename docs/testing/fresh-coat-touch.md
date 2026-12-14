# Fresh Coat on touch

Use a local profile with **Fresh Coat** unlocked. Pin updates the worn skin,
so use a spare skin for this check. Try a short landscape phone (765 × 344
usable points), a Pixel 8, a 4:3 tablet and a portrait phone. Disconnect the
keyboard and controller. Check both a clean start and a rotation while editing.

1. In Trials, open **Fresh Coat**. Read the Steps tip and tap **Hide**.
   The mannequin should be straight ahead. Select the Bellows and tap
   **Pump** briefly. The mannequin should shrink again. No **Paint** action
   should be available yet.
2. Aim at the mannequin and hold **Pump** for about a second. When it stays
   large, the hint should say to tap an empty slot. Switch to an empty slot.
   The hint should disappear. **Paint** and **Dab** should replace Place and
   Break. Inventory and the ninth hotbar slot must still work.
3. Tap **Paint**. Check that the movement controls disappear. Swipe up to
   **Limbs apart** and **Slim arms**, then down to the named colours. Try
   the RGB sliders. Check **Pin**, **Close**, **Undo** and **Redo** remain
   reachable when scrolled and after rotation. No touches in the panel
   should move the camera, paint the skin or finish the Trial.
4. Choose a contrasting dye and **Close**. Aim at the body. Tap **Dab**,
   then hold it and drag elsewhere with another finger. Check Undo and Redo
   each return to the body and affect a single stroke. Aim past a limb and
   tap Dab. Nothing behind the mannequin should break.
5. Reopen **Paint**. Choose **Pin**. The result card should appear once.
   Return to the lobby, reopen the game and check the saved look. In a
   second run, select the Bellows and use Sneak with Pump on the mannequin
   to discard a draft. The last pinned look should remain.
6. In ordinary play check Place, Break and the Plan controls. On desktop
   check the same Workshop with right mouse, a non-Bellows slot, Tab,
   left mouse and Pin. Joining someone else's game should add no local
   editing shortcut.

## Automated checks

The engine's **fresh_coat** tests cover real touch targets, the charge hold,
short taps, suspension, and phone and tablet panels using egui finger events.
The ignored **game_harness_touch_fresh_coat** check needs an adapter that
holds the block atlas. It uses an isolated Workshop and test profile. The
desktop harness drives TouchInput directly and advances the Workshop clock
explicitly. It checks an interrupted charge, the locked edit, a real hit,
the Pin event, the result card and the wardrobe blob. Device checks above
cover platform event delivery and rendering.
