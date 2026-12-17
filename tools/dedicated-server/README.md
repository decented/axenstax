# Axe'n'Stax Dedicated Server (Docker)

A self-hostable multiplayer server. **Players join from the Axe'n'Stax desktop
app.** The web build joins no server (the web rule), so a browser at the server's
address sees only a static page that says to use the desktop app. The server
speaks **WebSocket** for the desktop app's `ws://` / `wss://` joins.

One container runs two things behind one HTTPS origin:

- the **headless game server** (`axenstax-engine --server`) — a headless,
  GPU-free world server that currently simulates mobs, carts and
  persistence, among other things. It is **not yet the full authoritative simulation**: it does
  **not currently tick pistons, hoppers, kegs, dispensers or crops**, and
  inventory and combat are **not yet server-authoritative** (a fix for the block
  ticks is in progress);
- a **Caddy front** that serves that static page (no script, no wasm) and
  reverse-proxies the game socket, so the self-signed cert is trusted once and
  reused for `wss`.

```
                       ┌──────────── one container ────────────┐
 https://BOX:8443  ───▶│ Caddy :8443  /      → static page       │
                       │              /ws     → 127.0.0.1:6767   │
 ws://BOX:6767     ───────────────────────────▶ engine --server │
                       │                         /worlds (volume)│
                       └───────────────────────────────────────┘
```

> **Security note.** The plain `ws://BOX:6767` quick-start socket is unencrypted.
> Everything on it travels in clear text: the sign-in event a player sends when
> joining, their npub, chat, and every game message. Nothing ties the messages after
> the signed join to that join, so anyone on the network path can read them, and
> can also change or inject them for that player's session. Use it only on a network
> you trust. With a real domain (`AXENSTAX_DOMAIN`, below) players join
> `wss://<domain>/ws` over the certificate Caddy fetches; then remove the `6767`
> line from `docker-compose.yml`. On a box with only the self-signed certificate,
> players can still join encrypted by pinning it: `wss://BOX:8443/ws#cert=<sha256>`
> (see "The self-signed certificate" below).

> **Protocol version.** The published `latest` image predates protocol v64 (the
> current `PROTOCOL_VERSION`). Build from source (`./build.sh`) until it is
> republished.

## Quick start

There are two compose files:

- **`docker-compose.yml`** — the END-USER file: pulls prebuilt images from GHCR.
  Only Docker required, no source/toolchain.
- **`docker-compose.build.yml`** — the developer/CI file: builds the images from
  source (host-compiled binary + bundle via `build.sh`), tagging them with the same
  GHCR names so the pull file reuses them.

```bash
# A. Run a published image (end users) — needs only Docker:
cd tools/dedicated-server
docker compose up -d              # pulls ghcr.io/decented/axenstax-{server,operator-console}

# B. Build from source (developers) — needs Rust on the host:
./build.sh                        # cargo + docker compose -f docker-compose.build.yml build
docker compose up -d              # finds the locally-built image, runs it (no pull)

# Give it the address players use (it won't start the game server without one):
#    the setup wizard at https://<this-box-ip>:8443/admin asks, or set
#    AXENSTAX_PUBLIC_HOST in the compose file. A LAN IP is fine at home.

# Then, from any machine on the same network:
#    Desktop app →  Join  ws://<this-box-ip>:6767
#    (A browser at https://<this-box-ip>:8443 sees only a page saying so.)
```

Find `<this-box-ip>` with `ip -4 addr` / `hostname -I` (e.g. `192.168.1.20`).

> The published images are **public on GHCR** (`ghcr.io/decented/axenstax-server` +
> `…-operator-console`), so path **A** needs only Docker. They're rebuilt by
> `.github/workflows/publish-server-image.yml` (manual dispatch). Path **B** is only
> needed to build from source.

## First-run setup wizard

