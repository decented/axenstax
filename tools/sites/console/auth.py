"""Signet authentication endpoints for Axe'n'Stax PWA alpha.

Flow (signet-login-driven — all crypto happens in the browser):

    1. Client: POST /auth/challenge → {challenge}
       Server stores `challenge → expires_at` for CSRF binding.

    2. Client: calls window.Signet.login({ appName, challenge, relayUrl })
       (or window.Signet.handleRedirectCallback() on return from same-device).
       The browser handles QR + relay subscribe + same-device redirect.
       It resolves with a signed kind-21236 SignetAuthEvent.

    3. Client: POST /auth/verify  with `{authEvent}`.
       Server verifies the event (schnorr sig + challenge + origin + freshness),
       mints the axenstax_session cookie, returns {ok, pubkey}.

The old `/auth/callback`, `/auth/verify-fragment`, and `/auth/relay-complete`
endpoints — and the fragment-HMAC + multi-state session machinery they
required — were removed in the signet-login cutover (2026-05-20). See
docs/integrations/signet/2026-05-20-signet-login-adoption.md.

Signature verification uses BIP-340 Schnorr (secp256k1). HARD-FAILS at import
if the secp256k1 lib is unavailable — there is no silent fallback. The
previous format-only fallback was an auth bypass.
"""

import asyncio
import base64
import hashlib
import hmac as _hmac
import json
import logging
import os
import re
import secrets
import threading
import time
from collections.abc import Callable, Iterable
from pathlib import Path
from urllib.parse import urlsplit

from fastapi import APIRouter, HTTPException, Request, Header
from fastapi.responses import JSONResponse
from fastapi.templating import Jinja2Templates
from pydantic import BaseModel, Field

# BIP-340 Schnorr signature verification via secp256k1.
# HARD-FAIL at import time — no silent fallback. Falling through with format-only
# verification would let any 64-hex pubkey + any 128-hex signature authenticate.
try:
    from secp256k1._libsecp256k1 import ffi as _ffi, lib as _secp_lib
    _secp_ctx = _ffi.gc(
        _secp_lib.secp256k1_context_create(0x0301),  # SIGN | VERIFY
        _secp_lib.secp256k1_context_destroy,
    )
    HAS_SCHNORR = True
except ImportError as exc:
    raise RuntimeError(
        "secp256k1 Schnorr library unavailable — refusing to start. "
        "Install with `pip install secp256k1` in the website venv."
    ) from exc


AUTH_EVENT_KIND = 21236
# Reserved for future use. signet-app's current `signAuthChallenge`
# (src/lib/signet.ts) signs the kind-21236 event with only `[challenge,
# origin]` (plus optional `avatar_*` tags) — no `app` tag. Setting this
# to None disables the `expected_app` check so verification succeeds.
# Reintroduce when signet-app starts emitting an `app` tag on the signed
# event (currently blocked upstream — same root cause as the redirect-
# reconstruction issue in signet-login/redirect.ts).
AUTH_EVENT_APP_NAME: str | None = None
AUTH_EVENT_CREATED_AT_SKEW = 300  # seconds — matches signet-app's freshness window
AUTH_EVENT_CLOCK_SKEW_TOLERANCE = 60  # seconds in the future (phone clock drift)

# Publish flow (build spec §3) — the operator-signed publish-authorization event.
# The game builds + signs it with the operator key to authorise a world publish;
# the console verifies it instead of a browser cookie (the game is not the
# console browser, so it carries its own proof in the request).
PUBLISH_AUTHZ_KIND = 27490
PUBLISH_AUTHZ_SKEW = 300  # ± seconds — symmetric freshness window, mirrors admin.rs

HEX_RE = re.compile(r"^[0-9a-f]+$")


def _is_hex(s: str, length: int) -> bool:
    return isinstance(s, str) and len(s) == length and bool(HEX_RE.match(s.lower()))


def _nostr_event_id(pubkey: str, created_at: int, kind: int, tags: list, content: str) -> str:
    """Compute the NIP-01 canonical event ID (hex SHA-256)."""
    payload = json.dumps(
        [0, pubkey, created_at, kind, tags, content],
        separators=(",", ":"),
        ensure_ascii=False,
    )
    return hashlib.sha256(payload.encode("utf-8")).hexdigest()


def _schnorr_verify_raw(pubkey_hex: str, signature_hex: str, msg32: bytes) -> bool:
    """BIP-340 Schnorr verify on a 32-byte message."""
    try:
        pubkey_bytes = bytes.fromhex(pubkey_hex)
        sig_bytes = bytes.fromhex(signature_hex)
        xonly_pk = _ffi.new("secp256k1_xonly_pubkey *")
        if _secp_lib.secp256k1_xonly_pubkey_parse(_secp_ctx, xonly_pk, pubkey_bytes) != 1:
            return False
        return _secp_lib.secp256k1_schnorrsig_verify(
            _secp_ctx, sig_bytes, msg32, 32, xonly_pk
        ) == 1
    except Exception:
        return False


