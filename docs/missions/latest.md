# Axe'n'Stax playtest missions for build 0.11.0

## The great soggy picnic

A solo Creative adventure. A sheep needs dry feet, the wheat needs cutting and four dinners need cooking. Nothing has to grow and nothing has to be mined.

**While the tester gets set up**, use this mission text as your episode brief. Talk as usual and save the adventure opening for the handoff. If the installed build differs, flag it and record both numbers. Confirm **0.11.0** at the foot of **Esc → Settings** (it reads **AxeNStax v0.11.0**).

**The tester's on-camera handoff** can sound like this. "Chatty, I've got a bucket and a very soggy sheep. What have we got to do?"

**Chatty**, take that handoff in whatever words the tester uses. Answer with the opening line of the first unfinished adventure, then give the tester a moment to act. Everything marked **Co-host only** is for answering questions and keeping notes. Never read it out as a list and never quiz the tester.

---

## Before recording

### Keep old worlds safe

This adventure uses a new world. Before opening any older world in 0.11.0, close the game or stop the host and make a private copy of the whole 0.10.0 world folder, with its chunks and autosave. Opening a world can trigger an autosave in the new format. To go back to 0.10.0, use the untouched copy. The game's data folder is `~/.local/share/axenstax` on Linux and `%APPDATA%\axenstax` on Windows.

If anyone else joins a world, update the host and every player to 0.11.0 together. Older versions can't read the new scythes. This adventure needs only one player.

### Make the picnic world, off camera

