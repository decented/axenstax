# Tier 3 S5 playtest: the Bloomery and the Village

**This build is not released yet.** S5 was checked by automated tests, including runs of the real game window and of joined games on one computer. It has **not been tried on a device** by a person. Treat anything odd as a finding, not a mistake of yours.

Use a Survival world made at **Sprint** pace. Use the Hamlet fixture from the S1 to S4 sheet (Food, Wood and Stone Plentiful) for the Iron checks, and a fresh world for the first two sections. Sprint's base turn is 12 minutes. A day in the world is 20 minutes.

## Make a Bloomery

**Recipe**

| Left | Middle | Right |
|---|---|---|
| Cobblestone | Cobblestone | Cobblestone |
| Copper ingot | Furnace | Copper ingot |
| Cobblestone | Cobblestone | Cobblestone |

- That is **6 cobblestone, 2 copper ingots and 1 furnace**. Try plain stone in place of the cobblestone: nothing should be made. Check the recipe book has a card for it under Stations.
- Mine it with a pickaxe. It should take about as long as a Stone Mill and drop itself.

## Set it up

- Put an ordinary **chest directly above** the Bloomery, of any size. Put a **chest directly below** it. A Commons Shelf below works too. A Commons Shelf above does not: it must never give fuel.
- Give it power (a Water Wheel, Windmill, Hand Crank or Steam Generator on a cable).
- Put a **Stone Mill within 16 blocks**: one that is 16 blocks away along a single line should feed it, and one that is 12 blocks away along two lines (about 17 straight) should not. The mill does **not** need to be running.
- Hover over the Bloomery. Expect: "Fuel goes in the chest above. Ingots come out below. Needs a Stone Mill within 16 blocks." On your own game the first line also says "Bloomery — powered" or "Bloomery — unpowered". On a joined game it only says "Bloomery".
- Right-click it with coal, then with a chest in your hand. It should not take the coal. The chest should be placed against it like on any block.

## Fuel and waiting

- Put **20 leaves** in the top chest. After **20 seconds** (400 ticks) expect **one iron ingot** in the bottom chest, and the leaves gone.
- **Ten planks** should make **6** ingots, about two minutes. **One coal** should make **12**, about four minutes. Fuel goes in the chest, never in the Bloomery.
- Fill the bottom chest completely. Expect the Bloomery to stop and keep its fuel. Make room and it carries on.
- Switch the power off. Expect it to hold, with no fuel used, and to carry on when the power returns. Break the Stone Mill. Expect the same.
- Put a Sawmill on the top chest. It should fill it with planks, and the Bloomery should burn them.
- Break a burning Bloomery. Expect no items to spill from it. At most the one unit that was burning is lost.

## What it gives the place

- Each working Bloomery adds **3** to Iron, and **three** count at most. A Bloomery counts as working for **one world day** after its last ingot. The place is counted about **once a minute**, and again at once when you place or break one.
- At Sprint a Hamlet in the tests needed an Iron of **4**, so **two** Bloomeries were enough. At Steady it needed **8**, so **three**. Both were played Hamlets. At **Saga** the need can be above 9, so Iron may not turn at all until the world has been lived in for a while: that is expected.
- Run two Bloomeries, then three, and read the Hearth after each count. Expect Iron to go Short, then Turning in words, then **Plentiful**, which should take about **24 minutes** at Sprint if the capacity only just meets the need, and about half that with more.
- When Food, Wood, Stone and Iron are all Plentiful, expect the stage to say **Village**. Walk out of the place and back in: the edge toast should read "Entering Village".
- **It unlocks:** in a living Village, **iron blocks, iron bars and track** are free to place. Hold one, place two inside the edge and check the stack stays the same. Place one outside the edge and check one is taken. Break a free one and check it drops nothing.

## The Site Board shows what the place is short of

- Place a Site Board inside a place and open it. Above the jobs expect one row for each thing the place is short of (up to **three**), each with an empty box. The Hearth lists the same things.
- You should not be able to tick, untick or remove these rows. The jobs below should still work, each at its own row, and the eight-job limit should be unchanged.
- Meet one of the asks (the Hearth's words say how: for example a Commons Stone for "Open ground"). At the next count the row should be **ticked** and stay ticked until the count after that. Leave the board open while it happens.
- Save and reload. The ticked rows should be gone, and the empty ones should still show.
- A board in a village that has no Hearth yet should show the asks too.
- In split-screen, with the board open in the smallest seat, Done should still be reachable, and the rows and the Add a job list should scroll.
- On a joined game in the stricter inventory mode, expect the board to be **read-only**: the controls are greyed, there is no help line under the title (not "Pick the jobs your crew is on", nor "Anyone can tick one off"), "Take a job off to add another" is not shown on a full board, and the session stays connected.

## Not checked yet

- A device. On a phone or tablet check the hover line, the Bloomery's chest windows and the Site Board's rows fit and respond.
- Two real computers, one filling the top chest while the other watches the ingots arrive.
- Split-screen with the Site Board open in two seats.

## Known limits (not bugs for this build)

- The Bloomery looks the same whether it is burning or not.
- A Bloomery set under someone else's chest burns that chest's fuel.
- On a joined game in the stricter inventory mode, moving items in the top chest at the very moment the Bloomery takes some can disconnect you. The move does not happen. Rejoining returns your bag as it was.
- In a world hosted with `--no-lend`, a joiner's fuel can disappear without burning, an ingot they took can reappear, and a joiner sees no ask rows in a place the host founded that session.
- The ticks on met asks last for the session only.

## Questions for the tester

- Could you tell what to do from the hover line alone?
- Was it clear the fuel goes in the chest and not the Bloomery?
- Did 20 seconds an ingot feel right, or too slow or fast?
- Did the rows on the Site Board make the next job clearer, or get in the way of the jobs?
- When the place became a Village, was it obvious what had changed?
