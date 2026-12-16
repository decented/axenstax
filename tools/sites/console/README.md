# Axe'n'Stax — Operator Console (web sidecar)

The web management surface for a dedicated-server operator. Manage who can join,
the server's settings + privacy posture, and see session history — from a browser,
signed in with your own operator npub.

**Why a sidecar (B-0):** the game engine has no HTTP server (it's a 20-TPS game
loop). Rather than bolt axum into it, the console is a small FastAPI service that
manages the **same on-disk policy files the engine already reloads every ~5s**.
Zero engine change. Design: `docs/superpowers/specs/2026-06-18-operator-console-sidecar.md`.

## What it does

- **Setup wizard** — a WordPress/OS-style first-run flow. On first sign-in the operator
  picks *what kind of place this is* (Gallery / Creative / Survival / Adventure), a name,
  who can join, and a couple of toggles — in a few super-simple steps an 8-year-old could
  do with a parent. Re-runnable any time (Identity panel → *Re-run setup wizard*). Writes
  the same files below **plus** `server.json` (its own record), `server.env` (boot config
  the dedicated-server entrypoint sources) and the `setup-complete` gate marker. Module:
  `wizard.py`; design `docs/superpowers/specs/2026-06-21-server-setup-wizard-design.md`.
- **Public address** — the wizard asks for the address players use, written to `server.env`
  as `AXENSTAX_PUBLIC_HOST`. The engine won't boot without one, so the entrypoint holds it
  back until there is one, and drops `awaiting-public-host`, which makes the dashboard ask.
- **Identity** — your operator npub, the runtime key, delegation expiry.
- **Access** — allowlist + blocklist (npubs), require-sign-in toggle (on by default — the
  engine requires sign-in unless the `require_signin` file says `false` or it was
  started with `--allow-guests`; a box set up with the old wizard, whose default was
  "Anyone", already has that file saying `false` and stays guest-open until you tick the
  toggle), kick a player. `whitelist.txt` existing is what turns the allowlist on, even
  empty (which admits nobody); *Turn allowlist off* deletes it. Policy files are replaced
  whole through a temp file of the writer's own, keep the mode of the file they replace,
  are changed under an advisory lock (`.policy.lock`, shared with the engine's admin
  commands), and a file that can't be read is never rewritten. The Console can't see
  `AXENSTAX_WHITELIST`: if the server has it set, the allowlist stays on whatever the
  Console shows.
- **Server** — name / about / region / max players / announce (publish a Server Card).
- **Privacy** — tracking level (`none` default / `sessions:<days>`), retention, and the
  erasure controls (forget one player / purge all history). Identity is *verified*;
  the privacy posture is *declared* (see the operator docs). The running engine keeps
  the session log in memory and saves all of it every few seconds, so each erasure is
  also queued in `<identity-dir>/forget` (one npub per line, `*` for all) for the
  engine to apply to its own copy; the dashboard says *Erasure requested* until the
  engine has done so and removed the queue. Switching the level to `none` erases the
  history kept so far.
- **Session history** — operator-private (npub + timestamps only; no IP/geo).

## How it works

```
browser ──HTTPS──> Caddy (/admin*) ──> this sidecar (:8101) ──reads+writes──> <worlds>/.identity/
                                                                                  ▲ engine reloads ~5s
```

It reads/writes (`identity.py`): `attestation.json` (→ operator npub), `whitelist.txt`,
`blocklist.txt`, `require_signin`, `console.json`, `sessions.jsonl`, `kick`, `forget`.

**Auth:** you sign in with **your own npub** via the published `signet-login` npm
package. The anonymous web game has no sign-in flow. Only the npub the server's `attestation.json` chains to may log in — every
other identity is refused (`app.py::current_operator_npub`). No passwords.
The signed sign-in event must name one of the console's configured origins
(`auth.allowed_origins`: `CONSOLE_PUBLIC_ORIGIN`, `https://$AXENSTAX_DOMAIN`, the wizard's
public addresses at `:8443` and `:443`, and the local defaults); the request's Host
header plays no part. Sign-in challenges are stateless (an HMAC over a nonce and the
time), so issuing them stores nothing.