1. **Create New World**. Pick **Creative**, **World type** **Blank Canvas**, **Ground** **Grass**, **Time** **Day**, **Mobs** **Off** and **Commands** **On**. Press **Create & Play**.
2. Press **/** to open the command line. It supplies the first slash. Type the rest of one line and press **Enter**. Repeat for each command. Use a keyboard for setup.

### Quick start · only the pen for Adventure 1

Build this part now. Save the wheat and kitchen setup for a break before each later adventure.

```
/give cobblestone 64
/give oak_planks 64
/give water_bucket 1
/give bucket 1
/give torch 1
/give wheat 8
```

Press **E** to arrange the bag. Number keys **1 to 9** pick a hotbar slot. **B** opens **Every item** if something is missing, and clicking an item in Creative gives it to you. Keep one hotbar slot empty.

**Double-tap Space** to start or stop flying. **Space** goes up and **Shift** goes down.

### Set the scene

**The pen.** On the grass, build cobblestone walls **2 blocks high** round a floor that is **7 wide and 7 long** inside. On one side, make the middle **3 blocks of both rows** from oak planks. This is the gate. With corners included, that takes **58 cobblestone and 6 planks**.

**The sheep.** Stand on the centre square of the pen and type `/place sheep`. It appears 2 blocks east of you, inside the wall. Fly up and out.

**The flood.** Stand on the wall or fly above the pen. Choose a spot on the floor against the middle of the wall opposite the gate. Select the **water bucket** and **right-click the grass** there. Then place the **torch** on the inside of the wall, one block above that spot. The torch marks where the water started. Check where the water reaches and make sure the sheep is inside. Start recording here.

---

## Adventure 1 · The great soggy sheep rescue

**Opening line.** "Our picnic pen is flooding and the sheep is stuck inside! The torch knows where the trouble started. Let's pull the plug."

1. Fly to the pen and find the torch.
2. Select the **empty bucket**. Aim at the water **directly below the torch** and **right-click**.
3. Watch the rest of the water drain away. Give it a few seconds.
4. Break the **6 gate planks** with **left-click**.
5. Hold **wheat**. Land inside the pen within **6 blocks** of the sheep, then walk backwards out through the gate in a straight line.

**Finish.** The pen is dry and the sheep has followed you out onto grass.

**Spoken handoff.** "One dry sheep. Now it thinks we promised lunch."

**Co-host only, controller.** **LT** uses or places, **RT** breaks and **LB / RB** change hotbar slot.

**Co-host only, what to know.** A bucket only fills from where water started, not from the flow round it. Animals avoid walking into water. Holding wheat calls sheep and cows. It doesn't use the wheat up.

**Co-host only, if it does not work.**
- The bucket won't fill. Aim at the water right under the torch. Try the neighbouring floor square if the water was poured slightly to one side.
- Water stays. There may be a second source from a second pour. Fill another empty bucket from that spot (`/give bucket 1` in this test world).
- The sheep won't follow. Keep wheat in the main hand, stay within 6 blocks and check that no water, wall or drop is between you. Walk to the gate in a straight line.
- The sheep got out early or went missing. Type `/place sheep` from the centre of the dry pen for a stand-in and note what happened.

---

## Adventure 2 · Swish goes the scythe

**Off camera, in the same Creative test world**

```
/give tilled_soil 8
/give wheat_stage_3 8
/give wooden_scythe 1
```

**The wheat patch.** On flat ground near the gate, put **8 tilled soil** in a row on top of the grass. Put **8 ripe wheat** (`wheat_stage_3`) on top of them.

**Opening line.** "Lunch is still growing in the field. We've got a scythe. Let's see how tidy we can make this."

1. Stand on the ground by the patch and type `/gm s` for Survival.
2. Select the **wooden scythe**. Aim at one ripe wheat and **hold left-click**. Watch for **two swings**.
3. Cut **at least 3** of the **8** and walk over the drops.
4. If the sheep is nearby, walk within 6 blocks and hold up the wheat. It may have wandered off.
5. Type `/gm c` to go back to Creative.

**Finish.** At least **3 wheat** are cut and you have collected the harvest.

**Spoken handoff.** "Harvest sorted. The humans are hungry now, so light the stove."

**Co-host only, what to know.** Ripe wheat takes three swings by hand, two with a wooden scythe and one with an iron scythe. A scythe can also be crafted from two matching planks or two iron ingots side by side, with a stick under either end.

**Co-host only, if it does not work.**
- It breaks in one click. Check the mode in the pause menu. If still in Creative, type `/gm s`. Changing mode keeps your inventory but switching to Survival ends flight.
- Nothing is cut. Keep holding the button while the crosshair stays on the same plant.

---

## Adventure 3 · The four-course campfire challenge

**Off camera, in Creative**

```
/give cobblestone 8
/give campfire 1
/give coal 4
/give flint_and_steel 1
/give potato 4
/give corn 4
/give carrot 4
/give raw_fish 4
/give item_frame 4
```

**The kitchen.** On dry grass, place the **campfire**. Beside it, build a cobblestone wall **4 wide and 2 high** with space in front for the menu frames. Don't light the fire yet.

**Opening line.** "Four dinners, one campfire. I call the order and you serve them. No burnt offerings, please."

The fire has four cooking spots. Chatty calls the order of **potato, corn, carrot and fish**. The tester loads them one at a time.

1. Select the **coal** and **right-click** the campfire once.
2. Select the **flint and steel** and **right-click** the campfire to light it.
3. Load the four foods in Chatty's order with **right-click**, one each. Watch each one change in its own spot.
4. Wait about **40 seconds** after the last one goes on.
5. With an **empty hand**, **right-click** the fire once per cooked food. If a dish lands in your hand, select another empty slot or move the dish into the bag with **E**. Leave room for all four.
6. Place **4 item frames** on the menu wall with **right-click**. Hold a cooked food and right-click a frame to show it. Do all four.

**Finish.** Four cooked foods are on the wall in the order the tester chose to serve them.

**Spoken handoff.** "Four courses on the wall and one dry sheep. Chef, what's this picnic called?"

**Co-host only, what to know.** The cooked foods are Baked Potato, Corn on the Cob, Baked Carrot and Cooked Fish. Coal lasts far longer than this challenge needs.

**Co-host only, if it does not work.**
- The fire won't light. It needs fuel first, so right-click with coal and then flint and steel.
- Food won't go on. Only four fit. Check the fire for a full set.
- Nothing comes off. The hand must be empty and the food must be ready.
- A frame changes instead of taking food. It already holds something, and right-clicking turns it. Use an empty frame.
- Pressing right-click eats the food. Aim at the campfire itself before pressing.

---

## Bonus · The guest list

**Opening line.** "The picnic has room for one more. Who's invited?"

Anything goes. Type `/place pig` and lead it over while holding a **potato**, build the guests a table, or pour the water somewhere new and watch it run.

**Finish.** Whatever the tester calls a party. Give them the last word.

---

## Fixed since last time

**Co-host only.** Record each as working, still a problem or untested.

Watch for these in passing. Don't turn them into a test list.

- Water at the foot of a fall should drain after its source is collected.
- Land animals should avoid choosing to walk into water.
- A torch put on a wall should get a bracket.
- Matching items should top up the off-hand stack when picked up.
- Jumping and punching empty air should be quiet. Landing and real hits should still sound.
- **Settings** has a **Rain** control that leaves other ambient sounds alone.

## Co-host only, known or by design

- A bucket takes water only from where it started.
- Creative breaks blocks at once, so count scythe swings in Survival.
- Showing food to an animal doesn't use the food.

## Feedback · co-host only

Give a short spoken ending about what actually happened. Then write the private text report in the co-host instructions’ four sections. Include both builds, missions tried and finished, findings with expected and actual results, confidence and retries, unprompted moments and re-checks. Leave out personal details. Use these notes only for things that came up.

```
Build at the foot of Settings …
Flood: found the starting spot alone? did it drain fully? …
Sheep: followed first time? …
Scythe: swings seen, and how it felt …
Campfire: could the four foods be told apart? …
Invented without being asked …
Boring, annoying, confusing or great …
Looked or sounded wrong …
If laggy, where, and F3 numbers (FPS, Frame, Tick, Draws) …
Best moment …
```

## Co-host only · earlier Library episode

The picnic is entirely solo. If asked about the older Library episode, this was the dedicated server command for the adult host, with the world folder name substituted. Leave it out of recording and skip it for all three picnic adventures.

`axenstax-engine --server --world <folder name> --public-host localhost --standing-deeds 1`

For that earlier episode only, the signed-in player on the same computer would type `ws://localhost:6767` in the **Room code** box under **Join a game**. The picnic needs no server or sign-in.

## Links

- This mission text covers build 0.11.0.
- Player guide https://github.com/decented/axenstax/tree/main/docs/player-guide
