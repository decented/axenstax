# Host your own Axe'n'Stax server

You don't need our servers to play together. Axe'n'Stax is **self-hostable** — you
can run your own server on a spare computer, a little home server (NAS), or a cheap
cloud box, and invite whoever you like. **Your world, your rules.**

This is the short version of what it is and why you'd want it. When you're ready to
do it, the **[Run Your Own Server](dedicated-server.md)** page has the exact steps,
and the **[Operator Console](operator-console.md)** page covers managing it.

---

## Why run your own?

- **Play with friends and family** — one shared world that everyone joins with the
  desktop app. (The browser version is an offline sandbox and cannot join: see "The
  web version" below.)
- **You own it.** The world saves live on *your* machine. Nothing phones home, and
  no one can take it away or change the rules on you.
- **You set the rules.** Who can join (open, invite-only, or sign-in-required),
  the game mode, the name, the privacy posture — all yours to decide.
- **It's a great thing to learn.** Running your own server is real, hands-on
  ownership — the same idea as running your own website or your own wallet.

> **Just playing with a friend in another house?** (New — if it doesn't punch
> through on your router, a dedicated server below is the fallback.) You don't
> need any of this —
> no Docker, no box that has to stay on. In the desktop app, pick **Host online**
> and share your Signet persona npub (or a one-off invite link) with your friend;
> they add you as a contact or open the link, and the two apps find each other and
> connect directly. Nostr relays only carry that one-time connection setup, never
> any game traffic. Admission is automatic for a contact at Kin or Kith, or for
> whoever is holding your live invite — everyone else gets silence, not an error.
> See [Play with a friend online](../player-guide/play-with-a-friend-online.md).
> Run a dedicated server (below) when you want a world that stays up whether or
> not you're playing, or that more than a couple of friends can drop into.

---

## What you need

- **A computer that stays on** while people are playing — a spare laptop/PC, a NAS
  (Synology, QNAP, a Raspberry Pi), or a small cloud server (VPS).
- **[Docker](https://docs.docker.com/get-docker/)** installed on it. That's the
  only thing you install — Docker fetches everything else.
- **Players on the same network** (home/LAN) can join straight away. To let people
  join **over the internet**, you'll either forward a port on your router or use a
  cloud box with a domain name — the [Run Your Own Server](dedicated-server.md) page
  walks through both.

That's it. No game files to compile, no command-line wrangling beyond a couple of
copy-paste commands.

---

## How it works, in one picture

One small Docker container runs **two things behind one secure web address**:

- the **game server** — the real, authoritative world (blocks, mobs, carts, economy,
  saves), running without a screen;
- a **web front** that carries the connection for the app, so the security
  certificate is checked once and reused.

Players open **Play together** in the desktop app and, under **Join a game**, point it at your box, by its
address or, better, by the address your operator key names. A remote server needs a
publicly trusted certificate: see [Run Your Own Server](dedicated-server.md).

### The web version

The browser version of the game is an anonymous, offline sandbox. It has **no
network join**: no "Join a game", and nothing that opens your server's address from a
page. The reason is plain. A keyless join is only allowed on a local network, and a
browser cannot tell a local server from a stranger's server on the same web address.
So the browser build leaves joining out altogether, and so it carries none of the
machine admin code either (the household's records are native files).

This is checked, not just intended. `tools/smoke/forbidden-symbol.mjs` scans the
built web bundle and fails if it holds any of: `admin.json`, `grants.json`,
`admin_session.json`, `/etc/axenstax`, or the strings only the old browser join
carried (`AXENSTAX_DEDICATED_WS`, its auto-join log line, and the browser's
`WebSocket::new(`). The same script already keeps chat, the room plug and the
feedback channel out of the web build.

The dedicated server's Docker image follows the same rule: it ships no browser
client. A browser at the server's address sees one static page that says "Join this
server from the Axe'n'Stax desktop app." Players join a dedicated server from the
desktop app, over `ws://` or `wss://`.

---

## Getting started

1. **[Run Your Own Server](dedicated-server.md)** — install + start it, and get
   people joining (home network, then over the internet).
2. **[Operator Console](operator-console.md)** — a small web page where you sign in
   with your own identity to manage who can join, the server's name and limits, and
   privacy — no command line.
3. **[Household controls](household-controls.md)** — for whoever looks after a
   computer the game runs on: where the admin records live, how to reset them, and
   where the controls stop.

## Letting people find your server (optional)

A self-hosted server is **unlisted by default**: nobody can look it up, and
Axe'n'Stax runs no directory of servers. If you want players to be able to
resolve your server by its operator npub, you can announce it yourself:

- Start the server with `--announce` (or set `AXENSTAX_ANNOUNCE=1`). It needs a
  public address (`--public-host`, or your domain), and it must be provisioned,
  because only a provisioned server can sign its card.
- The server then publishes a signed **Server Card** (name, address and player
  limit) to Nostr relays when it starts, and again about every five minutes. The
  relays default to the public discovery relays; set `--card-relays` (or
  `AXENSTAX_CARD_RELAYS`, a comma-separated list) to choose your own.
- You can also switch announcing on or off from the Operator Console's Server
  page. Turning it off withdraws the card.

The card is published by your server, to relays you can see and change. Nothing
is announced unless you ask for it.

---

## Good to know (alpha honesty)

This is early. Today a self-hosted server is a **single shared world**, players must
be **signed in** to join by default (you can open it to guests), and a couple of
multiplayer pieces are still being wired up
(listed at the bottom of the [Run Your Own Server](dedicated-server.md) page). It's
real and it works — just know it's a moving target while we're in alpha.