**Publish** (`POST /api/world/<id>/publish`): multipart field `archive` (the
`.axeworld`, at most 64 MiB) with the operator-signed kind-27490 event in the
`X-Axenstax-Publish-Authz` header (JSON or base64url JSON). The event carries
`["world", <id>]`, `["x", <sha256 of the archive>]` and `["server", <this server's
runtime npub or hex>]`; everything but the hash is checked before the upload is read,
and each event is accepted once (`<data-dir>/publish-seen.json`). Only a served world
(in the manifest, or `AXENSTAX_WORLD`) can be published or exported.

## Published SDK dependency

The console ships the unmodified browser artefact from `signet-login@0.19.1`
(published npm export `signet-login/iife`). Its exact version and tarball SHA256
live in `../signet-login-package.mjs`; the committed bundle and licence notice
keep local and offline console use independent of the registry.

From the repository root, refresh and verify with:

```bash
node tools/sites/vendor-signet-login.mjs --strict
node tools/sites/check-signet-login-bundle.mjs
node --test tools/sites/test-signet-login-package.mjs tools/sites/console/test-console-login.mjs
```

The refresh downloads the published tarball with package lifecycle scripts
disabled, verifies the checksum, and copies its browser artefact and licence
notice. It does not build a Signet checkout. Normal deployment retains the
committed bundle if the registry is unavailable or verification fails; strict
refresh and compatibility checks fail instead.

The compatibility workflow accepts exact **published npm versions**, including
published prereleases. Candidate requests require
`signet_login_package_version`; `signet_login_ref` and `signet_login_sha` remain
request provenance only. An unpublished source candidate cannot pass this gate:
upstream must publish a prerelease before requesting package compatibility.
There is no mutable `latest` selection or local-built bundle override.

The console consumes `login()` cancellation as `null` and the redirect callback's
`{kind: 'session', session}` result. Every submitted proof still goes through the
existing server verification and operator-authorisation gates.

## Run it

### Production (with the dedicated server)
The dedicated-server Docker compose runs the console as a service and Caddy routes
`/admin` to it — see `tools/dedicated-server/README.md`. Just open
`https://<your-domain>/admin`.

### Local dev
```bash
AXENSTAX_IDENTITY_DIR=/path/to/.identity ./start.sh   # http://localhost:8101
```

## Config (env)

| Var | Default | Meaning |
|---|---|---|
| `PORT` | `8101` | listen port |
| `AXENSTAX_IDENTITY_DIR` | `$AXENSTAX_WORLDS_DIR/.identity` | the server's identity dir |
| `AXENSTAX_WORLDS_DIR` | `/worlds` | worlds root (used if `AXENSTAX_IDENTITY_DIR` unset) |
| `CONSOLE_DATA_DIR` | `<identity-dir>/console-web` | where the session-HMAC secret lives |
| `CONSOLE_PUBLIC_ORIGIN` | (none) | comma list of origins a sign-in may name, e.g. `https://192.168.1.20:8443` |
| `AXENSTAX_DOMAIN` | (none) | the ACME front's name; `https://<it>` is then a sign-in origin |

## Security

- Only the operator key can log in (gated on the attestation). Sessions are HMAC
  cookies (90-day sliding, same machinery as the game site).
- The console only ever touches the identity-dir policy files; the only player data
  it can read is the operator-private session log (npub + times).
- Serve it behind Caddy TLS; the `/admin` route is the only exposure.
- Every request body is capped before it is parsed (`body_limits.py`: 64 KiB, a
  12 MiB studio image, a 64 MiB publish), and a write to `/api/` without an operator
  session is refused before its body is read. Both shipped Caddyfiles set the same
  limits with `request_body`.

## Files

| File | Role |
|---|---|
| `app.py` | FastAPI routes + the operator gate |
| `identity.py` | read/write the identity-dir files (bech32 + telemetry; the source of truth) |
| `auth.py` | signet-login challenge/verify + session cookie (from the game site) |
| `body_limits.py` | request-body caps and the sign-in gate applied before any body is read |
| `templates/{login,dashboard}.html` | the UI |
| `static/console{,-login}.{js,css}` | the browser flow + dashboard actions |
| `Dockerfile` | the console image (used by the dedicated-server compose) |