def verify_signet_auth_event(
    auth_event: dict,
    expected_challenge: str,
    expected_origin: str | Iterable[str],
    expected_app: str | None = AUTH_EVENT_APP_NAME,
) -> tuple[str | None, str | None]:
    """Verify a Signet kind-21236 auth event delivered by signet-login.

    `expected_origin` is one origin or a collection of them: the console's
    configured sign-in origins (`allowed_origins`), never one read off the request.

    Returns (pubkey_hex_lower, None) on success or (None, error_token) on failure.

    Checks performed (mirrors signet-login/src/verify.ts, the authoritative
    reference):

      1. Shape / required fields
      2. kind == 21236
      3. Event ID is SHA-256 of NIP-01 canonical serialisation
      4. BIP-340 Schnorr signature verifies the event ID
      5. `challenge` tag matches the one we issued
      6. `origin` tag is one of our configured origins
      7. `app` tag matches AUTH_EVENT_APP_NAME (optional but enforced when set)
      8. Freshness — created_at within ±skew of now
    """
    if not isinstance(auth_event, dict):
        return None, "malformed-event"
    required = {"id", "pubkey", "sig", "kind", "created_at", "tags", "content"}
    if not required.issubset(auth_event):
        return None, "malformed-event"
    if auth_event["kind"] != AUTH_EVENT_KIND:
        return None, "wrong-kind"

    pubkey = auth_event["pubkey"]
    if not _is_hex(pubkey, 64):
        return None, "bad-pubkey"
    pubkey = pubkey.lower()

    sig = auth_event["sig"]
    if not _is_hex(sig, 128):
        return None, "bad-sig"
    sig = sig.lower()

    event_id = auth_event["id"]
    if not _is_hex(event_id, 64):
        return None, "bad-event-id"
    event_id = event_id.lower()

    created_at = auth_event["created_at"]
    if not isinstance(created_at, int) or isinstance(created_at, bool):
        return None, "bad-created-at"

    tags = auth_event["tags"]
    if not isinstance(tags, list):
        return None, "bad-tags"

    content = auth_event["content"]
    if not isinstance(content, str):
        return None, "bad-content"

    # Recompute event ID — proves the (pubkey, created_at, tags, content) tuple
    # we just verified the sig over really did hash to the id Signet signed.
    computed_id = _nostr_event_id(pubkey, created_at, AUTH_EVENT_KIND, tags, content)
    if computed_id != event_id:
        return None, "invalid-event-id"

    # Schnorr verify
    try:
        msg32 = bytes.fromhex(event_id)
    except ValueError:
        return None, "bad-event-id"
    if not _schnorr_verify_raw(pubkey, sig, msg32):
        return None, "invalid-signature"

    # Extract challenge / origin / app tags (first wins; tag shape is [name, value, ...]).
    challenge_tag: str | None = None
    origin_tag: str | None = None
    app_tag: str | None = None
    for tag in tags:
        if not isinstance(tag, list) or len(tag) < 2:
            continue
        if not isinstance(tag[0], str) or not isinstance(tag[1], str):
            continue
        if tag[0] == "challenge" and challenge_tag is None:
            challenge_tag = tag[1]
        elif tag[0] == "origin" and origin_tag is None:
            origin_tag = tag[1]
        elif tag[0] == "app" and app_tag is None:
            app_tag = tag[1]

    if not challenge_tag or challenge_tag.lower() != expected_challenge.lower():
        return None, "challenge-mismatch"
    expected = {expected_origin} if isinstance(expected_origin, str) else set(expected_origin)
    expected = {normalise_origin(o) or o for o in expected}
    if origin_tag is None or (normalise_origin(origin_tag) or origin_tag) not in expected:
        return None, "origin-mismatch"
    if expected_app is not None and app_tag != expected_app:
        return None, "app-mismatch"

    # Freshness — caught between two clocks, allow some drift either way.
    age = time.time() - created_at
    if age > AUTH_EVENT_CREATED_AT_SKEW:
        return None, "too-old"
    if age < -AUTH_EVENT_CLOCK_SKEW_TOLERANCE:
        return None, "in-the-future"

    return pubkey, None