On a **fresh box** the server doesn't jump straight into a default world. Instead it
comes up in **setup mode**: Caddy and the Operator Console (`/admin`) are live, but the
game engine **waits** until you finish a short setup wizard. This lets your first choice
— *what kind of place is this?* (**Gallery / Creative / Survival / Adventure**) — apply
to the very first world, with no throwaway default to undo.

1. In `docker-compose.yml`, set `CONSOLE_PUBLIC_ORIGIN` under `axenstax-console` to the
   address you will open the console at (for example `https://192.168.1.20:8443`), or
   plan to open it from the box itself at `https://localhost:8443/admin`. Then
   `docker compose up -d` and open **`https://<box>:8443/admin`**.
2. Sign in with your operator npub (signet-login / mySignet — see *Operator Console
   access* below). The owner npub is the one established when the box was provisioned.
3. The wizard walks you through a few simple questions (kind of place, name, the address
   players use, who can join, a couple of toggles) and presses **Create**. The engine then boots into the
   world you chose.

The wizard is **re-runnable** any time from the console (Identity panel → *Re-run setup
wizard*). Re-running and changing the kind of place starts a **fresh** world; the old
one is **archived** (renamed `…​.archived-<timestamp>` on the volume), never deleted.

Skipping is possible (a small link) but discouraged — the box then boots on the compose
defaults and the dashboard keeps a "finish setup" reminder. To bypass the gate entirely
(headless / CI), set **`AXENSTAX_SKIP_WIZARD=1`**. Either way the engine still needs an
address: with none in compose (`AXENSTAX_PUBLIC_HOST` / `AXENSTAX_DOMAIN`) it waits, the
log says so, and the dashboard asks for one.

Design: `docs/superpowers/specs/2026-06-21-server-setup-wizard-design.md`.

## How clients join

> **Sign-in is required by default** (since 2026-10-06): only players with a
> verified Signet identity may join. Start the server with `--allow-guests`
> (or set `AXENSTAX_ALLOW_GUESTS=1`) to admit anonymous guests too.

- **Desktop app:** in the lobby choose **Join Game** and enter `ws://BOX:6767`
  (the native Join dialog accepts `ws://`/`wss://` URLs as well as the legacy
  `ip:port` QUIC form).
- **Browser:** opening `https://BOX:8443` shows only a page that says "Join this
  server from the Axe'n'Stax desktop app." The web build joins no server
  (the web rule), so there is no browser client and no browser auto-join.

### Public address (required)

Since protocol v66 every WebSocket join is signed for the address the player
dialled (`axenstax-join:ws-host:<host[:port]>`). The server refuses joins signed
for anything but its public address(es), so another server can't pass a player's
sign-in on to yours and join as them. **It won't boot without one, and there is no
switch to turn this off:** started directly it exits and says what to set; under
this image it waits with the console up. A LAN IP or `localhost` is a valid value:

```yaml
      AXENSTAX_PUBLIC_HOST: "play.example.org"   # or --public-host (repeatable)
```

`AXENSTAX_DOMAIN` is added to the list automatically. An entry without a port
covers the default ports (`wss://host/ws` on 443, `ws://host` on 80), the
server's own WebSocket port (`ws://host:6767`) and 8443 (`wss://host:8443/ws`);
any other port is refused, so a relay listening on another port of your name
can't pass. `host:port` covers that port only; if you serve on a port that is
none of those, list it (`play.example.org:9000`). The scheme is not part of what
is signed: a `:443` entry also admits a plaintext `ws://host` join on port 80,
and `:80` also admits `wss://host`. List every address players use: a join by any other address is refused with a
generic "this server expects to be reached at its public address" (the refusal
never says which addresses the server is configured with; the server's own log
does). A malformed entry stops the server at start-up.

