# Play with a friend online

You can host a world on your own computer and let a friend in another house
join it. Your computer is the server. Nothing runs on ours.

> This is a **brand-new** feature. It's built and tested, but every router is
> different, and it hasn't yet been tried across two real houses by the team.
> If it doesn't work for you and your friend, tell Staxolottle what happened —
> that's exactly the feedback that gets it fixed.

## What you both need

- The **desktop app** (this doesn't work in the browser).
- To be **signed in** with your Signet persona, on both computers.
- To be **online at the same time** — you're calling each other, so you both
  have to pick up.

## Hosting

1. In the lobby, find your world and press **Host online**.
2. The game copies an **invite link** to your clipboard. Send it to your friend
   however you normally talk to them.
3. That's it — you're hosting. Type `/online` in the game any time to see the
   link again, or `/online copy` to copy it.

An invite lets in **the first person who uses it**, into this world only. Send it
to the person you mean, and only them: whoever uses it first owns it. They can come
back with it if they drop out, and once they have used it, nobody else can get in with
it. The link works for two days. Someone it has let in can stay until you stop hosting
or block them. It doesn't make them your friend, and it doesn't work for your other
worlds.

If you hand the world to someone else to host, that host starts with no record of who
used a link, so on their machine the first person to use it is the one it lets in.

Want to invite someone else? Type `/online copy` for a new link once the first one
has been used. Nobody new can use the old link, but the person it let in still can.

### "Friends outside your home probably can't reach you"

If you see this, your router isn't letting people in. Turn on **UPnP** in your
router settings and host again. (It's usually under "Advanced", "NAT", or
"Port forwarding".) Your friends on the same wifi can still join either way.

## Joining

**With an invite link:**

1. Lobby → **Friends & servers** → **Add a friend**.
2. Paste the link, press **Add**. The game calls them straight away.

Keep the link: it gets you back into that world if you drop out, until it expires.
Using one doesn't add anybody to your friends list.

**With a friend in your list:** press **Join** next to their name whenever they're
hosting. If the game says they haven't played online with you yet, join once with an
invite link from them. After that, **Join** works with no link.

## Ride a rail line to your friend's world

Two friends who each host their own world can join the two with a **Gate**: an arch
over a track. You ride a cart through your arch and roll out of your friend's. It
is a quicker way to make the same join as **Join** in your friends list, and it
needs the same things.

**What you both need first**

- Everything above: the desktop app, signed in, and both online with a world open.
- Each of you is in the other's friends list at **Kin** or **Kith**.
- Each of you has joined the other's world once already, in each direction (an
  invite link counts), so your game knows how to reach them. If it doesn't, the
  lamp is red and says "Visit them once by invite first, then the line opens."
- Your "Your relays" lists (Settings → Online) share at least one relay.
- Each of you leaves an **empty cart** at the start of your own run-up. You arrive
  on foot with no cart, so that cart is how you ride home.
- If a grown-up runs your computer, they must have said yes to this friend, and must not have turned railway travel off.

**Build your arch**

1. Craft a **Gate Arch** at a workbench: cobblestone down both sides, an iron ingot
   on top and a **Track** at the bottom (`C I C / C . C / C T C`). Craft a **Signal
   Lamp** in your hand grid: glass over a torch.
2. Lay **16 or more straight, flat Track** cells ending at a buffer cell of Track
   with nothing beyond it. Put the Signal Lamp beside the track cell at the far
   end, at least 16 cells from the arch. That cell is where your rides start.
3. Over the buffer cell, build a frame three blocks wide and four tall out of
   full blocks. Keep the two cells above the buffer clear, and put the Gate Arch
   at the top in the middle.
4. Use the arch. **Set a line** lists your Kin and Kith friends; pick the one it
   should run to. Your friend does the same in their world, pointing back at you.

A world has **one working arch**. Any other arch stays dark, and says
"One line runs from here. A Station lets a place hold more."