def verify_publish_authorization(
    event: dict,
    expected_world_id: str,
    expected_archive_sha256: str | None,
    operator_pubkeys_hex,
    now: float | None = None,
    *,
    server_pubkey_hex: str | None,
) -> tuple[str | None, str | None]:
    """Verify an operator-signed publish-authorization event (build spec §3).

    The game packs a `.axeworld`, hashes it, and signs a kind-`PUBLISH_AUTHZ_KIND`
    Nostr event binding `{world, x=archive_sha256, nonce}` with the operator's key.
    The console accepts the upload ONLY if every check holds:

      1. shape ok + kind == PUBLISH_AUTHZ_KIND
      2. event id == NIP-01 hash of (pubkey, created_at, kind, tags, content)
      3. BIP-340 schnorr sig verifies that id
      4. pubkey is one of THIS server's operators (the publish gate)
      5. the `world` tag == the target world id (no cross-world publish)
      6. the `x` (hash) tag == SHA-256 of the uploaded bytes (anti-swap)
      7. created_at within ±PUBLISH_AUTHZ_SKEW of now (anti-replay)
      8. the `server` tag names THIS server's runtime key (npub or hex), so an
         event signed for one server cannot be replayed at another the same
         operator runs (2026-12 security review, D13)

    `expected_archive_sha256=None` checks everything but the hash: the console
    runs that before it reads the upload, then again with the hash once it has
    it. Replays of one event at this server are refused separately
    (`claim_publish_event`).

    Returns (operator_pubkey_hex_lower, None) on success, else (None, error_token).
    The signature is checked BEFORE the bound-field checks so a forged event can
    never reach the (cheaper) tag comparisons with a trusted pubkey.
    """
    if now is None:
        now = time.time()
    if not isinstance(event, dict):
        return None, "malformed-event"
    required = {"id", "pubkey", "sig", "kind", "created_at", "tags", "content"}
    if not required.issubset(event):
        return None, "malformed-event"
    if event["kind"] != PUBLISH_AUTHZ_KIND:
        return None, "wrong-kind"

    pubkey = event["pubkey"]
    if not _is_hex(pubkey, 64):
        return None, "bad-pubkey"
    pubkey = pubkey.lower()

    sig = event["sig"]
    if not _is_hex(sig, 128):
        return None, "bad-sig"
    sig = sig.lower()

    event_id = event["id"]
    if not _is_hex(event_id, 64):
        return None, "bad-event-id"
    event_id = event_id.lower()

    created_at = event["created_at"]
    if not isinstance(created_at, int) or isinstance(created_at, bool):
        return None, "bad-created-at"

    tags = event["tags"]
    if not isinstance(tags, list):
        return None, "bad-tags"
    content = event["content"]
    if not isinstance(content, str):
        return None, "bad-content"

    # Recompute the id — proves the (pubkey, created_at, tags, content) tuple we
    # verify the sig over is the one that hashed to the signed id.
    computed_id = _nostr_event_id(pubkey, created_at, PUBLISH_AUTHZ_KIND, tags, content)
    if computed_id != event_id:
        return None, "invalid-event-id"

    try:
        msg32 = bytes.fromhex(event_id)
    except ValueError:
        return None, "bad-event-id"
    if not _schnorr_verify_raw(pubkey, sig, msg32):
        return None, "invalid-signature"

    # The signer must be an operator of THIS server — the publish gate.
    operators = {p.lower() for p in operator_pubkeys_hex}
    if pubkey not in operators:
        return None, "not-operator"

    # Bound fields (first matching tag wins; tag shape is [name, value, ...]).
    world_tag: str | None = None
    hash_tag: str | None = None
    server_tag: str | None = None
    for tag in tags:
        if not isinstance(tag, list) or len(tag) < 2:
            continue
        if not isinstance(tag[0], str) or not isinstance(tag[1], str):
            continue
        if tag[0] == "world" and world_tag is None:
            world_tag = tag[1]
        elif tag[0] == "x" and hash_tag is None:
            hash_tag = tag[1]
        elif tag[0] == "server" and server_tag is None:
            server_tag = tag[1]

    if not server_pubkey_hex or _server_tag_hex(server_tag) != server_pubkey_hex.lower():
        return None, "audience-mismatch"
    if world_tag != expected_world_id:
        return None, "world-mismatch"
    if not hash_tag or not _is_hex(hash_tag, 64):
        return None, "hash-mismatch"
    if expected_archive_sha256 is not None and hash_tag.lower() != expected_archive_sha256.lower():
        return None, "hash-mismatch"

    age = now - created_at
    if age > PUBLISH_AUTHZ_SKEW:
        return None, "too-old"
    if age < -PUBLISH_AUTHZ_SKEW:
        return None, "in-the-future"

    return pubkey, None


def _server_tag_hex(value: str | None) -> str | None:
    """A `server` tag's pubkey as lower-case hex: it may be 64 hex or an npub."""
    if not isinstance(value, str):
        return None
    if _is_hex(value, 64):
        return value.lower()
    if value.startswith("npub1"):
        import identity  # the console's bech32; imported here so auth stays importable alone

        return identity.npub_decode(value)
    return None


# Publish events already accepted, kept until they could no longer pass the
# freshness window (D13): the same signed event posted twice is refused the
# second time, across a console restart too (`publish-seen.json` in the data dir).
_seen_publish: dict[str, int] = {}
_seen_publish_path: Path | None = None
_seen_publish_lock = threading.Lock()