**LAN addresses are not relay-protected.** You can list a LAN IP (`192.168.x.x`,
`10.x.x.x`, `172.16-31.x.x`), a CGNAT / link-local / loopback / IPv6 ULA address,
or a `.local` / `.lan` / `.home.arpa` / single-label name, and LAN joins keep
working (the server is WebSocket-only). But such an address is not unique to your
server: a hostile machine on a player's own network can hold the same address,
get that player to sign a join for it, and replay it to your public endpoint. The
start-up log says `not relay-protected: <entry> is not unique to this server` for
each. For full protection list only a public domain or public IP, and have
players use that address. **Upgrading:** if you already set
`AXENSTAX_PUBLIC_HOST` or `AXENSTAX_DOMAIN`, the check is now on — add any other
address your players use (a LAN IP works, with the caveat above). If your existing
value carries a port (older docs said `host:port`), drop the port or add the bare
host too: a `host:6767` entry admits only `ws://host:6767`, not the Caddy `wss://`
paths. Operator tools still need a direct QUIC connection. Details:
`docs/operators/dedicated-server.md`, Spec 04 §1.8.1.

## Configuration (env in `docker-compose.yml`)

| Var | Default | Meaning |
|-----|---------|---------|
| `AXENSTAX_WORLD` | `server-world` | World folder name (under the volume) |
| `AXENSTAX_GAMEMODE` | `survival` | `survival` \| `creative` \| `adventure` |
| `AXENSTAX_MAX_PLAYERS` | `8` | Max concurrent remote players |
| `AXENSTAX_SERVER_NAME` | `Axe'n'Stax Server` | Display name |
| `AXENSTAX_WS_PORT` | `6767` | Native WebSocket game port ("STAX"/"6-7") |
| `AXENSTAX_AUTOSAVE_SECS` | `60` | Autosave interval |
| `AXENSTAX_SIM_DISTANCE` (or `--sim-distance`) | `8` | Radius, in 16-block columns, the server keeps loaded and simulated around each connected player and the world spawn (2–16). Higher = more RAM and CPU per player |
| `AXENSTAX_CHUNK_SYNC` (or `--chunk-sync`) | `touched` | Which chunks the server sends each player, out to the player's render distance (at most the sim distance), so everyone stands on the server's real world. `touched` = only the areas that differ from the world's generated terrain (anything built, dug or changed); the game makes the rest itself from the world's seed, so joining costs a fraction of the bandwidth. A player whose game version generates terrain differently always gets everything, and so, for the rest of their visit, does a player whose game turns out to generate an area differently anyway (the server logs a warning: please report it). `all` = send every chunk to everyone (more bandwidth; for a player whose terrain looks wrong) |
| `AXENSTAX_SEED` | _(random)_ | Fixed terrain seed for a **new** world |
| `AXENSTAX_SKIP_WIZARD` | `0` | `1` ⇒ skip the first-run setup gate and boot on these defaults. It still needs `AXENSTAX_PUBLIC_HOST` or `AXENSTAX_DOMAIN`, or it waits for one |

> Note: with the first-run wizard active (default), the values above are **starting
> defaults** — the setup wizard (and the console) override most of them
> (game mode, name, access, showcase) via `.identity/server.env`, which the engine
> sources at boot.

Worlds persist on the `axenstax-worlds` volume and are saved on autosave + on
graceful `docker stop`. SIGTERM and SIGHUP stop the server with a save, unless it was
started under `nohup` (which keeps SIGHUP ignored). The compose files set
`stop_grace_period: 120s` so the final save of a large world isn't cut short.

## Verified operator identity (optional)

A server can carry a **verifiable operator identity** rooted in a NIP-46 **bunker**
signer (**Amber, nsec.app, or Heartwood**). The server holds a disposable runtime
key; your signer signs a one-time, time-bounded **attestation** over it, and players
verify the chain `server key → attestation → your npub`. Your real key never touches
the box. This is **optional and additive** — without it the server runs anonymously
exactly as above.

Pair once (interactive — approve in your signer):

```bash
docker compose run --rm --entrypoint axenstax-engine axenstax-server --pair-server
# Scan the printed QR (or paste the nostrconnect:// URI) into your signer,
# approve, and the signed attestation is stored on the worlds volume.
```