A place that has raised **the Station** (a Great Work, see [Great Works](great-works.md#the-station))
runs **4 more** arches inside the place (2 more for a lesser Station), each its own line to
its own friend. The first arch you ever gave a line still works wherever it stands. The extra
arches work while the Station stands and the place is lively; in a quiet place only the first runs.

**Riding the line**

- Get in your cart at the lamp's end of the run-up and ride all the way into the
  arch. Walking through does nothing, and neither does an empty cart or a ride that
  starts fewer than 16 cells from the arch.
- Your lamp shows **green** when you can ride out now and **red** when you can't.
  Green doesn't promise your friend is there. You can't ride out while other
  players are in your world, or with a second player on your screen.
- Your world is saved and you travel. You arrive in a cart rolling out of your friend's arch.
  **Nothing from your inventory comes with you.** In their world you have what you
  had there before, or a new player's start.
- To come home, ride through the arch that points back at you (this still works if
  you closed the game while away). Your own world opens again on your computer, not
  hosted, and you roll out of your own arch in a cart. Press **Host online** if you want
  friends back in.
- If the line closes, the Travelling screen says why. **Go back** reopens your
  world; **Close** leaves it in your world list. Your world is already saved.

If your friend's arch doesn't point at you, or you aren't their Kin or Kith, you
get "There's no line from them to you." and nothing else.

**Riding on from a friend's world.** When you're visiting and their arch points at
someone who is also your own Kin or Kith friend, its lamp shows green for you: ride
through and you go on to that friend's world (their arch must point back at the world
you came from). Red means "You don't know anyone down this line." If that line closes,
you're back in your world list.

**Letters**

A letter lets someone ride into your world for 30 days, even though they aren't your
Kin or Kith. Say a friend of a friend came in once with an invite link, and you'd like
them to be able to come back by rail:

- While they're in your world, use your arch. Under **Letters**, press **Write a letter
  to** their name. The letter lasts 30 days. Writing another one starts the 30 days again.
- Now **Set a line** lists them too, so your arch can point at them, and they can ride in
  from their own arch.
- **Tear up** ends a letter at once. If they're in your world when you do, they're sent out.
- A letter stays in your world's folder on your computer. It isn't sent anywhere, and
  your other worlds don't see it.
- Writing letters needs a grown-up's yes on this computer (an admin's "travel and send
  letters beyond contacts"). Until an admin gives it, the arch says "Writing letters
  needs a grown-up's yes on this computer." Tearing up always works.

## Your address

At the top of the Friends column is **your address** — an `npub`, with a QR code
and a **Copy** button. Give it to a friend so they can invite you. It's just an
address; nobody can do anything with it except invite you.

## If it doesn't work

| What you see | What to do |
|---|---|
| *"… didn't answer. Are they online with the world open?"* | They need the game open with the world hosted. Ask them. |
| *"Couldn't reach …'s world."* | Their router needs UPnP turned on. Ask them to check Settings → Online. |
| *"You're on different versions."* | One of you needs to update the game. |
| *"…'s world is full."* | Wait for a space. |

## Who can join

Only people in your friends list at **Kin** or **Kith**, the one person each
invite link has let in, and anyone holding one of this world's letters. Everyone else gets nothing at all — the game doesn't even
answer them, so a stranger can't tell whether you're there.

## What the relays see

Setting up a connection uses public Nostr relays for a few messages. They carry
**only** the setup handshake. The contents of those messages (the addresses your
two computers use to reach each other) are encrypted, so a relay can't read
them. A relay can still see your **IP address**, which keys each message is
addressed to (an install key your game makes for this, not your Signet public
key), and **when** you check for messages. It never sees what world you're
playing.

Once you're connected, the game goes **straight** between your two computers,
which means **you and your friend can see each other's IP addresses**. Only
play with people you trust. You can change which relays are used in
Settings → Online.
