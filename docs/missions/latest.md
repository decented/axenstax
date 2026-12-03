# Axe'n'Stax playtest missions for build 0.3.3

## The shelter becomes a home

**While the player gets set up**, use this mission text as your episode brief, whether it was pasted into the chat or saved in the project sources. The heading gives its build number. Talk as usual and save the adventure opening for the handoff. Confirm **0.3.3** at the foot of **Esc → Settings** (it reads **AxeNStax v0.3.3**). Then open the **same Survival world as 1 December**: the one with the underground shelter, the bed, chest, furnace and campfire. Do not make a new world. Keep it in natural Survival with commands off.

**The player’s on-camera handoff** can sound like this. “Hey, I’m [the player's name], and I’m here with my co-adventurer, Chatty. We’re exploring the world of AxeNStax. Chatty, what have you got in store for us today?”

**Chatty**, take that handoff in whatever words the player uses. Answer straight away. Start with the opening for the first unfinished episode, then give the player a moment to act. Use what the player describes in the world today. Keep chat history out of the commentary. The numbered checks under **Fixed since last time** are your reference: weave them into the episodes as the player digs, lights, climbs and fights, and do not read them out as a list.

**What this build changes.** On 1 December the tester found walls that let you slip inside blocks, a torch that left new space dark, raiders that were too hard early on, and no ladder. This build fixes those. The tester chose today's adventure: make the underground shelter a permanent home with a reliable food supply.

### Episode 1 — A way up, and a door that stays shut

**Opening line.** “The shelter kept us alive. Now let’s make it somewhere we want to wake up. Let’s start with a proper way in and out, and enough light to see what we’re doing.”

Let the player pick the shape of the home. Good things to follow up on, when the player does them:
- **Digging a shaft or a staircase to the surface.** A 1-wide shaft or a 1-wide staircase is exactly what failed last time, so encourage the tester to keep it narrow on purpose (checks 1 and 2).
- **Opening up a room beside a torch.** The new space should light up at once (check 3).
- **A ladder up the shaft.** Seven sticks make three (check 4). Two planks make 4 sticks, so 4 planks make the 8 sticks that give 3 ladders.
- **Sleeping.** The bed still always faces north. Say so plainly if the player asks (see Don't report).

Close the episode on the player’s own words: what is the best part of the home so far, and what is still missing?

### Episode 2 — Food that doesn’t run out

**Opening line.** “A home is only a home if there’s dinner. Today we’re making sure the pantry never runs dry. Where do we put the first field?”

Let the player choose the food: a crop field, animals in a pen, or both. Follow whichever they pick. Let them plant, replant and put some of each harvest in the chest. Ask what they are saving for seed. If there is a night while they work, the raiders and bears checks (5 to 7) come up on their own. Bears still go for ripe crops and food chests (they have only stopped attacking people), so a bear near the field is a real find: note where it came from and what it ate.

**In Chatty’s notebook.** Jot down what the player describes as it happens. The home shows whether the shaft and ladder feel safe to use. The field shows whether the food holds up from one day to the next. Save unused checks for another day. After the spoken sign-off, use the Feedback section for the written report. Count only what happened on this build.

**Parked.** The mountain-settlement missions from 0.3.2 (the Hearth, Camp, mills and Plans) were deferred by the tester and are not in this guide. The features are still in the game. The 0.3.2 guide stays in git history.

---

## Taking your time, or stopping and coming back

Do it all in one go if you like, or stop whenever you want and carry on another day. There is no set number of sessions. Save and quit as normal: **Esc**, then **Save and Quit**. Next time load the same world.

**Co-host, when the tester stops:** write down which episode they reached and which checks they tried. Open each recording on the adventure ahead.

---

## Ask first

During setup, check who is playing and which controls they are using today (this guide assumes keyboard and mouse). Ask them to read the full build number at the foot of **Esc → Settings**. If they mention a missing item, ask what they were doing and what the screen showed.

If the tester plays with a friend: use **0.3.3 on both computers**. A 0.3.2 player joined to a 0.3.3 host can feel a wall catch them until the game corrects them, and that is not worth reporting.

---

## Fixed since last time

**Chatty:** these seven things were reported or chosen on 1 December and changed in this build. Check each one when it comes up in play; do not force them. In natural Survival, keep commands off. The one place a test world helps is check 5 (chainmail), see the note there. Mark each in the report: passed, failed, partly checked or untested.

### 1. Walls: a 1-wide shaft (was FAIL)

**What was wrong:** walking against the wall of a one-block-wide shaft put you inside the block, and holding **Space** climbed up through the wall. Enemy hits could push you in too.

**Try it:** dig a shaft 1 block wide and at least 3 deep. Stand at the bottom, walk into each of its four walls, and slide along a wall while holding the key into it. Then hold **Space** against a wall. Also let a mob or a hit shove you into a wall if one comes along (do not seek one out).

**Pass:**
- You stop at the wall. You do not sink into it.
- You slide along it and are never snapped back.
- Holding **Space** against a wall gives you one normal jump (about a block and a third), then you land again. You do not climb the wall.
- A mob pressed against you on the wall side cannot push you into the wall.

### 2. Walls: a 1-wide staircase (was FAIL)

**Try it:** dig a staircase one block wide, one step per block, at least 4 steps. Walk up it holding **W**. Hold **Space** going up. Walk down it. Lean into the side walls.

**Pass:** you climb and descend without ever being inside a step or a wall. Holding **Space** while climbing is fine. If the tester widened their old staircase to avoid the bug, ask them to dig a fresh 1-wide one next to it and use that.

### 3. Torch light follows what you dig (was FAIL)

**Try it:** put a torch on a wall in a dark tunnel. Break the block beside it (or the one between the torch and the dark space behind it). Then place a block back in the opening.

**Pass:**
- The newly opened space is lit at once. You do not need to pick the torch up and put it back.
- Placing a block in the gap makes the far side dark again.
- A torch is light level 14 and its light fades with distance, so look for the glow reaching into the new room.

**If it does not work:** note the block you broke, how far the torch was, and whether picking the torch up and placing it again fixed it. That is what the old bug needed, so say whether it still does.

### 4. The ladder (new: there was no recipe)

**Try it:**
1. Open the crafting table. Put **sticks** in an **H**: a stick in each of the left and right columns on all three rows, and one in the middle of the middle row. That is **7 sticks**. The output is **3 ladders**. The recipe book has a **Ladder** card.
2. Click the **side** of a solid block (a shaft wall) to place one. Place a few going up.
3. Stand in the ladder. Hold **Space** to climb, **Shift** to go down. Let go to stay put.
4. Try to place one on a floor, under a ceiling, or against another ladder or a torch.
5. Break the block a ladder is stuck to.

**Pass:**
- 7 sticks in the H make 3 ladders. Six sticks (the middle missing) make nothing.
- The ladder stands flat against the wall you clicked.
- Climbing is steady (2.5 blocks a second), you cling in place when you let go, and you do not end up inside the wall.
- A refused place says **"A ladder goes on the side of a solid block."**
- Breaking the wall drops the ladder as an item you can pick up.
- Ladders you placed in an older world keep working.

### 5. Chainmail leggings look like two legs (art)

**Try it:** wear chainmail leggings and look at them from the front, the side and the back (**F5** cycles views). Chainmail only drops from **Marauders** (about 1 in 10 kills), so most testers will not have a pair. To see them without waiting, use a **separate test world** (not the real one): `/give chainmail leggings`.

**Pass:** two separate legs with a gap between them, and a darker band at each knee. They no longer look like one long skirt. Say whether the knee band looks right.

### 6. Raiders: softer hits, and a sprint always gets away

**Try it (when a Brigand or Marauder comes at night):**
- Note how much health one hit takes with no armour on. At **Normal** a Brigand or Marauder takes **2 points, one heart**, per hit. Every other hostile still takes 3 points (a heart and a half).
- Sprint away on open ground (hold **Ctrl**, or double-tap **W**). Count 5 seconds.

**Pass:**
- Brigand and Marauder hits take one heart each at Normal. (Easy is also 2 points. Hard is 3.)
- A sprinting player pulls clearly away from every raider. After 5 seconds the gap grows by about **7 blocks from a Brigand, 5 from a Marauder and 3 from a Berserker** (Berserkers only come from Brigand Hideouts).
- Brigands and Marauders move at the same speed as before. **Berserkers are slower than before** (about 4.96 blocks a second, down from about 5.46; a walking player makes 4.32 and a sprinting one 5.61).

**What to expect when walking:** a Marauder or Berserker still catches a walking player, and a Brigand falls slowly behind one. That is on purpose. Sprinting is the answer to all of them.

### 7. Night mobs leave at dawn, and bears only fight back

**Try it, dawn:** at night note a Brigand, Marauder, Bear or Hyena nearby (the night spawner makes only these four). Stay close at sunrise and watch.

**Pass, dawn:**
- After sunrise they disappear one by one over about **30 seconds**, each in a **puff of smoke** with no drops.
- Raiders that live in a Hideout, and anything on a Lead, stay.
- A day is 20 minutes long, so ask the tester to say roughly how long after sunrise the last one went.

**Try it, bears:** walk near a **Bear** (forest or taiga) or a **Polar Bear** (snowy tundra) and do **not** hit it. Walk past a grave with a bear beside it. **Only hit a bear if the tester wants to test the fight-back**, because bears are tough (Bear 30 health, Polar Bear 35) and hit hard.

**Pass, bears:**
- An unprovoked bear or polar bear does nothing to you, including when you stand at your grave.
- If you hit one, it comes for you, and only you, for about **30 seconds**.
- Bears still walk to ripe crops and food chests (a Bear eats a ripe crop; a Polar Bear does not). That has not changed.


### 8. Play in a window (new, optional)

**Try it:** **Esc → Settings → Display** offers **Fullscreen**, **Window** and **Window without frame**. Pick **Window**, drag it to a screen corner, then quit and start the game again. **F11** still switches between fullscreen and the window choice.

**Pass:**
- Each choice changes the window straight away.
- The game reopens in the choice you left it in, at the same size (and on X11 in the same place).
- **Window without frame** has no title bar; **Super + arrow keys** move it into a half or corner.

---

## Not worth testing yet

- **Phone and tablet checks** are outside this Linux desktop session.
- **The browser.** This build is a desktop test.
- **Bear cubs.** Nothing in the game makes one yet.

---

## Don't report these (already known)

**Said plainly:**
- **The bed always faces north** when you place it, whichever way you face. A two-block bed is coming. Sleeping works.
- **Chest drag-and-drop is not in this build.** The tester asked to pick up an item with the mouse and drop it on a chosen chest slot. It is on the list, not done. The chest screen works as it did on 1 December.
- **A Brigand can still catch you by day** if it was already within 16 blocks when the sun came up. Night spawns leave at dawn; Hideout raiders do not.
- **A Brigand cannot catch a walking player** and a sprinter outruns everything. That is the intended balance.
- **No quiet place or grace period** in the early game. Raiders are softer, not gone.
- **A joined player sees a night mob simply vanish at dawn,** with no puff of smoke. The host sees the puff.
- **A mob pressed against a wall with you in the corner** can stay overlapping you. It cannot push you into the wall.
- **A ladder with no solid wall behind it** is dropped by the game. For a joined player in the stricter inventory mode there is no warning line when this happens.
- **Daylight from above** was not part of the light fix. Only the light from torches and lanterns now follows what you dig and place.
- **A joined player's very large block changes** (an explosion, a big `/we` fill) can make the screen hitch once.

**Carried over from 0.2.42 and 0.3.x**
- Other players do not see your worn armour, your fishing line or bobber, or you eating.
- A lowered shield is a thin sliver in third person (**F5**).
- There is no ranged attack from the shield: it only blocks close hits.
- A carried light can glow faintly through a thin wall.
- `/kill` does nothing in Creative.
- A lantern in an item frame still shows as a small yellow cube.
- A sealed room built across the edge of a 16 by 16 column can stay lit like daytime inside at night.
- Cobbled Deepslate looks like plain cobblestone far away.
- Floating torches and lanterns already in an old world stay until something next to them changes.
- Use matching builds on both computers when trying a joined game. 0.2.42 and 0.3.0 cannot open a world that has a spyglass in it.

**Good to know:** brigands cannot take or carry your items. Outside a Hamlet or bigger place, if your whole inventory disappears after a death, your things are in a grave block where it happened.

---

## Commands used in these missions

Keep commands off in the real world. Use them only in a separate test world made for it (Survival, with commands on).

| Command | What it does |
|---|---|
| `/gm s` / `/gm c` | Survival / Creative (Creative lets you fly) |
| `/give <item> [count]` | Gives any block or item by its name, e.g. `/give ladder 3`, `/give stick 8`, `/give torch 4`, `/give chainmail leggings`. Press **Tab** to finish a name. A typo gets "Did you mean ...?" |
| `/spawn <mob>` | Puts a mob 2 blocks east of you, e.g. `/spawn brigand`, `/spawn marauder`, `/spawn bear` |
| `/time set day` / `/time set night` | Daytime / night-time |
| `/kill` | Defeats you straight away (to test a grave) |

| Key | What it does |
|---|---|
| **Space** | Jump; climbs a ladder |
| **Shift** | Sneak; goes down a ladder |
| **Ctrl** | Sprint while held (double-tap **W** toggles it) |
| **F** | Swap what is in your hand with your off-hand |
| **F5** | Cycles first person, over the shoulder, behind you |
| **F3** | Debug overlay, including **FPS** |
| **F11** | Fullscreen on or off (Settings → Display picks the window kind) |
| **E** | Inventory |
| **Esc** | Pause menu (Settings is in it) |

---

## Feedback

At wrap-up, Chatty records the build and missions, findings, unprompted observations and re-checks. Mark each check passed, failed, partly checked or untested. Attribute earlier tester results to their own session. For an artwork finding, include the item name, camera view and what the tester saw.

```
Build (bottom of Settings) / same world as 1 December? / solo or second player:
Episode 1 home (shaft or stairs, light, ladder, bed): what the tester built / best part / what is missing:
Episode 2 food (field, animals, chest, saved seed, did it last a day): what the tester built / did food run out:
Fixed 1 Walls, 1-wide shaft (stop at the wall, slide, Space is one jump, no climbing, mob cannot push in): passed / failed / partly / untested:
Fixed 2 Walls, 1-wide staircase (up and down, Space held, side walls): passed / failed / partly / untested:
Fixed 3 Torch light (new space lit at once, block back darkens it, did replacing the torch still matter): passed / failed / partly / untested:
Fixed 4 Ladder (7 sticks in an H make 3, recipe card, flat on wall, Space up, Shift down, refusal line, drops when the wall breaks): passed / failed / partly / untested:
Fixed 5 Chainmail leggings (two legs, knee band, front / side / back): passed / failed / partly / untested:
Fixed 6 Raiders (one heart a hit at Normal, sprint gets away, Berserker slower): passed / failed / partly / untested:
Fixed 7 Dawn and bears (night mobs leave over about 30 s with smoke, unprovoked bear leaves you alone, hit one and it follows only you): passed / failed / partly / untested:
Anything the tester did without being asked / anything boring, annoying, confusing or great:
Lag: better / same / worse. If laggy: where, and press F3 and read out FPS, Frame, Tick and Draws:
Best thing:
Anything broken:
```

## Links

- This mission text covers build 0.3.3. The public missions page can be on a different build.
- Player guide: https://github.com/decented/axenstax/tree/main/docs/player-guide