> ⚠️ **Two gotchas:**
> 1. The `--entrypoint axenstax-engine` override is **required** — the image
>    entrypoint ignores extra args and would otherwise just boot a *second* server
>    on your world volume instead of pairing.
> 2. Your signer must be a NIP-46 **bunker** that can *accept* a pasted/scanned
>    `nostrconnect://` link. **mySignet.app cannot do this pairing** — it's a
>    redirect/sign-in signer with no "connect an app via nostrconnect" entry point
>    (tracked upstream, not yet fixed). Use **Amber / nsec.app / Heartwood**.
>    If you only want to gate the **Operator Console** (`/admin`), you don't need a
>    bunker at all — see "Operator Console access" below.

Then print the connect-string to share with players (carries your npub):

```bash
docker compose run --rm --entrypoint axenstax-engine axenstax-server --show-connect
#  axenstax://<host>:6767#op=npub1...
```

Renew before the delegation expires (silent — reuses the stored session):

```bash
docker compose run --rm --entrypoint axenstax-engine axenstax-server --refresh-delegation
```

Identity configuration (env in `docker-compose.yml`):

| Var | Default | Meaning |
|-----|---------|---------|
| `AXENSTAX_REQUIRE_VERIFIED` | `0` | `1` ⇒ refuse to start without a valid, non-expired attestation |
| `AXENSTAX_PAIR_RELAY` | `wss://relay.damus.io` | public relay used for the NIP-46 pairing round-trip (`--pair-relay` on the CLI); also the default `AXENSTAX_ADMIN_RELAY` |
| `AXENSTAX_PUBLIC_HOST` | _(unset; required unless `AXENSTAX_DOMAIN` is set)_ | Public host name(s)/IP(s), comma-separated (`--public-host`, repeatable). The first is advertised in the connect-string as `axenstax://<host>:<ws port>`; all are the addresses WebSocket joins must be signed for (see "Public address") |
| `AXENSTAX_DELEGATION_DAYS` | `90` | validity window minted at pairing time |

A bare `ws://host:6767` join stays anonymous; a connect-string with `#op=npub…`
makes the client verify the server against that operator. Attestation event kind
`30420` is provisional (pending registration in `forgesworn/nips`).

### Operator Console access (`/admin`)

**Where you can sign in.** The sign-in event names the page that asked for it, and the
console accepts it only for an address it was configured with, never for whatever
address the request claims (otherwise a page someone else controls could collect a
sign-in and replay it here). The accepted addresses are:

- `CONSOLE_PUBLIC_ORIGIN` on the console service — a comma list of origins exactly as
  your browser's address bar shows them, e.g. `https://192.168.1.20:8443,https://box.lan:8443`;
- `https://<AXENSTAX_DOMAIN>` when the console service is given `AXENSTAX_DOMAIN`;
- `https://<address>:8443` and `https://<address>` for each address players use, once
  the setup wizard (or *Public address*) has recorded it;
- `https://localhost:8443` and `https://127.0.0.1:8443` (the box itself, or an SSH
  tunnel), and `http://localhost:8101` for local development.

A sign-in from anywhere else is refused with `origin-mismatch`; the sign-in page lists
the addresses it accepts. Request bodies under `/admin` are capped before the console
reads them (64 KiB for forms, 12 MiB for a studio image, 64 MiB for a world publish),
by Caddy and again by the console.

The web Operator Console at `https://<host>/admin` is gated to **operator npubs**.
You sign in there with **normal signet-login** (mySignet works fine for *this* — it's
the redirect flow, not nostrconnect), and the console admits you if your signed-in
npub is an operator. **It matches on the npub only — no signature.** So you have two
ways to be an operator:

