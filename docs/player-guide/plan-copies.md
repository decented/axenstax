# Taking a Copy of a Plan

When a build finishes, the game puts an **Architect Plaque** at its centre. The world now keeps a copy of the Plan that build was made from, and anyone playing on that computer can **take a copy** of it from the plaque. You do not need to have built it, and you do not need to be able to edit the ground it stands on.

Plans are always open: you can see a built thing, so you can take its Plan. For what a Plan is, and how to capture one, see **[Build Schematics](build-schematics.md)**. For the credit line the plaque shows, see **[Who Built It](who-built-it.md)**.

## How to take one

1. Walk up to the plaque and **right-click it**. Its window opens.
2. Read the lineage: the chain of Plans this one came after, and, in your own game, how many times it has been built.
3. Press **Take a copy**. On a controller, press **A** (a window the mouse does not drive shows "Press A" under the button).
4. The Plan goes into your bag as a Plan you can place and build, like any other.

The window stays open after you take a copy, or if the game says no, so you can read why and try again. Press **Close** (or **B** on a controller, or Esc) to put it away.

**You must be able to reach it.** The game checks again when you press the button, not only when you opened the window. You have to be alive, still looking at the plaque, and close enough: **5 blocks**, or **7 with a Reach Claw in your hand**. If a wall goes up between you and the plaque, or you turn away, nothing is taken until you look back. A Spectator can read the lineage but has no button.

## What it costs

A copy costs **1 Blueprint Paper**, and the line under the button says "Costs 1 Blueprint Paper". The paper comes from your selected slot first, then the rest of your bag, then your off-hand, then the crafting grid, then the cursor. A stack must hold at least one sheet.

A copy is **free** in a Creative world, and in a place where **Wood is plentiful**, where the line says "Free here". It is the plaque's place that counts, not where you stand. See **[Places and the Turn](places.md)**. Stone or Iron being plentiful does not make a copy free.

You also need **room for the Plan** in your bag: a free slot. A Plan never stacks with another. If your only paper is a single sheet in a full bag, the game says there is no room, because paying would not free the slot.

## What you get

The copy is a **washed** Plan. It has the same design, the same size and the same blocks in the same order, and it counts as the same design when you build from it, for the Plan and for each Plan it came after. But it carries nothing a person typed:

- It has a **two-word name** made from the design (for example "Long Hollow"), not the name its maker gave it. A village building's copy keeps the name we gave it.
- Nobody's name is on it. A plaque built from it reads "A local Plan", and its lineage rows read "(unsigned)".
- It carries the default licence. The game no longer shows or asks for a licence anywhere.
- It is **never a Master**: you can build from it as often as you like, but you cannot list it as a Master in a Vendor Block and you cannot use it as the parent of a Save As, so it cannot be the "derived from" Plan of a new capture.

## When the game says no

| What the window or toast says | Why |
|---|---|
| "You need Blueprint Paper" | You are not in a free place and carry no paper. |
| "Make room for the Plan first" | Your bag has no free slot. |
| "That's too far away." | You moved off, or the plaque is out of reach. |
| "There's nothing to use there." | The plaque went away since you opened the window. |
| "This Plan was not kept here." | This plaque has no kept Plan. See the list of old builds below. A Mason's Mark (the item a broken plaque drops) put down by hand never has one. |
| "This changed while you were looking. Look again." | Another build finished over the plaque, or the cost changed (for example "Free here" ended), while you were pressing. Nothing is taken. Press again and you get what is now shown. |
| "The Plan could not be saved on this computer." | The game could not write the Plan to your computer's store, so nothing was taken. Try again. |
| "Copies are not taken while hosting with --no-lend." | See Limits below. |

If you were shown "Free here" and the cost became one paper before you pressed, you are shown "This changed while you were looking" and nothing is taken. If a cost fell, you are not charged.

## Who can take one

- **Every player at the computer that holds the world:** on your own game, as host, in split-screen. Each split-screen player uses their own controller: A takes a copy, B closes. The mouse belongs to the first player.
- **In the browser,** only the **first player** takes copies. A second player there sees "The first player takes copies in the browser." and no button.
- **A player who has joined someone else's game** can take a copy too, with the first player at their computer. See "Joining someone's world" below.

## Joining someone's world

When you have joined a game on another computer, the plaque's window is a small one: "This plaque's history is kept on its host." Under it is **Take a copy**, with the cost line.

