# Tier 3 S6a playtest: taking a copy of a Plan

**This build is not released yet.** S6a was checked by automated tests, including runs of the real game window with one and two players on one computer. It has **not been tried on a device or in a browser** by a person. Treat anything odd as a finding, not a mistake of yours.

What it is: the world now keeps a copy of the Plan behind every finished **Architect Plaque**, and you can take a copy from the plaque's window. Joined players cannot yet (that is the next slice). The licence is gone from every screen.

You will need **4 Blueprint Paper**, a Drafting Stamp and something small to build (a 3 x 3 x 3 shed is plenty). Use a Survival world for most of this. Use the Hamlet fixture from the S1 to S4 sheet (Food, Wood and Stone Plentiful) for the "Free here" checks, and a Creative world for the last one.

## Make a plaque

- Capture your small build with the Drafting Stamp. In the capture dialog expect a **name box and nothing about a licence**. The first time you capture, nothing about licences should appear before it either.
- Name it something odd, like "Zebra Hut". Develop it (about 90 seconds in sun in Survival), hold it and right-click: the line under the name should read "Footprint 3×3×3 • N blocks" (your sizes) with **no licence words**.
- Place it and build it automatically. When it finishes, a plaque appears at the centre.

## Take a copy

- Stand about 3 blocks from the plaque and **right-click it**. Expect a window titled "Architect's Plaque", "Derivation chain:", your Plan's lineage, a **Take a copy** button and, under it, **"Costs 1 Blueprint Paper"**.
- Press the button once. Expect: **one paper gone**, one new Plan in your bag, and the window still open. Hold the new Plan: its name should be **two ordinary words** (for example "Long Hollow"), **not "Zebra Hut"**. Open it: no author, no licence.
- Build from the copy somewhere else. It should build exactly like the original. Open the new plaque: the build count should have gone up for the same design ("Built 2 times in this world.").
- Take your paper down to none and press again. Expect the button greyed and the line **"You need Blueprint Paper"**.
- Give yourself paper, fill every slot of your bag, and look again. Expect the greyed button and **"Make room for the Plan first"**. Do it again with your **only paper being one single sheet in a completely full bag**: it should still say there is no room, and keep the sheet.
- Press **Close**. The pointer should go back to the game. Press Esc with the window open: same.

## Free here

- In the Hamlet fixture, open a plaque inside the place. Expect **"Free here"**, and pressing the button takes **no paper**. Outside the place's edge the line should go back to "Costs 1 Blueprint Paper".
- Where Stone is Plentiful but Wood is not, expect it to **cost 1**.
- In a Creative world expect **"Free here"** and no paper taken, at any pace.

## Plaques that give nothing

- Creative: put down a **Mason's Mark** (the item a broken plaque drops) by hand and right-click it. Expect a window that says **"This Plan was not kept here."** with Close and no button. Close should give the pointer back.
- Break a plaque, then put a Mason's Mark where it stood. It should offer no Plan either.
- Right-click a plaque on a **village building**. Expect a copy, which **keeps the name the game gave the building** (not two random words) and shows no author.

## Old worlds

- Open a world saved **before** this build with a village in it. A village building's plaque should give a copy. A plaque you built yourself before the update should say "This Plan was not kept here.", **unless** it was an unchanged Plan that came with the game (like the Starter Hut), which should give a copy. Save, reload, and check nothing changes.

## Save and reload

- Take a copy, save, quit to the title and open the world again. Take a **second** copy from the same plaque: it should work, with one more paper gone. (A Plan in your bag is saved whole, so only a fresh copy proves the world kept it.)

## In the browser (one step)

- In the browser, build a design you **captured yourself** (not one that came with the game). Take a copy. **Wait until the game has saved the world** (use the game's own save and see it complete: closing or reloading the tab does not save). Reload the page and open the world. Check **the first copy and the paper left are as they were**. Only then take a **second** copy from the same plaque, and build from it.
- If a second player joins in the browser with a controller, given paper, room and the same plaque in reach: expect **no button** and the line **"The first player takes copies in the browser."**. Pressing A on their controller should change nothing.

## Two players on one computer

- With two controllers, open a plaque for the second player. Expect "Press A" under their button. The first player's A and B should do **nothing** to it, and **the mouse should not press the second player's button**. Their A takes one copy and takes paper from them alone. Their B closes the window and crafting should not open.
- Hold A for a few seconds: exactly one copy.

## Playing with a friend

- On a joined game, right-click a plaque. Expect a **small window**: "This plaque's history is kept on its host." and "Copies are taken on the host's own screen for now." and Close. A, or a click where a button would be, does nothing.
- The host, with a friend joined, should still get the full window with its button.

## Not checked yet

- A device. On a phone or tablet check the window and its button fit and respond.
- A Master in a Vendor Block: try putting a **copy** in a Vendor Block set to Master and see what happens. It should not list as a Master. The game's own check refuses it, but the real deposit has not been driven.
- With a capture dialog open on a Plan that matches a Master of yours, swap a plaque copy into that slot before pressing Confirm: the "derived from" box should disappear.
- A real world close to the 12 MiB limit.

## Known limits (don't report these)

- A joined player cannot take a copy yet.
- Builds finished before this update have no Plan to copy (apart from village buildings and an unchanged Plan that came with the game).
- A copy's name is two words, not the one its maker typed, and two designs can draw the same two words. A village building's copy keeps its own name.
- A copy is never a Master, so it cannot be the parent of a Save As.
- A world keeps about 12 MiB of different designs. A new design that would pass that cannot start, and says "This world is keeping as many different designs as it can. Room comes back when a design has no plaque and no build left."
- A design whose history is over 1 MiB cannot be built: "This design's history is too long to keep, so it cannot be built."
- In the browser only the first player takes copies. A Spectator sees the lineage and no button. Only A and B work on a controller.
- After a crash in the middle of a save, a replaced plaque can give the older Plan until it is rebuilt.
- In a world hosted with `--no-lend` no copy is taken ("Copies are not taken while hosting with --no-lend."), and a build the host makes there can lose its plaque.
- A world file over 64 MiB will not reopen on a dedicated server or a host.

## Questions for the tester

- Could you tell what to do from the plaque's window alone?
- Was one Blueprint Paper the right cost, or too much or too little?
- Did the two-word name feel fine for a copy, or would you rather it kept the maker's name?
- Did "Free here" make sense, and did you notice when it applied?
- When the game said no, was the reason clear?