- **Primary operator** — the npub from the attestation above (set by `--pair-server`).
- **Additional operators (co-admins)** — listed in **`<identity-dir>/operators.txt`**,
  one `npub…` (or 64-char hex) per line; `#` comments (full-line *and* inline) ignored.
  The console reads it **live** (no restart). This lets you grant `/admin` to more than
  one person without re-pairing:

  ```bash
  # add a co-admin (the file lives on the worlds volume, so it persists):
  docker exec axenstax-server sh -c \
    'mkdir -p /worlds/.identity && echo "npub1co-admin…  # name" >> /worlds/.identity/operators.txt'
  ```

> **Self-hoster shortcut:** because the gate is npub-only, you can run a console-only
> server with **no bunker pairing at all** — just drop an `attestation.json` containing
> `{"pubkey":"<your-npub-hex>", …}` (or add yourself to `operators.txt`) into
> `<identity-dir>`. A first-class `AXENSTAX_OPERATOR_NPUB` flag for this is on the
> roadmap; the attestation chain (above) is only needed when *players* must
> cryptographically verify the server's operator.

## Access control (optional)

Two operator-controlled gates on **who** may join (orthogonal to the server's own
identity above):

| Var | Default | Meaning |
|-----|---------|---------|
| `AXENSTAX_ALLOW_GUESTS` (or `--allow-guests`) | `0` | `1` ⇒ also admit anonymous guests. Unset, **only players with a verified Signet identity may join**. The flag may stand alone (`--allow-guests`) or take a value (`--allow-guests 1`, `--allow-guests=0`; `1`/`true`/`yes`/`on` or `0`/`false`/`no`/`off`) — a falsy value keeps sign-in required, and any other value refuses to start |
| `AXENSTAX_WHITELIST` | _(unset)_ | Comma-separated npubs allowed to join. A non-blank value turns the allowlist on, which **implies** sign-in |

The sign-in requirement is **on by default**. `AXENSTAX_REQUIRE_SIGNIN` and
`--require-signin` are no longer read (they are accepted, and logged, so old
scripts still start); use `AXENSTAX_ALLOW_GUESTS` / `--allow-guests` to open the
server to guests. A `<identity-dir>/require_signin` file — written by the
`require-signin` admin command or the Operator Console's toggle — overrides both,
so a box that was opened to guests from the console stays open after a restart.

