# Off-hand, Shield & Lantern

You have two hands. The one you use for the selected hotbar slot is your **main hand**. The other one is your **off-hand**, and it can hold anything.

## The off-hand

- **Swap hands:** press **F**. The item in your main hand and the item in your off-hand trade places. (On a touch screen, tap the off-hand box.)
- The off-hand item appears in a small box **left of your hotbar**. With **Left-handed controls** on touch, the box moves to the right. In the inventory screen the off-hand slot sits next to the boots, with a faint shield picture when it is empty. Click it like any other slot.
- **In your hand:** your off-hand item shows in your left hand, in first person and on other players.

### What the off-hand does

- **Right-click uses your main hand first.** If your main-hand item has nothing to do with what you are pointing at, your off-hand item gets the click instead.
  - Hold a **pickaxe**, keep a **torch** in the off-hand, and right-click a block: you put the torch down without putting the pickaxe away.
  - Hold a **shield** in the main hand and a **torch** in the off-hand, and right-click stone: the torch goes down.
  - Hold a **sword**, keep **bread** in the off-hand, and right-click when you are hungry: you eat it.
- **Left-click always uses your main hand.** The off-hand never mines or attacks.
- **A bow or slingshot** takes its ammo from the off-hand first, then from your bag.
- **Light:** a torch or lantern in **either** hand lights up the dark round you.
- **If you are defeated,** in a lively Hamlet or above you keep the off-hand item and your bag and usually wake at the Hearth. In ordinary Survival the off-hand goes into the grave with your bag and armour stays on. When you reclaim a local grave, the item goes back in an empty off-hand or into the bag. A joined reclaim puts it in the bag. [Quiet nights](quiet-nights.md)

## The shield

Held in either hand, a shield stops hits that come from the front.

**Make one at a workbench** (3 wide, 3 tall), in a Y shape:

```
Shield (3×3 → ×1)
[P ][I ][P ]
[P ][P ][P ]
[  ][P ][  ]
P = Planks   I = Iron Ingot
```

**Use it:**

1. Hold the shield in either hand.
2. **Hold right-click.** The shield goes up. The one time it does not is when the click has a job to do (your **main hand** gets first go at it, then the off-hand; a bucket still fills at water even if a fish or a cow is in the way): a **chest** or a **door**, or a mob you can **do something to** (feed it, tame it, put a Lead on it, milk it, shear it, ride it, trade with it, or give your own pet a command, which takes an empty main hand). Then the click does that job instead and the shield stays down. An **enemy** such as a brigand, marauder or berserker is not one of those, so facing one, the shield goes up. That is the point of a shield.
3. It starts working after a quarter of a second. The shield lifts in front of you.
4. Once it is up, it **stays up** for as long as you hold the button, whatever you point at.
5. Each press is decided **once**, when you press. If that press fed a cow, the shield stays down for as long as you keep holding, even though the cow no longer wants the wheat. Let go and press again to raise it.
6. Let go to lower it.

**While it is up:**

- A hit from the **front** does no damage and does not push you back. You hear a clack.
- A hit from **behind** hurts as normal. So do lava, fire, falling and drowning.
- You walk slowly, like sneaking, and you cannot sprint.
- You **cannot mine or attack** until you lower it.

**Wear:** a new shield has **336** durability. Each block costs **1 plus the damage it stopped**, rounded down. A brigand hit of 3 costs 4. When it hits 0 the shield breaks.

## The lantern

A lantern is a light you can carry, stand up or hang.

**Make one at a workbench:** an iron ingot, a torch, an iron ingot, in a column. That makes 1 lantern.

```
Lantern (1×3 → ×1)
[I ]
[To]
[I ]
I = Iron Ingot   To = Torch
```

- **Stand it:** right-click the top of a block.
- **Hang it:** right-click the **underside** of a block, such as a cave ceiling.
- **Carry it:** hold it in either hand. It lights up the dark round you.
- A lantern gives light level **15**, a little brighter than a torch (14).
- Breaking a lantern gives the lantern back. It does not fall if the block it sits on goes away.

**Try it:** type `/give lantern` and `/give shield` in a test world.

## Grappling hook

Keep a **grappling hook** in your off-hand and press **G** to fire it at the block you are looking at, up to 24 blocks away. You hang on the rope and can swing. **Space** reels in, **Shift** reels out, and **G** again lets go. A tight rope catches a fall with no damage; a slack one does not. Getting hurt does not knock you off the rope, but dying, sleeping, getting into a seat or moving the hook out of your off-hand lets go.

**With friends:** the hook works in a friend's world and on a server too, not just in your own worlds. Everyone sees your rope as a straight line from your hand to the block it holds, and you see theirs. While the world around you is still loading, a friend's rope can show up a moment late. The world you are in decides: if the hook in your hand is not really there for it (say your inventory has not caught up yet), the shot doesn't hold: the rope disappears and you carry on as if you had not fired. Building while you hang works as usual; a block you place at the very edge of your reach while swinging fast can pop back, so slow down for that one.

**Try it:** type `/give grappling_hook` in a test world, then press **F** to put it in your off-hand.