- **The host decides the cost.** The line first shows the game's best guess, then the host's own answer. A copy costs 1 Blueprint Paper, or nothing where the host's world makes it free.
- **Press Take a copy** (or **A**). The button says "Taking a copy..." while the Plan comes over from the host. Your game checks it, stores it on your computer, and asks the host for it; the host takes the paper and the Plan lands in your bag.
- **The maker's mark travels with a copy.** If the Plan behind the plaque carries its maker's mark (their key, not a typed name) and the host vouches for it, your copy carries the same mark and the Plans it came after. Otherwise the copy carries no mark. Either way it has the same design and builds the same thing, and it still has the two-word name, not the one its maker typed.
- If the host's side changed in a way that matters while you were looking (a different Plan behind the plaque, a copy that now costs paper, or the host deciding not to hand this Plan out), you are shown "This changed while you were looking. Look again." and nothing is taken. A change that leaves the same copy at the same or a lower cost (the same design built again, or a copy that became free) does not stop you.
- As soon as the host names the cost, your game checks your bag: a paid copy with no Blueprint Paper is told "You need Blueprint Paper", and a full bag "Make room for the Plan first", and the copy stops there. Some of the Plan may already be on its way, but none of it is kept and nothing is taken.
- If you close the window before the copy is asked for, even in the moment the Plan arrives, nothing is taken.
- If the host is slow, you may see "Try again in a moment." Press again.
- If you lose the host after pressing, before it answered, this computer keeps the Plan's file (your game only sends the request once the file is safely saved). If the host did take your paper, the Plan is in your bag when you next join that world from this computer.

**Who cannot, yet:** a player in the stricter inventory mode (the host's setting), the second and later players in split-screen on the joining computer, a game hosted with `--no-lend`, and the browser, which does not join games.

## Building from a Plan in a friend's world

When you have joined someone else's game, you can build a Plan there with **Auto** on the Plan Build panel, as you would at home.

- **Sign in first.** A player who is not signed in is told "Sign in to build in someone else's world."
- **Stand close.** If the build's spot is too far from you, the panel says "Move closer to where it will stand." and sends nothing.
- **Press Auto.** Your game sends the Plan to the host (its design only, never its name). The host checks it the way your own game would: room, the ground, the world's space for designs, and whether any of it (the plaque's spot too) is on someone else's Plot ("This land belongs to another player."). If the host's price is different from the one shown, the panel says "The price has changed." with the new price and "Choose again."; press Auto again to build at that price.
- **The blocks are taken when you press.** They come out of your bag straight away, not cell by cell. If they are not all there, or your bag is still catching up with the host, you are told "You don't have the blocks this build needs." Wait a moment and press again.
- **Two at a time.** You can have two builds going in one world. A third says "You have two builds going here. Let one finish first."
- When the host accepts, the panel closes and says "Building «name»…". If anything changed while you were choosing, you are shown "Something here changed. Look again." and nothing is taken.
- If your last press is still on its way, the panel says "Your last build is still on its way."

### Stopping an Auto build

While your build is still going, open an ordinary chest that you can use. Use a chest where you are happy for others to find the blocks. A Commons Shelf, pack or dispenser cannot take the return.

- With a mouse or touch, choose **Stop an Auto build…**. Use **Next site** if there is more than one. Check the coordinates before pressing **Stop Auto**.
- On your controller, press **left or right on the D-pad** to choose a site. Check the coordinates, then press **A** to stop or **B** to close the chest.

Only the local player who started the job, or the same signed-in player who started it in a friend’s world, can stop it. Placed blocks stay. The unused blocks you supplied go straight into the chest. Free placements give nothing back. The chest and the stopped job are saved together. If the whole return will not fit, nothing moves and the build continues. Make room and reopen the chest, or try a larger one.

Leaving the world does not stop a build. If the last block goes in before you press, the build finishes normally. Builder commissions and Great Works have their own rules.

### When Auto finishes

**Leftover blocks drop at the build.** Blocks the build did not use are dropped beside where it stands when it finishes, not put back in your bag. Pick them up before the world is closed: blocks still lying there are gone when the world closes, as any dropped item is. If someone claims a Plot over part of the build after it starts, those cells are left out and their blocks join the leftovers.

**Capturing in a friend's world.** If you capture a build there with a Plan of your own that carries your mark, the host can record you as its maker. It never replaces a maker it already has.

A player in the stricter inventory mode cannot use Auto there: the panel says "Auto build isn't open to this seat here. Use Guided." Guided build-along still works.

## Which plaques give a copy

- Builds finished after this update give a copy. So does every **village building**.
- A build finished **before** this update has no Plan to copy, with two exceptions: a village building, and a player's own build of an unchanged Plan that came with the game (not one a Builder was commissioned to make). An old plaque whose record is exactly one of the game's own Plans is given that Plan, even if what was built there was empty.
- If the plaque is broken, its copy goes with it.

## How much a world keeps

