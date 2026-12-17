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
  On an Android phone, where Signet is on the same phone and there is nothing
  to scan the code with, open **Trouble scanning? Paste a bunker:// link**,
  tap the box and paste the link Signet gives you, then **Connect with link**.
  (On a computer with a grown-up admin, sign-in is by scanning only.)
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

Handing a world over needs at least one relay on the internet. The other player's game
never checks a relay on a private network (one at home, on your wifi, or on an address
such as `192.168.…` or `.local`) for a handover, so if every relay in your list is like
that, the game tells you before anything is sent: add a relay on the internet in
Settings → Online, then send a new invite. A world that was already waiting to arrive
over such relays says "This handover can't be checked: its relays are on a private
network." It stays where it is, unchanged.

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
over a track. You ride a cart through your arch and roll out of your friend's, and
ride back through theirs to come home. It needs everything above, and each of you in
the other's friends list at **Kin** or **Kith**. A **letter** lets someone who isn't
your Kin or Kith come into one of your worlds for 30 days. How to build the arch, ride
out, come home and write letters: **[The railway between worlds](the-railway.md)**.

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
