# Household controls: the reference for whoever looks after a computer

This page is for the person who looks after the computer Axe'n'Stax runs on. It covers where the controls are kept, how to reset them, and where they stop. The player-facing page is [For grown-ups](../player-guide/for-grown-ups.md). That page never gives the reset steps. They are here, and in the safeguarding spec (`docs/superpowers/specs/2026-11-15-between-worlds-and-safeguarding.md` §7.3 and §7.10), only.

Native app only. The code is compiled out of the web build, and `tools/smoke/forbidden-symbol.mjs` fails if a built web bundle holds any of the file names below (`admin.json`, `grants.json`, `admin_session.json`, `/etc/axenstax`). The web build also has no network join: a browser cannot tell a local server from a stranger's on the same web address.

The controls are for the grown-up who sets them up. They are not a promise that a child is safe. Read "Where it stops" before relying on them.

---

## What an admin is

An **admin** is a Signet persona that signed a claim saying it looks after Axe'n'Stax on this computer. The first persona to sign in on a computer with no admin can make that claim. Until someone does, the game works as it always did, and no step up is offered to anyone.

Once there is an admin:

- A new persona cannot sign in until an admin says yes.
- A player who is not an admin plays online only with contacts an admin has approved, one approval per contact. The admin can switch "New contacts need my yes" off. That switch is itself a signed record.
- Each step up is its own line, off until an admin signs for it: naming a Plan that leaves a world, travel and letters beyond contacts, and play on the local network. Typed chat with people who are not contacts has no line yet.
- An admin can turn things off for one player or the whole computer: play in other people's worlds, host for others, railway travel, bring Plans in from files, send Plans out to files, typed chat, the Grown-up panel, and guests.
- Admins sign over a separate **permissions pairing** with their signer. It is QR only. A pasted `bunker://` address cannot carry the list of kinds the pairing may sign, so it is refused. On a computer with an admin, player sign-in is QR only too.

The game holds no age, no date of birth and no record of whose child anyone is. It asks "who signed this?", never "is this a child?".

---

## Where the records live

| File | What it holds |
|---|---|
| `<data root>/profile/admin.json` | The admin records: claims, added and removed admins, the approval switch, each admin's "admins I know" list. Version 2: each row is `{seq, event}`. |
| `<data root>/profile/grants.json` | Grants, revokes, approvals and limits, in the same row shape. The sequence number is shared with `admin.json`, so the two fold in the order they were accepted. |
| `<data root>/profile/admin_session.json` | The permissions pairing's session. Separate from the player's sign-in. |
| `<data root>/profile/household.lock` | A lock file. Two copies of the game cannot write the records at the same moment. |
| `/etc/axenstax/admin.json` (Linux) | The optional **whole-computer record**. Read before the per-user one. |
| `%ProgramData%\axenstax\admin.json` (Windows) | The same, on Windows. See "Windows" below. |

The data root is `AXENSTAX_DATA_DIR` if set. Otherwise it is `$XDG_DATA_HOME/axenstax` or `~/.local/share/axenstax` on Linux, `~/Library/Application Support/axenstax` on macOS, and `%APPDATA%\axenstax` on Windows.

Each record is signed by an admin's signer, uses its own record kind (27424) and is never published to a relay. A record carries a commitment to this install, not the install id itself: HMAC-SHA256 of the id with the text "axenstax-household-v1". Records are applied in the order they were accepted, not by their time stamps.

### The whole-computer record

The game reads this record and does not write it. There is no button for it yet. When the file exists, the game uses it and ignores the per-user admin record. A child's own account cannot change a file in `/etc`, so this is the only place a reset by the child is stopped.

To make one, an administrator of the computer copies the per-user `admin.json` as it stands to the system path. Copy the whole file. Do not trim or rewrite it by hand: a file in the wrong shape locks the household (see below), and a rewrite that drops an admin's rows also drops that admin's revokes and limits, which loosens the controls. To remove an admin, sign an `admin-remove` from the admin page.

Where the system has no such place (Android, macOS), there is no whole-computer record.

---

## Resetting the admin

Use this if a signer or a phone is lost, so nobody can sign for the computer.

1. Close the game.
2. If a whole-computer record exists, the computer's administrator removes it (on Linux, `/etc/axenstax/admin.json`, with the system's own privilege prompt).
3. If there is no whole-computer record, remove `profile/admin.json` from the data root.
4. For a clean start, remove `profile/grants.json` too. It holds only what the old admin signed.
5. Start the game. The computer is back to "no admin" and the ordinary defaults. The next persona to claim becomes the admin.

The admin page and the For grown-ups page say only: "If you lose your signer, whoever administers this computer can reset the game's admin."

### A household the game cannot read

If `admin.json` or the whole-computer record cannot be read, or is in the wrong shape, the game does not guess. The household is **locked**: nobody is an admin, nobody is approved, and no record is written. A `grants.json` that cannot be read, or that holds a damaged row, means every limit is on and no grants count. The files are never written over. Fix or remove the file as above.

While the household is locked, nobody is signed in on that computer. The saved sign-in files are kept, so a player does not have to pair again once the file is fixed.

---

## Where it stops

This list is for you. It is not on any player-facing page.

- **A machine nobody has set up.** Any player with a persona of their own can claim admin on a computer that has none. The control for that is the computer's own administrator account. On a phone, it is the device's own controls.
- **No whole-computer record.** The admin record then sits in the game's own per-user data. Whoever can change that data can reset the admin. So can a game started with a different `AXENSTAX_DATA_DIR`: it reads a different profile folder, which has no admin. Only the whole-computer record is read from a fixed place. A phone has no such lock.
- **A signer set to always allow.** An admin whose signer is set to always allow the permissions pairing has switched the asking off. Admins are advised to choose "ask me each time" unless they are the only person using the computer.
- **Restoring an older file.** Someone who can write the profile folder can put back an older `grants.json`, from before a revoke, and the revoked grant counts again. The game does not defend against files being replaced by an account that owns them.
- **An edited session file.** The permissions session file records which kinds the signer was asked for, and an edited file can claim a scope. The signer still refuses any kind it was not actually granted when it paired.
- **No join proves who is hosting yet.** The proof that a live host is the persona it claims is a separate project, "join proof". Until it lands, a join with no proven host (a room code, an unpinned address, a Keep) is refused for a non-admin on a computer with an admin, and works as before elsewhere. Where the game already verifies the host's persona (a contact or invite join), that persona must be one of the player's approved contacts. Play on the local network is a switch for the whole computer, enforced at the host's door, not by checking a peer's address.
- **Windows.** The whole-computer folder is taken from the `ProgramData` environment variable the game was started with, not from the operating system. A process started with a changed variable reads a different folder. Windows is not built now. This is fixed before it ships.
- **A modified build ignores all of it.** Control of what is installed belongs to whoever looks after the computer.

Typed chat is also held down by an old local file, `~/.config/axenstax/guardian-policy.json`. The file can only lower a player's chat level, never raise it. Between the file and the household's chat limit, the tighter one wins.

---

## A remote server needs a publicly trusted certificate

If players reach a dedicated server over the internet with `wss://`, the server needs a publicly trusted certificate. The app checks a server's certificate against the standard public authorities and refuses a self-signed one. See [Run Your Own Server](dedicated-server.md).
