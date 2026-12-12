# Food & Cooking

You're going to get hungry. Eating restores hunger; high hunger restores health. Cooking food at a campfire makes it heal more.

## Hunger

The drumstick row above your hotbar shows hunger from **0 (empty) to 20 (full)**. Hunger drains as you play — walking, jumping, attacking all cost a few hunger points over time.

- Hunger **≥ 18**: health regenerates slowly while you're not taking damage.
- Hunger **< 18**: no regen.
- Hunger **= 0**: hearts start dropping until you eat.

The hunger bar is on screen all the time so you can spot the slow drift downward.

## Eating

Select food in your hotbar and look into open space. Tap **Place** or right-click to eat one item. It restores hunger and can help you recover health.

You only eat when hungry or hurt. Aim at a campfire instead to put raw food on it, even when you're hungry.

## Food values (raw → cooked)

| Food | Hunger | Notes |
|---|---|---|
| **Raw Beef** | 3 | From cows. |
| **Cooked Beef** | 5 | Beef + campfire. |
| **Raw Porkchop** | 3 | From pigs. |
| **Cooked Porkchop** | 5 | Pork + campfire. |
| **Raw Chicken** | 2 | From chickens. |
| **Cooked Chicken** | 4 | Chicken + campfire. |
| **Raw Mutton** | 2 | From sheep. |
| **Cooked Mutton** | 4 | Mutton + campfire. |
| **Bread** | 5 | 3 wheat in a row (crafting table). |
| **Carrot** (raw) | 3 | Harvested from a mature carrot crop. |
| **Baked Carrot** | 4 | Carrot + campfire. |
| **Potato** (raw) | 1 | Harvested from a mature potato crop. |
| **Baked Potato** | 5 | Potato + campfire. |
| **Corn** (raw) | 2 | Harvested from mature corn. |
| **Baked Corn** | 5 | Corn + campfire. Shows as "Corn on the Cob". |
| **Raw Fish** | 2 | Cast a **Fishing Rod** at water (right-click), wait for the bite, right-click again to reel in — or take it from the **Fish** mob (see [Combat & Mobs](combat-and-mobs.md)). |
| **Cooked Fish** | 6 | Fish + campfire. |
| **Berries** | 2 | From wild Berry Bushes. |
| **Loaded Baked Potato** | 10 | Baked Potato dressed up further. |

This table covers the common staples — there are more food items in the full catalogue than fit here.

## Campfires

In **First Light**, save one plank for the campfire. Aim at the fire and tap **Place** or right-click once with the plank, once with a raw porkchop and once with flint and steel. Watch for **Ready**, then select an **empty hotbar slot** and use the fire again. Taking the cooked porkchop finishes the last step.

### Placing + crafting

A campfire is crafted at a Workbench: 3 sticks across the top, 3 logs (any type) across the middle, 3 sticks across the bottom. Produces 1 **unlit** campfire — you fuel + ignite separately after placing.

Place it on a solid block. It starts **unlit**.

### Adding fuel

Hold fuel, aim at the campfire and tap **Place** or right-click.

| Fuel | Burn time |
|---|---|
| **Leaves** | 4 seconds |
| **Stick** (on a lit fire) | 8 seconds |
| **Planks** | 48 seconds |
| **Fresh log** (any tree) or **Green Log** | 2 minutes |
| **Seasoned Log** | 4 minutes |
| **Kiln-Dried Log** | 8 minutes |
| **Coal** | 16 minutes |

A cold fire needs lighting after you add fuel. A smouldering fire relights as soon as you add wood or coal. On an unlit fire, a stick is for striking a spark.

### Lighting the fire

Three ways:

1. **Flint and Steel** — right-click the unlit campfire. Lights instantly. Consumes 1 durability point on the F&S (it has 65 total).
2. **Magnesium Firestarter** — right-click the unlit campfire. Also lights instantly, and it's **not consumed** — a reusable striker. See [Dyes, Fibre & Magnesium](dyes-fibre-and-magnesium.md) for how to make one.
3. **Stick friction** — hold a stick, right-click the unlit campfire and **hold for 5 seconds**. The stick rubs against the wood. There's a 70% success rate; the stick is consumed either way. Try again if it fails.

Lighting requires **fuel in the campfire** — an empty unlit campfire won't catch.

Once lit, the campfire shows the **lit texture** (with flames + glow) and starts burning fuel.

### Cooking

