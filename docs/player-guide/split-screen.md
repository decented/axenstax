# Split-Screen (Couch Co-op)

Up to **4 players** on one screen, each with their own viewport, their own inventory, their own reputation. Plug in controllers; press A; they're in.

## How players join

1. Player 1 starts a world, with the mouse or with a controller.
2. A second player picks up **another controller** and **presses A** (Xbox) or **X** (PlayStation).
3. The screen splits — player 1 keeps their view; player 2 gets a new viewport.

A 3rd player presses A → 2×2 grid layout. A 4th → fills the bottom-right quadrant.

If a controller disconnects mid-game, that player freezes in place. Reconnect the same controller → they resume. The split layout stays.

## Layouts

- **1 player** — full-screen viewport.
- **2 players** — side by side.
- **3 players** — 2×2 grid; the bottom-right quadrant shows a "Press A to join" prompt.
- **4 players** — 2×2 grid.

The crafting UI + dialogue UI fit fine in any quadrant down to 600×360.

## Per-player state

Each kid has their own:

- **Position + camera + look**.
- **Inventory + hotbar**.
- **Health + hunger**.
- **Reputation with every village**.
- **Quest progress + active quests**.
- **Kill counter**.

They share:

- **The world** — blocks, mobs, villages, weather.
- **Day/night cycle + world time**.
- **Saved state** — saving + reloading keeps everyone's slot data.

## Controllers vs keyboard

- **Player 1** is whoever starts the world. Press Play with the mouse and player 1 has the keyboard and mouse. Press Play with a controller and player 1 has that controller. The keyboard and mouse still work for player 1 too.
- **Players 2–4** each use a controller of their own.
- On your own with the keyboard, a plugged-in controller also works for you, so you can look around with the stick and still use the 1–9 keys. When a second player joins, that first controller is theirs, unless you started the world with it.

## Performance

Split-screen is rendering 2–4 viewports per frame. On the Intel Iris Xe (the dev machine), 1080p quad-split is comfortably 60 FPS. Older hardware may need to drop window resolution.

The HUD elements shrink to **0.75× scale** when the per-player viewport is narrower than 720 px, so 4-player 1080p windows still look clean.

## Save / load with split-screen

A 2-player save can be loaded as a 2-player session OR as a 1-player session (player 2's slot data is preserved but they don't appear in the world until they press A to rejoin). The world remembers everyone's last position + inventory across loads.

## Cooperating

- **Q-drop is the easy way to share items.** One player drops, the other picks up — instant for the receiver (1.5 s pickup delay only blocks the dropper).
- **Reputation is per-player.** If you trash a village, your friend keeps their Beloved standing. Plan accordingly.
- **Quest items are per-player.** Two players questing the same villager can both accept the same quest in parallel — each turns it in independently.
- **Two players are two people in a Great Work.** Each sets their own Keystone and holds for the Raise, so two of you on one sofa can raise the full Work.

## Future

- Player names on top of player heads (currently shows the entity ID).
- Per-player toasts (right now toasts share one widget — only the most recent shows).
- Cross-player damage / friendly fire toggle.
- Per-player chat / whisper.
- More than 4 players (over LAN — not local split-screen).

## Tips

- **Pair a young kid (P2) with a parent (P1).** Start the world with the mouse, so the parent has the keyboard for menus + crafting; kid runs a controller for movement + interact.
- **Don't kill villagers in front of your co-op partner's village.** Reputation hits the killing player, not the partner — but the village's villager-count drops for everyone.
- **Quadrant assignment is deterministic by join order**. P1 = top-left, P2 = top-right, P3 = bottom-left, P4 = bottom-right. Know your corner.