def _load_seen_publish() -> None:
    _seen_publish.clear()
    if _seen_publish_path is None:
        return
    try:
        doc = json.loads(_seen_publish_path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return
    now = int(time.time())
    if isinstance(doc, dict):
        for k, v in doc.items():
            if _is_hex(k, 64) and isinstance(v, int) and v >= now:
                _seen_publish[k.lower()] = v


def _save_seen_publish() -> None:
    if _seen_publish_path is None:
        return
    try:
        _seen_publish_path.parent.mkdir(parents=True, exist_ok=True)
        tmp = _seen_publish_path.with_name(_seen_publish_path.name + ".tmp")
        tmp.write_text(json.dumps(_seen_publish), encoding="utf-8")
        tmp.replace(_seen_publish_path)
    except OSError as e:
        log.warning("couldn't record a publish event as used: %s", e.strerror or type(e).__name__)


def publish_event_used(event: dict, now: float | None = None) -> bool:
    """True if this publish event was already accepted here."""
    eid = str(event.get("id", "")).lower() if isinstance(event, dict) else ""
    now = int(time.time() if now is None else now)
    with _seen_publish_lock:
        exp = _seen_publish.get(eid)
        return exp is not None and exp >= now


def claim_publish_event(event: dict, now: float | None = None) -> bool:
    """Record a verified publish event as used. False if it already was."""
    eid = str(event.get("id", "")).lower()
    created_at = event.get("created_at")
    now = int(time.time() if now is None else now)
    with _seen_publish_lock:
        for k in [k for k, exp in _seen_publish.items() if exp < now]:
            del _seen_publish[k]
        if eid in _seen_publish:
            return False
        _seen_publish[eid] = int(created_at) + PUBLISH_AUTHZ_SKEW + 1
        _save_seen_publish()
        return True


log = logging.getLogger(__name__)
router = APIRouter(prefix="/auth", tags=["auth"])

# Sign-in challenges are stateless (2026-12 security review, D15). The old pool of
# issued challenges was capped at 200, and anyone could fill it with unauthenticated
# POSTs, locking every operator out. A challenge is now
#     nonce (12 bytes) || issued_at (4 bytes, big-endian) || HMAC(secret, "v1:challenge:" || nonce || issued_at)[:16]
# as 64 hex, so `/auth/verify` can tell one we issued from one a client made up,
# and how old it is, without remembering anything. What it does remember is the
# set of challenges already SPENT, until they expire, so each is still single-use.
# That set only grows through `/auth/verify` with a challenge whose MAC is good;
# past its cap the oldest entries go (a replay would still need a signed event
# for that exact challenge within its five minutes).
_spent_challenges: dict[str, int] = {}
_spent_lock = asyncio.Lock()

CHALLENGE_TTL = 300        # 5 minutes — matches Signet's auth event freshness window
MAX_SPENT_CHALLENGES = 50_000
_AUD_CHALLENGE = b"v1:challenge:"
_CHALLENGE_NONCE_BYTES = 12
_CHALLENGE_MAC_BYTES = 16


def _challenge_mac(nonce: bytes, issued_be: bytes) -> bytes:
    assert _hmac_secret is not None, "auth.configure() must be called at startup"
    return _hmac.new(_hmac_secret, _AUD_CHALLENGE + nonce + issued_be, hashlib.sha256).digest()[
        :_CHALLENGE_MAC_BYTES
    ]


def issue_challenge(now: int | None = None) -> tuple[str, int]:
    """A fresh challenge (64 hex) and its expiry."""
    issued = int(time.time()) if now is None else int(now)
    nonce = secrets.token_bytes(_CHALLENGE_NONCE_BYTES)
    issued_be = issued.to_bytes(4, "big")
    return (nonce + issued_be + _challenge_mac(nonce, issued_be)).hex(), issued + CHALLENGE_TTL


def challenge_is_ours(challenge: str, now: int | None = None) -> bool:
    """True if `challenge` is one this console issued and it has not expired."""
    if not _is_hex(challenge, 64):
        return False
    raw = bytes.fromhex(challenge)
    nonce = raw[:_CHALLENGE_NONCE_BYTES]
    issued_be = raw[_CHALLENGE_NONCE_BYTES:_CHALLENGE_NONCE_BYTES + 4]
    mac = raw[_CHALLENGE_NONCE_BYTES + 4:]
    if not _hmac.compare_digest(mac, _challenge_mac(nonce, issued_be)):
        return False
    age = (int(time.time()) if now is None else int(now)) - int.from_bytes(issued_be, "big")
    return -AUTH_EVENT_CLOCK_SKEW_TOLERANCE <= age <= CHALLENGE_TTL


COOKIE_NAME = "axenstax_console_session"
COOKIE_TTL = 90 * 24 * 3600  # 90 days — sliding window, re-minted on each /auth/whoami
                             # (Spec 32 Phase A sticky session). An active player never
                             # re-auths; an abandoned device lapses after 90 days idle.

templates: Jinja2Templates | None = None
_hmac_secret: bytes | None = None
_hmac_key_path: Path | None = None


def configure(
    tpl: Jinja2Templates,
    data_dir: Path,
    public_hosts: Callable[[], Iterable[str]] | None = None,
):
    """Called from app.py on startup. `public_hosts` returns the server's public
    address entries (the wizard's), which become sign-in origins."""
    global templates, _hmac_secret, _hmac_key_path, _extra_hosts_provider, _seen_publish_path
    templates = tpl
    _hmac_key_path = data_dir / "fragment_hmac.key"  # file is reused — still a 32-byte HMAC secret
    _hmac_secret = _load_or_create_hmac_secret(_hmac_key_path)
    _extra_hosts_provider = public_hosts
    _seen_publish_path = data_dir / "publish-seen.json"
    _load_seen_publish()


def _load_or_create_hmac_secret(path: Path) -> bytes:
    """Read the 32-byte HMAC secret from disk, or mint a fresh one if absent.

    Never regenerates on subsequent boots — a corrupt file aborts startup.
    Same secret backs the session cookie HMAC. (Was also fragment-token HMAC
    pre-signet-login; that audience is no longer issued.)
    """
    if path.exists():
        data = path.read_bytes()
        if len(data) != 32:
            raise RuntimeError(
                f"HMAC key at {path} is corrupt (got {len(data)} bytes, expected 32). "
                "Delete and restart to mint a fresh secret; all existing sessions will invalidate."
            )
        return data
    path.parent.mkdir(parents=True, exist_ok=True)
    secret = secrets.token_bytes(32)
    path.write_bytes(secret)
    path.chmod(0o600)
    log.info(f"Minted fresh HMAC secret at {path}")
    return secret


def _request_is_https(request: Request) -> bool:
    """True if the request arrived via TLS — direct HTTPS or via a trusted
    reverse proxy asserting `X-Forwarded-Proto: https`. Used to decide whether
    the `Secure` cookie flag is safe to set: Chromium silently refuses Secure
    cookies on plain HTTP and the auth flow would then fail invisibly."""
    if (request.url.scheme or "").lower() == "https":
        return True
    return request.headers.get("x-forwarded-proto", "").lower() == "https"


# ── Sign-in origins ─────────────────────────────────────────────────────────────
# The origin a sign-in event must name comes from configuration, never from the
# request. It used to be `request.base_url`, which follows the Host header: an
# attacker could post an event signed for a page they control with that page's
# Host, and the check passed (2026-12 security review, D1). Sources, all set by the
# operator:
#   CONSOLE_PUBLIC_ORIGIN   explicit comma list, e.g. https://play.example.com,https://192.168.1.20:8443
#   AXENSTAX_DOMAIN         the ACME front's name → https://<domain>
#   the wizard's public address(es) (server.env AXENSTAX_PUBLIC_HOST, via the
#                           provider app.py installs) → https://<host>:8443 and https://<host>
#   the local default       http://localhost:<PORT>, http://127.0.0.1:<PORT> (dev) and
#                           https://localhost:8443, https://127.0.0.1:8443 (the self-signed
#                           front, from the box itself or through an SSH tunnel)

ORIGINS_ENV = "CONSOLE_PUBLIC_ORIGIN"
SELF_SIGNED_FRONT_PORT = 8443
_DEFAULT_PORTS = {"http": 80, "https": 443}
_extra_hosts_provider: Callable[[], Iterable[str]] | None = None


def normalise_origin(value: str) -> str | None:
    """`scheme://host[:port]` in the form a browser's `location.origin` takes
    (lower-case scheme and host, no default port, no path), or None if `value`
    is not an http(s) origin."""
    if not isinstance(value, str):
        return None
    text = value.strip().rstrip("/")
    try:
        parts = urlsplit(text)
        port = parts.port
    except ValueError:
        return None
    scheme = (parts.scheme or "").lower()
    host = parts.hostname
    if scheme not in _DEFAULT_PORTS or not host:
        return None
    if parts.path or parts.query or parts.fragment or parts.username or parts.password:
        return None
    if ":" in host:
        host = f"[{host}]"
    if port is None or port == _DEFAULT_PORTS[scheme]:
        return f"{scheme}://{host}"
    return f"{scheme}://{host}:{port}"


def _host_of_public_entry(entry: str) -> str | None:
    """The host of one wizard `host[:port]` entry (the port there is the game's)."""
    entry = entry.strip()
    if not entry:
        return None
    if entry.startswith("["):
        inner, closed, _ = entry[1:].partition("]")
        return f"[{inner}]" if closed and inner else None
    if entry.count(":") > 1:
        return f"[{entry}]"
    return entry.partition(":")[0] or None


def allowed_origins() -> frozenset[str]:
    """Every origin a sign-in event may name, from configuration only."""
    out: set[str] = set()
    port = os.environ.get("PORT", "8101").strip() or "8101"
    candidates = [
        f"http://localhost:{port}", f"http://127.0.0.1:{port}",
        f"https://localhost:{SELF_SIGNED_FRONT_PORT}", f"https://127.0.0.1:{SELF_SIGNED_FRONT_PORT}",
    ]
    candidates += os.environ.get(ORIGINS_ENV, "").split(",")
    domain = os.environ.get("AXENSTAX_DOMAIN", "").strip()
    if domain:
        candidates.append(f"https://{domain}")
    hosts: list[str] = []
    if _extra_hosts_provider is not None:
        try:
            hosts = list(_extra_hosts_provider())
        except Exception:  # a broken server.env must not stop sign-in at the other origins
            log.warning("couldn't read the server's public address for sign-in origins")
    for entry in hosts:
        host = _host_of_public_entry(entry)
        if host:
            candidates += [f"https://{host}:{SELF_SIGNED_FRONT_PORT}", f"https://{host}"]
    for c in candidates:
        n = normalise_origin(c)
        if n:
            out.add(n)
    return frozenset(out)


def _b64url(b: bytes) -> str:
    return base64.urlsafe_b64encode(b).rstrip(b"=").decode("ascii")


def _b64url_decode(s: str) -> bytes:
    pad = (-len(s)) % 4
    return base64.urlsafe_b64decode(s + ("=" * pad))


# Audience separator — prefix every HMAC input with the exact use-case so
# tokens can never cross-verify. Currently only one audience (cookie) since
# the fragment-token audience went away with signet-login adoption.
_AUD_COOKIE = b"v1:cookie:"


def _hmac_mac(
    aud: bytes,
    pubkey: str,
    expires_ts: int,
    np_flag: str | None = None,
    handle_b64: str | None = None,
) -> bytes:
    assert _hmac_secret is not None, "auth.configure() must be called at startup"
    parts = [pubkey, str(expires_ts)]
    if np_flag is not None:
        parts.append(np_flag)
    if handle_b64 is not None:
        parts.append(handle_b64)
    body = aud + "|".join(parts).encode("ascii")
    return _hmac.new(_hmac_secret, body, hashlib.sha256).digest()


# Same character class as Signet's name sanitiser (src/lib/url-auth.ts).
# Letters/digits/marks plus a few punctuation marks; control chars stripped.
_HANDLE_MAX_LEN = 64
_HANDLE_DROP_RE = re.compile(r"[\x00-\x1f\x7f]")


def _sanitise_handle(raw: str | None) -> str:
    """Mirror Signet's `display_name` sanitisation: strip control chars, cap at 64."""
    if not raw:
        return ""
    cleaned = _HANDLE_DROP_RE.sub("", raw).strip()
    return cleaned[:_HANDLE_MAX_LEN]


def mint_session_cookie(
    pubkey: str,
    from_np: bool = False,
    handle: str = "",
    expires_ts: int | None = None,
) -> tuple[str, int]:
    """Return (cookie_value, expires_ts).

    Value format: `<b64url(hmac)>.<pubkey>.<expires_ts>.<np_flag>.<b64url(handle)>`
    where np_flag is "1" or "0" and handle is the persona display-name from Signet
    (UTF-8 → b64url, may be empty string when not shared). HMAC covers all four
    payload fields — none of the trailing bytes are forgeable.

    Cookies minted before the handle field was added (4 segments instead of 5)
    are still accepted by `verify_session_cookie` for the duration of their TTL
    so existing sign-ins don't get bumped.

    Note on `from_np`: signet-login v0.7.1 doesn't surface the natural-person
    fallback flag, so callers currently always pass `from_np=False`. Until
    the signet-login maintainer's upstream exposes it (see MESSAGE-FROM-AXENSTAX §0 2026-05-20),
    the cookie always carries `np_flag=0`. The HMAC still covers the field so
    we don't have to change the format when it's surfaced later.
    """
    assert _hmac_secret is not None, "auth.configure() must be called at startup"
    if expires_ts is None:
        expires_ts = int(time.time()) + COOKIE_TTL
    np_flag = "1" if from_np else "0"
    handle_clean = _sanitise_handle(handle)
    handle_b64 = _b64url(handle_clean.encode("utf-8")) if handle_clean else ""
    mac = _hmac_mac(_AUD_COOKIE, pubkey, expires_ts, np_flag, handle_b64)
    return f"{_b64url(mac)}.{pubkey}.{expires_ts}.{np_flag}.{handle_b64}", expires_ts


def verify_session_cookie(value: str) -> tuple[str, bool, str] | None:
    """Return (pubkey, from_np, handle) if the cookie HMAC verifies and hasn't expired, else None.

    Accepts both the 5-segment format (with handle) and the legacy 4-segment
    format (no handle field) — the latter for cookies minted before this
    field was added. Legacy cookies return handle="".
    """
    if _hmac_secret is None:
        return None
    if not value:
        return None
    parts = value.split(".")
    if len(parts) == 4:
        mac_b64, pubkey, exp_str, np_flag = parts
        handle_b64 = None
    elif len(parts) == 5:
        mac_b64, pubkey, exp_str, np_flag, handle_b64 = parts
    else:
        return None
    if len(pubkey) != 64 or not all(c in "0123456789abcdef" for c in pubkey):
        return None
    if np_flag not in ("0", "1"):
        return None
    try:
        expires_ts = int(exp_str)
    except ValueError:
        return None
    if expires_ts < time.time():
        return None
    try:
        expected = _hmac_mac(_AUD_COOKIE, pubkey, expires_ts, np_flag, handle_b64)
        provided = _b64url_decode(mac_b64)
    except Exception:
        return None
    if not _hmac.compare_digest(expected, provided):
        return None
    handle = ""
    if handle_b64:
        try:
            handle = _b64url_decode(handle_b64).decode("utf-8")
        except Exception:
            return None
    return pubkey, (np_flag == "1"), handle


def _spend_challenge(challenge: str, now: int | None = None) -> bool:
    """Mark `challenge` spent. False if it already was. Caller holds `_spent_lock`."""
    now = int(time.time()) if now is None else int(now)
    for c in [c for c, exp in _spent_challenges.items() if exp < now]:
        del _spent_challenges[c]
    if challenge in _spent_challenges:
        return False
    while len(_spent_challenges) >= MAX_SPENT_CHALLENGES:
        del _spent_challenges[next(iter(_spent_challenges))]  # oldest first (insertion order)
    _spent_challenges[challenge] = now + CHALLENGE_TTL + AUTH_EVENT_CLOCK_SKEW_TOLERANCE
    return True


@router.post("/challenge")
async def create_challenge():
    """Issue a server-bound 64-hex challenge for signet-login to sign over.

    Returns `{challenge, expires_at}`. The client passes `challenge` into
    `Signet.login({ challenge })` so the kind-21236 event we eventually verify
    has a `challenge` tag we issued. Without this binding, an attacker who
    intercepted a signed event could replay it; with it, replay requires a
    valid unspent server-issued challenge. Stateless: issuing one stores nothing,
    so there is no pool for anyone to fill.
    """
    challenge, expires_at = issue_challenge()
    return {"challenge": challenge, "expires_at": expires_at}


class VerifyBody(BaseModel):
    auth_event: dict = Field(alias="authEvent")
    display_name: str | None = Field(default=None, max_length=128, alias="displayName")

    class Config:
        populate_by_name = True


@router.post("/verify")
async def verify(
    request: Request,
    body: VerifyBody,
    x_requested_with: str | None = Header(default=None, alias="X-Requested-With"),
):
    """Verify a signet-login-delivered kind-21236 auth event and mint the session cookie.

    `signet-login` resolves `Signet.login()` (or `Signet.handleRedirectCallback()`)
    with a `SignetSession` containing a signed kind-21236 `authEvent` whose tags
    include `challenge`, `origin`, and `app`. The client POSTs that event here.
    The server:

      1. Validates `X-Requested-With: fetch` (CSRF defence)
      2. Verifies the event (schnorr sig + ID hash + challenge + origin + app + freshness)
      3. Spends the server-issued challenge so it can't be reused
      4. Sanitises the display_name (if shared)
      5. Mints the axenstax_session cookie

    Same trust level as the old `/auth/relay-complete` and `/auth/callback`
    paths, but with one endpoint instead of three.
    """
    if x_requested_with != "fetch":
        raise HTTPException(status_code=400, detail="missing X-Requested-With header")

    auth_event = body.auth_event
    if not isinstance(auth_event, dict):
        raise HTTPException(status_code=400, detail="authEvent must be an object")

    # Tags arrive verbatim from signet-login's session.authEvent.
    pubkey, error = verify_signet_auth_event(
        auth_event,
        expected_challenge="",  # filled in once we extract the challenge tag below
        expected_origin=allowed_origins(),
        expected_app=AUTH_EVENT_APP_NAME,
    )
    # Re-run verification once we know which challenge the client tried to use.
    # Why two passes? We need to peek at the challenge tag to look it up in
    # the spent set (which is what makes it single-use), but the
    # full verification has to *check* that the tag matches an expected value.
    # First pass discovers the tag, second pass enforces it.
    if pubkey is None and error != "challenge-mismatch":
        # Any non-challenge failure is a hard rejection — bad sig, bad shape,
        # stale event, wrong origin/app. Log and return.
        log.warning(
            f"verify rejected: {error} pubkey={(auth_event.get('pubkey', '') or '')[:16]}..."
        )
        raise HTTPException(status_code=403, detail=f"auth-event-invalid:{error}")

    # Find the challenge tag the client signed over.
    claimed_challenge = ""
    for tag in auth_event.get("tags", []):
        if isinstance(tag, list) and len(tag) >= 2 and tag[0] == "challenge" and isinstance(tag[1], str):
            claimed_challenge = tag[1].lower()
            break
    if not claimed_challenge or not _is_hex(claimed_challenge, 64):
        raise HTTPException(status_code=403, detail="auth-event-invalid:challenge-missing")

    # The challenge must be one we issued, still fresh, and not yet spent.
    if not challenge_is_ours(claimed_challenge):
        log.warning("verify rejected: unknown-challenge")
        raise HTTPException(status_code=403, detail="auth-event-invalid:unknown-challenge")
    async with _spent_lock:
        # Spend the challenge — single-use, regardless of verification outcome.
        if not _spend_challenge(claimed_challenge):
            log.warning("verify rejected: challenge already used")
            raise HTTPException(status_code=403, detail="auth-event-invalid:unknown-challenge")

    # Now run the full verification with the known-expected challenge.
    pubkey, error = verify_signet_auth_event(
        auth_event,
        expected_challenge=claimed_challenge,
        expected_origin=allowed_origins(),
        expected_app=AUTH_EVENT_APP_NAME,
    )
    if pubkey is None:
        log.warning(
            f"verify rejected: {error} pubkey={(auth_event.get('pubkey', '') or '')[:16]}..."
        )
        detail = f"auth-event-invalid:{error}"
        if error == "origin-mismatch":
            # The 2026-12 security review: name the setting in the error itself, so the operator
            # knows what to change without finding the login page's help or the README.
            detail += (f" (this console accepts a sign-in only at the addresses in {ORIGINS_ENV}; "
                       f"open it at one of them, or add this address to {ORIGINS_ENV} and restart the console)")
        raise HTTPException(status_code=403, detail=detail)

    handle_clean = _sanitise_handle(body.display_name)
    if handle_clean:
        log.info(f"verify OK: pubkey={pubkey[:16]}... handle={handle_clean!r}")
    else:
        log.info(f"verify OK: pubkey={pubkey[:16]}...")

    # `from_np` is not surfaced by signet-login v0.7.1 — see the signet-login upstream
    # ask in MESSAGE-FROM-AXENSTAX.md §0 2026-05-20. Cookie HMAC still covers
    # the field; we always pass False until the SDK exposes it.
    cookie_value, cookie_exp = mint_session_cookie(
        pubkey, from_np=False, handle=handle_clean,
    )
    # `expires_at` lets auth.js persist a JS-readable session marker
    # (`axenstax_session_until`) — Spec 32 Phase A. The HttpOnly cookie stays
    # the authoritative source; the marker is a UX hint for the offline path.
    response = JSONResponse({"ok": True, "pubkey": pubkey, "expires_at": cookie_exp})
    response.set_cookie(
        key=COOKIE_NAME,
        value=cookie_value,
        max_age=COOKIE_TTL,
        httponly=True,
        secure=_request_is_https(request),
        samesite="strict",
        path="/",
    )
    return response


@router.get("/whoami")
async def whoami(request: Request):
    """Return the pubkey the server trusts for this browser, or 401.

    Used by auth.js's cached-pubkey fast path: before booting WASM with a
    pubkey read from localStorage, the client GETs here to verify the
    session cookie actually matches the cached value. Prevents a stale or
    planted localStorage entry from booting WASM with an attacker-chosen
    pubkey.
    """
    cookie = request.cookies.get(COOKIE_NAME, "")
    verified = verify_session_cookie(cookie)
    if verified is None:
        raise HTTPException(status_code=401, detail="no valid session")
    pubkey, from_np, handle = verified
    # Sliding session (Spec 32 Phase A): re-mint with a fresh COOKIE_TTL expiry
    # on each authenticated boot, so an active player never lapses. `expires_at`
    # lets auth.js persist the `axenstax_session_until` marker.
    cookie_value, cookie_exp = mint_session_cookie(
        pubkey, from_np=from_np, handle=handle,
    )
    response = JSONResponse({
        "pubkey": pubkey,
        "from_np": from_np,
        "handle": handle,
        "expires_at": cookie_exp,
    })
    response.set_cookie(
        key=COOKIE_NAME,
        value=cookie_value,
        max_age=COOKIE_TTL,
        httponly=True,
        secure=_request_is_https(request),
        samesite="strict",
        path="/",
    )
    return response


@router.post("/logout")
async def logout(
    request: Request,
    x_requested_with: str | None = Header(default=None, alias="X-Requested-With"),
):
    """Clear the session cookie. Idempotent — succeeds whether a cookie was
    present or not.

    CSRF defence: requires `X-Requested-With: fetch` so a cross-origin form
    post can't sign a user out (annoying but real). Same posture as
    /auth/verify.

    The localStorage cached pubkey lives client-side and is the JS caller's
    responsibility to clear; auth.js's `axenstax_signout` helper does both.
    """
    if x_requested_with != "fetch":
        raise HTTPException(status_code=400, detail="missing X-Requested-With header")
    response = JSONResponse({"ok": True})
    # Match the Set-Cookie attributes used at mint time (path, samesite,
    # secure on HTTPS) so browsers actually overwrite the existing cookie
    # rather than leaving it because of an attribute mismatch.
    response.set_cookie(
        key=COOKIE_NAME,
        value="",
        max_age=0,
        expires=0,
        httponly=True,
        secure=_request_is_https(request),
        samesite="strict",
        path="/",
    )
    return response