A world keeps about **12 MiB** of different designs. Almost every build is far smaller than that, so you will not usually notice. When a world is full, a new design cannot be started, and the game says: "This world is keeping as many different designs as it can. Room comes back when a design has no plaque, no build and no place on a shelf." Building a design the world already has still works. Room comes back when a design has no plaque, no build under way and no place on a [Library](great-works.md#the-library) shelf, for example when you break the last plaque of a design. A build under way holds its design's room.

A design whose own history has become too long (its chain of ancestors passed 1 MiB) cannot be built at all: "This design's history is too long to keep, so it cannot be built."

Credit for a build reaches back 64 ancestors, as it does for the original.

## Limits in this build

- A joined player can take a copy, build with Auto or be credited for a capture only as the first player at their computer and in the host's usual inventory mode, and only signed in for Auto and credit.
- Stop works while an Auto build is in progress. At normal completion, leftover blocks drop at the site and disappear if the world closes before anyone collects them.
- A build finished before this update has no Plan to copy, except a village building and a player's own build of an unchanged Plan that came with the game.
- A copy of a player's design shows a two-word name, not the name its maker typed, and a second design can draw the same two words (there are 256 names). A village building's copy keeps its own name.
- If the stamp suggests a matching Master, tap **Compare drawings** before you confirm. The Master is on the left and the new building on the right. **Turn both** to look behind a wall. Choose **Layers** and move up or down to see which blocks changed on each floor. Cancel leaves the paper where it is.
- If you want a new drawing to carry the history of a matching Master, leave that Master in the same bag slot until you confirm the new drawing. Swapping it out clears the suggestion, even if the replacement looks the same.
- A plaque's copy is never a Master, so it cannot be the parent of a Save As (a copy from a [Library](great-works.md#the-library) can be picked as the starting point of a new drawing), and a Vendor Block's direct Master listing refuses it. A Vendor Block switched from Licence mode to Master mode with a Plan that is not a Master in its slot still lists it as a Master, as it does today.
- A world keeps about 12 MiB of different designs (a little more when builds begun before the update, builds begun while hosting with `--no-lend`, or villages take it past), and a build that would pass it cannot start until some design has no plaque and no build left. A design whose own history has passed 1 MiB cannot be built at all.
- In the browser only the first player takes copies. A Spectator cannot take a copy. The plaque window uses A and B on a controller.
- After a crash in the middle of a save, a plaque that was replaced at the same cell since the last whole save can give the older Plan until it is rebuilt, or, when it is the plaque's own chunk that was not written, can have no Plan or the newer build's.
- While you host with `--no-lend` (an old option for running a second copy of the world), the world's Plan keep sleeps: no copy is taken, a build finished then has no Plan to copy afterwards either, and a plaque broken or replaced then keeps its old Plan until its ground is loaded again without the option.
- A world file can be at most 64 MiB, the most a world can be opened with. On the desktop app, a save that would pass it is refused before anything is written: "This world is too big to save: … Nothing was written. Your last save is safe." A bag full of copies of one very large design can take a world there on its own.
- The browser keeps the body of every Plan you have held, copies as well as your own captures, in its Plan cache on your device. It does not shrink it.
- The kept Plans belong to the world. If you give a world to someone as a file, they go with it, washed, with no name in them. When the game opens or imports a world it drops any kept Plan that has a person's name or a typed title in it, so such a Plan is never handed out, and exporting a world is refused while a kept Plan names someone.

## Your name on a Plan file

A Plan you save to a file carries no name: only its blocks, its two-word name and its maker's mark. If you drew it,
you can put **your own name** on the file, so whoever opens it sees who drew it.

- Hold the Plan and right-click to open its inspect window, then press **Save to file with my name**. You see it
  only on a Plan you captured yourself while signed in, signed in now as that same player, on the desktop app as
  the first player at the computer, in a world on your own computer (not while joined to a friend's).
- The game says "Check your phone to put your name on this Plan." Say yes on your phone within 2 minutes, then
  choose where to save the file.
- Whoever opens the file at a Drafting Table (**Open a Plan file**) sees "Opened from a Plan file. Drawn by …", with the name they have
  for you in their own friends list, or the start of your address if they don't have you.
- Only your name travels, never a name you typed for the Plan.
- Putting your name on Plans needs a grown-up's yes on this computer (an admin's "put a name on Plans that leave a
  world"). On a computer with no admin nobody can give that yes. Until it's given the game says "Putting your name
  on Plans needs a grown-up's yes on this computer." A plain **Save to file** needs no yes, unless a grown-up has turned sending Plans out to files off.
- If you paired your phone before this update, the game says "Your name wasn't put on it. If you paired your phone
  before names could travel, sign out and pair again." Sign out and pair again once.
- A game older than this update can't open a file with a name on it.
- The name is shown when the file is opened. The Plan you then hold carries its mark as before, not the name, so
  saving it again from someone else's game writes no name.

## See also

- **[Build Schematics](build-schematics.md)** — capture, develop and build a Plan, and read the plaque.
- **[Who Built It](who-built-it.md)** — the credit line and the build counts.
- **[Places and the Turn](places.md)** — where Wood is plentiful, and why a copy is "Free here".
- **[Split-screen](split-screen.md)** — each player's own controller.