**Upgraded from before 2026-10-06? Check your box.** The old setup wizard's "Who can
come in?" step defaulted to *Anyone*, and it saved that choice as a
`<identity-dir>/require_signin` file reading `false` (`<identity-dir>` is
`<worlds>/.identity`, i.e. `/worlds/.identity` in the Docker setup). That file beats the new default, so a
server set up that way **keeps admitting guests** after the engine upgrade until you
change it. The file must say exactly `true` or `false` (spaces and case don't matter):
anything else, an empty file included, refuses to boot, and on a running server keeps
the last good value with one warning.

- **Check:** the start-up log line `access :` says `sign-in required` or `guests
  admitted`; the Operator Console shows the same in *Access → Require sign-in*; or
  `cat /worlds/.identity/require_signin`.
- **Switch to sign-in:** tick *Require sign-in* in the Console (or re-run the setup
  wizard and pick *Signed-in players*), or write `true` into the file, or delete it
  (the default then applies — sign-in required, unless the server is started with
  `--allow-guests` / `AXENSTAX_ALLOW_GUESTS=1`). The running server picks it up
  within about 5 seconds; no restart.

The allowlist can also live in `<identity-dir>/whitelist.txt` — one npub per line,
`#` comments allowed — which is easier to edit and is what admin commands write.
Env and file entries are merged.

The allowlist is **on when `whitelist.txt` exists or `AXENSTAX_WHITELIST` is
non-blank**. An empty allowlist admits nobody, so removing the last npub leaves the
server closed. To turn it off, delete `whitelist.txt`, use the Console's *Turn
allowlist off*, or send `whitelist-off`, and unset `AXENSTAX_WHITELIST`. Invalid lines
are skipped with a warning and never widen access; a policy file that can't be read
refuses boot, and on a running server keeps the last good value. A change reaches
players already in the world within about 5 seconds: anyone it refuses is removed.

```bash
# Invite-only server: only these two npubs may join.
AXENSTAX_WHITELIST="npub1abc…,npub1def…" docker compose up -d
```

**Age gates are not yet enforced** — that needs a verifiable Signet *age* credential
(the engine today only carries the kind-31000 display-name credential). When Signet
ships an age attestation, the per-server minimum-age gate slots in alongside the
allowlist here.

## Creator Gallery / showcase kiosk (optional)

Turn this box into a contained, unattended **gallery / booth**: a guest is locked
to read-only **Adventure**, walks a curated room, **clicks exhibits to collect**
them into a personal basket, and **exits to one terminal screen** (no escape to
the lobby). Off by default — a normal server is unaffected. The browser no longer
joins a server (the web rule), so the booth's visitors use the desktop app, and a
kiosk box also needs `AXENSTAX_ALLOW_GUESTS=1` (sign-in is required by default).

**1 — Author the gallery (native, on your own machine).** In a creative world,
drop your images into `worlds/<name>/exhibits/` and place them with the
[`/exhibit`](../../docs/spec/05-gameplay-systems.md) command (wall art + standing
billboards; `place`/`move`/`resize`/`yaw`/`image`/`label`/`delete`).

**2 — Put the world on the box.** Copy the whole world folder — both `world.dat`
(carries the exhibit *placements*) **and** the `exhibits/` image files — onto the
worlds volume as the served world:

```bash
docker cp worlds/<name>/.  axenstax-server:/worlds/server-world/
# (or write directly into the `dedicated-server_axenstax-worlds` volume)
```

> The exhibit **placements** travel automatically (they live in `world.dat`); the
> **image files** must be on the volume too — they are served from
> `/worlds/<world>/exhibits/` by the `/exhibits/*` Caddy route. *(Packing images
> into a single portable `.axeworld` is a deferred convenience — folder-copy is the
> supported path today; see `docs/superpowers/specs/2026-06-19-creator-gallery-showcase-design.md` §7.)*

**3 — Arm the kiosk** (uncomment in `docker-compose.yml`):

```yaml
AXENSTAX_SHOWCASE: "1"
# AXENSTAX_AUTO_LOOP_SECS: "60"   # optional: reset to a fresh session for a booth
```

Then `docker compose up -d`. The desktop app renders the exhibits (defs over the
join protocol, images over `/exhibits/`); the kiosk loop contains the session. A
gallery with **no** exhibits is the **2a demo-kiosk** (containment + exit screen)
— a valid events booth on its own.

## Operator admin (runtime control)

Change the policy on a **running** server without restarting it, authenticated by
the **same Heartwood key** that signed the server's identity — no shared password.
The operator signs a command event (kind `27422`) carrying one `["cmd", …]` tag
plus a `["server","npub1…"]` tag naming **this server's runtime key** (the
audience — `--admin-sign` adds it automatically from the server's identity dir;
a hand-built command must include it):

| Command tag | Effect |
|-------------|--------|
| `["cmd","whitelist-add","npub1…"]` | add an npub to the allowlist |
| `["cmd","whitelist-remove","npub1…"]` | remove an npub (the last one leaves the server closed, not open) |
| `["cmd","whitelist-off",""]` | turn the allowlist off (deletes `whitelist.txt`). Refused while `AXENSTAX_WHITELIST` is set: the variable keeps the allowlist on, so unset it and restart first |
| `["cmd","require-signin","true"\|"false"]` | toggle the sign-in requirement |

Apply a signed command (the server verifies it was signed by *its* operator and is
fresh, then writes the change to the on-disk policy):

```bash
docker compose run --rm --entrypoint axenstax-engine axenstax-server --admin /path/to/command.json
```

