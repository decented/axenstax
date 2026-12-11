# Vendored: `signet-nip46-client`

This is a **pinned, build-time mirror** of the canonical Forgesworn crate:

- **Canonical source:** `git@github.com:forgesworn/signet-nip46-client.git`
- **Vendored at commit:** `5b85902f4655e541d4c631da5bc3257868dcc96a` (v0.1.0)
- **Vendored on:** 2026-06-10 (native-login Bucket 3 integration)

> **⚠ This vendored copy is AHEAD of the canonical crate.** The native sign-in UI
> added `BunkerSession::pair_nostrconnect(relays, app_name, opts)` — the
> client-initiated (`nostrconnect://`) QR flow (the app shows a QR, the signer
> scans it), the reverse of `pair()`. It is a generic NIP-46 capability and
> **must be upstreamed** to the canonical crate (then re-bump the commit above).
>
> **Second divergence (2026-10-01) — the `nostrconnect://` secret + handshake.**
> rust-nostr 0.44 builds a client URI with **no `secret`**, and its client accepts
> only a literal `"ack"` as the signer's `connect` reply. Current NIP-46 requires
> the `secret` in the URI and has the signer reply with that secret, so
> spec-following signers (mySignet) ignored our QR. This copy now mints a 16-byte
> CSPRNG hex secret, builds the URI itself (`relay`, `secret`, `name`, `metadata`),
> runs the client-initiated handshake itself (`await_nostrconnect_handshake` /
> `accept_connect_event`: accept ONLY a constant-time exact echo of the secret;
> a bare `"ack"` is rejected because the relay sees our app pubkey in the `#p`
> subscription and could race to impersonate the signer; a non-empty `error`
> fails the handshake at once), then hands
> the discovered signer to `NostrConnect` as a secret-less `bunker://` session.
> **Signers must echo the secret** (mySignet does; an ack-only signer will not pair
> via QR — use the `bunker://` paste path). Adds deps `nostr-relay-pool =0.44.1`,
> `tokio` (`sync`, `time`, `rt`) and `subtle`. Upstream to
> the canonical crate (and ideally to rust-nostr's `nostr-connect`), then re-sync.

> **Third divergence (2026-11-26) — per-session allow lists (`SignScope`).** Every
> `pair`, `pair_nostrconnect` and `restore` takes a required `SignScope` (the event kinds
> the session may sign). `NostrSigner::sign_event` refuses any other kind before the
> request reaches the signer (`Error::Scope`). A `nostrconnect://` QR advertises the list
> as the NIP-46 `perms` parameter (`sign_event:<kind>,...`). `PersistedSession` gains
> `scope: Option<SignScope>` (`#[serde(default)]`): what the signer was asked for; `None`
> for an older file or a pasted `bunker://`, which cannot carry `perms`. `restore` refuses
> a file recorded for a different scope. Generic NIP-46; upstream with the others.

> **Fourth divergence (2026-12-11) — its own NIP-46 link (`src/link.rs`).** rust-nostr
> 0.44's `NostrConnect` published each request with `RelayPool::send_event`, which waits
> for an `OK` from every relay (10 s each, joined) before reading the reply; a sign-in is
> three requests (`connect`, `get_public_key`, `sign_event`), so one relay that was down or
> answered HTTP 503 put the signing request ~20 s late, and a join that waits 30 s timed out
> (an AxeNStax device check). The link runs each relay as its own lane: it sends the reply
> subscription (one fixed id per link) on the relay's current connection and sends the
> request there only after that relay's `EOSE` on the same connection, never queued on a
> relay that is not connected (the pool would flush a queued request ahead of its
> re-subscription after a reconnect, losing a fast reply to `limit(0)`); a reconnect while a
> request is out subscribes again and sends a fresh copy. No lane waits for any `OK` or for
> another lane, and the first reply (from the remote signer, validly signed, for exactly the
> request's id) from any relay is taken. Request ids are 128 random bits (rust-nostr's are
> 32), so a captured earlier reply under the same app key cannot answer a later request. The
> relays are opened once per link and a failed `connect` is retried alone; no subscription is
> registered with the pool, so retries stack none. It sends the same methods, params and
> connect secret `NostrConnect` did. The `nostr-connect` dependency is gone; `nostr` enables
> `nip44` and `nip46` itself. Tests: `link::tests`, `link::relay_tests` (loopback fake relays:
> a dropped first connection, a hung relay, a refused first `connect`, a replayed earlier
> reply), and in the engine `signet::nip46_link_tests`. Upstream with the others.
> Run them in this directory with `cargo test`. This crate's `Cargo.lock` is a copy of the
> engine's: `nostr-relay-pool` 0.44.1 is yanked on crates.io, and only a lockfile that
> already names it lets the crate build on its own (the engine ignores this file).

## Why vendored (not a path / git dependency)

The engine's WASM bundle is rebuilt by `trunk build --release` on **every push to
`main`** (`.github/workflows/deploy.yml`, auto-deploy to the live site). That job is a
plain `actions/checkout` with **no access** to `<workspace>/forgesworn/` and **no auth** for
the private Forgesworn git remote. Cargo resolves the *entire* dependency graph — including
`[target.'cfg(not(target_arch = "wasm32"))'.dependencies]` — before it can build *any*
target, so an unresolvable path/git dep would fail the WASM deploy even though this crate
never compiles for `wasm32`. Vendoring keeps the source in-repo and CI-safe on all targets.

This mirrors the existing `signet-login.iife.js` vendoring pattern. It does **not** change
the Signet boundary: the crate stays a generic NIP-46 bunker client; this is purely a build
mechanism.

## Re-syncing

When `signet-nip46-client` is published to crates.io (or the repo opens / CI gains auth),
replace the `path = "vendor/signet-nip46-client"` dependency in `game/engine/Cargo.toml`
with the published/`git` dependency and delete this directory. Until then, to pull upstream
fixes: re-copy `Cargo.toml` + `src/` from the canonical repo and update the commit hash
above.