Hold raw meat, raw fish, a carrot, a potato or corn. Aim at the campfire and tap **Place** or right-click. Each press puts one item on the fire. You can load the food before lighting it or while it burns.

The fire cooks **four items at once**. Each needs about **40 seconds** of burning time. If you lit the fire first and fuel is running low, add another plank. Food stays on the fire until collected. If all four slots are occupied, you keep the food in your hand.

Select an **empty hotbar slot** and use the campfire to take one ready item. To eat it, look away from the fire and use the food.

### Burning leaves and the smoke pillar

When the campfire is lit AND a leaf is in the fuel pipeline, a **CAMPFIRE_SMOKE block column** appears above it. It rises a few blocks high and is visible from a long distance. Two effects:

1. **Other players can see your camp** from across a hill.
2. **Hostile mobs are drawn** to lit campfires (Spec 18 — they "investigate" the beacon). They stop at the **heat radius** — a circle proportional to fuel level. That keeps them at the edge, where the village Knight (or your sword) can deal with them.

### Cooling down (Spec 30 update)

When the fuel runs out, the fire **smoulders** for about **two minutes**. Add a plank during that time to relight it instantly.

Once the campfire goes **cold**, fuel and light it again. Half-cooked food stays in place and carries on cooking when the fire is lit.

### Hover label

Aim your crosshair at any campfire **within striking distance** (~4 blocks) and a floating label appears showing:

- **Mode**: Ready to light / Lit / Smouldering / Cold
- **Fuel remaining**, shown as seconds (never raw ticks)
- **Heat radius** in blocks — only shown while **Lit**
- **Smoke** on/off

Use this to know whether to walk away or top up the fuel.

If you break a lit campfire, it drops the unlit version as an item, and anything in its cook slots spills out too — a slot still cooking drops its raw item, a slot that finished cooking drops the cooked item, same as breaking a Furnace mid-smelt.

## Furnaces

The Furnace smelts **ore** — and only ore. As of Spec 29 (2026-05-21), the furnace is no longer used for cooking food; the **campfire** is the canonical cook station. Use the furnace when you have a backlog of raw iron, copper, or tin.

### Placing + crafting

Crafted at a Workbench: **8 cobblestone in a hollow ring** (Minecraft standard). Yields 1 Furnace.

Place it on a solid block. It starts idle (dark front).

### Opening + loading

Aim at the Furnace and tap **Place** or right-click. Your bag and hotbar appear below the three furnace slots.

- Choose raw iron, copper or tin in your bag to put one piece in **Input**.
- Choose fuel such as coal, planks, logs or sticks to put one in **Fuel**.
- Tick **Move whole stacks** or hold Shift to load a stack at a time.
- Choose **Output** to collect your ingots. You can also select **Input** or **Fuel** to take back anything left there.

Use **Close**, your inventory key or Esc to leave the furnace.

The furnace accepts the same fuels as the campfire. One piece of coal smelts 24 items if you keep the input slot stocked.

When fuel + input + output room are all present, the Furnace **lights** (front glows orange) and the smelt progresses.

### Smelt recipes (ore-only)

| Input | Output | Time |
|---|---|---|
| Raw Iron | Iron Ingot | 10 s |
| Copper | Copper Ingot | 10 s |
| Tin | Tin Ingot | 10 s |

**Raw meat does not smelt in the furnace.** Cook it at a campfire instead.

### Legacy save behaviour

If you load a save from before Spec 29 with raw meat sitting in a furnace input slot, the meat is ejected as a loose item near the furnace on first tick — you don't lose your beef, you just have to pick it up off the floor and walk it over to a campfire.

### Proof of Play trickle

Each completed smelt can add a small Proof-of-Play score to the closest player within 16 blocks. It's passive and quiet (no toast); it is an in-game score, not money, and smelting works exactly the same whether or not it shows.

### Breaking + spillage

Mining a Furnace returns the **idle** form as an item (same lit/unlit normalisation as the campfire) plus the **input + fuel + output stack contents**. So you can move a partly-loaded Furnace without losing materials.

## Tips

- A first-night kit is: **1 sword + 5 cooked porkchops + 1 lit campfire**. The campfire keeps mobs at a polite distance.
- Cooking is a great background task. Set up a campfire near your mining area, drop raw meat on it as you collect it, grab cooked food on the way out.
- **Bread** is cheap. 3 wheat → 1 bread. If you have a farm, you have a sandwich shop.
- Don't eat raw meat when you have cooked. Raw meat heals less than cooked — cook it first when you can.