The running server re-reads its policy every ~5 s, so the change goes live within
seconds. Commands older than 5 minutes, signed by anyone other than the
operator, missing the `server` tag or addressed to another server, or already
applied once (event ids are remembered for the 5-minute window in
`admin-seen.json` beside the identity), are rejected. (Delivering commands to the box over a relay — true
remote, no shell — is a later owner-side step; the verify+apply path is in place.)

> **A command sent over a relay is public.** `--admin-publish` sends the signed
> command to a public relay as an ordinary event: its tags, including the verb and any
> npub it names (`whitelist-add npub1…`, `forget npub1…`) and this server's npub, can
> be read by anyone who subscribes there, not only by the relay. For anything that names
> a player, use the Operator Console or `--admin` on the box instead.

## The self-signed certificate

There's no public domain, so the front uses a self-signed cert. A browser shows a
one-time warning on the stub page — click through (**Advanced → Proceed**). The
desktop app checks a `wss` certificate against the public roots unless the address
pins the server's own certificate, so on such a box players join encrypted with
`wss://BOX:8443/ws#cert=<sha256>`, where `<sha256>` is the 64-hex SHA-256 of that
certificate (DER):

```bash
openssl s_client -connect BOX:8443 </dev/null 2>/dev/null | openssl x509 -outform der | sha256sum
```

The app then takes that certificate and no other (a wrong or missing pin is refused).
Give players the pin through a channel you trust. An `#op=npub…` pin, if you use one,
goes **after** it, in this order: `wss://BOX:8443/ws#cert=<sha256>#op=npub1…`. The
plain `ws://BOX:6767` socket still works, unencrypted (see the security note above).
Details: `docs/operators/dedicated-server.md`.

## Logs

The container log names no player addresses. The entrypoint starts the engine with
`RUST_LOG=info,axenstax_engine::ws_transport=error`, which keeps the WebSocket
listener's connection lines (they carry the peer address in older engines) out of it;
set `RUST_LOG` yourself only knowing that. The compose file rotates the log at 10 MB,
three files.

## Deploying on a VPS (real domain — no cert warning)

Point a DNS A/AAAA record at the VPS, set `AXENSTAX_DOMAIN`, and expose 80 + 443.
Caddy then fetches a real Let's Encrypt certificate — the `wss` game
socket rides the same cert, and a browser at `https://<domain>` sees only the stub
page with no warning.

In `docker-compose.yml`: uncomment the `80:80` / `443:443` ports and set
`AXENSTAX_DOMAIN: "play.example.com"`, then `./build.sh && docker compose up -d`.
(The self-signed `:8443` front is used only when `AXENSTAX_DOMAIN` is unset.)
The domain also becomes the server's public address for join checks (see "Public
address"); add any other address players use to `AXENSTAX_PUBLIC_HOST`.

## Deploying on a NAS

- **x86-64 NAS** (Synology Plus/XS, most QNAP x86): works exactly as the quick
  start — build the image on the NAS, or on any amd64 host, and run it.
- **arm64 NAS** (Pi-based, some Synology/QNAP ARM): the image is arch-aware (Caddy
  is fetched per `TARGETARCH`), but the engine binary is host-built and copied in
  (`build.sh`), so it must be **built for arm64**. Either run `build.sh` on the
  arm64 NAS itself, or cross-build the `--server` binary for
  `aarch64-unknown-linux-gnu` and stage it before `docker compose build`.
- A fully self-contained, cross-arch image (compile the engine inside Docker via
  `docker buildx --platform linux/amd64,linux/arm64`) is the next step — it removes
  the host-toolchain requirement entirely. Not yet wired here (the engine build
  inside Docker needs verifying on real hardware).

## Known limitations (alpha)

- **Guests.** A signed-in desktop player joins with their verified Signet
  identity; a guest (only if `AXENSTAX_ALLOW_GUESTS=1`) has a client-asserted
  display name.
- Not the Spec 07 Agones fleet — this is a single self-hostable world server.

See the design spec: `docs/superpowers/specs/2026-06-16-dedicated-docker-server-design.md`.
