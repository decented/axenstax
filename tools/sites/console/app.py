#!/usr/bin/env python3
"""Axe'n'Stax — Operator Console (web sidecar, port 8101).

The web management surface for a dedicated server operator. Resolves Operator
Console amendment B-0: the engine has no HTTP server, so this is a separate
FastAPI sidecar that manages the exact on-disk policy files the engine reloads
every ~5s (see `identity.py`). Zero engine change.

Auth: the operator signs in with their **own npub** via signet-login (the same
flow the game site uses). Only the npub the server's attestation chains to may
manage the server — every other signed-in identity is refused.

Lives on the dedicated server's domain at `/admin` (Caddy reverse-proxies to
this service). See README.md + docs/operators/operator-console.md.
"""

import asyncio
import base64
import binascii
import hashlib
import json
import logging
import os
import re
import time
from pathlib import Path

from fastapi import FastAPI, File, Form, Header, HTTPException, Request, UploadFile
from fastapi.responses import HTMLResponse, JSONResponse, RedirectResponse, Response
from fastapi.staticfiles import StaticFiles
from fastapi.templating import Jinja2Templates
from starlette.datastructures import UploadFile as FormFile

import identity
import studio
import wizard
import worlds
from auth import (
    COOKIE_NAME,
    allowed_origins,
    claim_publish_event,
    configure as configure_auth,
    publish_event_used,
    router as auth_router,
    verify_publish_authorization,
    verify_session_cookie,
)
from body_limits import BodyLimitMiddleware, cookie_from_scope

logging.basicConfig(level=logging.INFO)
log = logging.getLogger("console")

BASE_DIR = Path(__file__).parent
PORT = int(os.environ.get("PORT", "8101"))
# Public path this app is mounted under, when behind a reverse proxy that strips
# the prefix (Caddy `handle_path /admin/*`). "" = served at root (local dev). The
# templates set <base href> to this so all relative URLs resolve correctly, and
# server-side redirects are prefixed with it.
BASE = os.environ.get("CONSOLE_BASE_PATH", "").rstrip("/")
BASE_HREF = (BASE + "/") if BASE else "/"
# Where the HMAC session secret + challenge state live (writable; defaults under
# the identity dir so it persists with the server's data).
DATA_DIR = Path(os.environ.get("CONSOLE_DATA_DIR", str(identity.identity_dir() / "console-web")))

app = FastAPI(title="Axe'n'Stax Operator Console")
app.mount("/static", StaticFiles(directory=str(BASE_DIR / "static")), name="static")
templates = Jinja2Templates(directory=str(BASE_DIR / "templates"))

configure_auth(templates, DATA_DIR, public_hosts=wizard.public_hosts)
app.include_router(auth_router)


# ─────────────────────────────── body limits (D2) ───────────────────────────────
# Every request body is capped before anything parses it, and the cookie API refuses
# a caller with no operator session before reading theirs (see body_limits.py).

PUBLISH_AUTHZ_HEADER = "X-Axenstax-Publish-Authz"
_PUBLISH_PATH = re.compile(r"^/api/world/[^/]+/publish$")
_MULTIPART_SLACK = 64 * 1024  # boundaries + part headers around the one file
SMALL_BODY_CAP = 64 * 1024     # every JSON/form route: the wizard, lists, settings, sign-in


def _body_cap(method: str, path: str) -> int:
    if _PUBLISH_PATH.match(path):
        return worlds.MAX_PUBLISH_UPLOAD_BYTES + _MULTIPART_SLACK
    if path == "/api/studio/upload":
        return studio._MAX_BYTES + _MULTIPART_SLACK
    return SMALL_BODY_CAP


def _body_gate(scope) -> tuple[int, str] | None:
    """Refuse, before its body is read, a write to the cookie API from a browser
    with no operator session, and a publish that carries no authorization header
    (the publish route verifies that header's signature before it reads the upload)."""
    method = scope.get("method", "GET").upper()
    path = scope.get("path", "")
    if method in ("GET", "HEAD", "OPTIONS") or not path.startswith("/api/"):
        return None
    if _PUBLISH_PATH.match(path):
        has_authz = any(k.lower() == PUBLISH_AUTHZ_HEADER.lower().encode("ascii")
                        for k, _ in scope.get("headers") or [])
        return None if has_authz else (403, "publish-unauthorized:missing-authz")
    verified = verify_session_cookie(cookie_from_scope(scope, COOKIE_NAME))
    if verified is None or verified[0].lower() not in identity.operator_pubkeys_hex():
        return (403, "not-operator")
    return None


app.add_middleware(BodyLimitMiddleware, cap_for=_body_cap, gate=_body_gate)


# ─────────────────────────────── operator gate ───────────────────────────────


def current_operator_npub(request: Request) -> str | None:
    """The operator npub IF this browser holds a valid session for an npub allowed
    as an operator — the attestation's PRIMARY operator OR the additional-operators
    allowlist (`operators.txt`). Returns the signed-in operator's own npub, else
    None. This is THE gate."""
    ops = identity.operator_pubkeys_hex()
    if not ops:
        return None  # server not provisioned — nobody is an operator yet
    verified = verify_session_cookie(request.cookies.get(COOKIE_NAME, ""))
    if verified is None:
        return None
    pubkey, _from_np, _handle = verified
    if pubkey.lower() not in ops:
        return None  # signed in, but not an operator of THIS server
    return identity.npub_encode(pubkey.lower())


def _require_operator(request: Request) -> str:
    npub = current_operator_npub(request)
    if npub is None:
        raise HTTPException(status_code=403, detail="not-operator")
    return npub


def _session_pubkey(request: Request) -> str | None:
    """The signed-in pubkey (hex) if the session cookie is valid, else None."""
    verified = verify_session_cookie(request.cookies.get(COOKIE_NAME, ""))
    return verified[0].lower() if verified else None


def _require_cap(request: Request, cap: str) -> str:
    """Require the signed-in operator to hold capability `cap`; return their pubkey
    hex. 403 if not signed in / not an operator / lacking the capability. This is
    the role gate behind every mutating endpoint."""
    pk = _session_pubkey(request)
    if pk is None or pk not in identity.operator_pubkeys_hex():
        raise HTTPException(status_code=403, detail="not-operator")
    if cap not in identity.caps_for(pk):
        raise HTTPException(status_code=403, detail=f"missing-capability:{cap}")
    return pk


def _require_fetch(x_requested_with: str | None) -> None:
    # CSRF defence — same posture as the game site's auth endpoints.
    if x_requested_with != "fetch":
        raise HTTPException(status_code=400, detail="missing X-Requested-With header")


# ─────────────────────────────── pages ───────────────────────────────


@app.get("/", response_class=HTMLResponse)
async def index(request: Request):
    summary = identity.identity_summary()
    if not summary.get("provisioned"):
        return templates.TemplateResponse(
            request=request,
            name="login.html",
            context={
                "summary": summary,
                "operator_npub": None,
                "unprovisioned": True,
                "base_href": BASE_HREF,
            },
        )
    if current_operator_npub(request) is not None:
        # First sign-in (no wizard record yet) → straight into the setup wizard.
        if wizard.is_first_run():
            return RedirectResponse(f"{BASE}/setup", status_code=303)
        return RedirectResponse(f"{BASE}/dashboard", status_code=303)
    return templates.TemplateResponse(
        request=request,
        name="login.html",
        context={
            "summary": summary,
            "operator_npub": summary.get("operator_npub"),
            "unprovisioned": False,
            "base_href": BASE_HREF,
            "sign_in_origins": sorted(allowed_origins()),
        },
    )


@app.get("/setup", response_class=HTMLResponse)
async def setup(request: Request):
    """The first-run (and re-run) server setup wizard. Operator-gated; needs the
    `settings` capability (owner/admin) — moderators can't reconfigure the server."""
    pk = _session_pubkey(request)
    if pk is None or pk not in identity.operator_pubkeys_hex():
        return RedirectResponse(BASE_HREF, status_code=303)
    if "settings" not in identity.caps_for(pk):
        # A moderator landed here (shouldn't, but be safe) — send them to the dashboard.
        return RedirectResponse(f"{BASE}/dashboard", status_code=303)
    return templates.TemplateResponse(
        request=request,
        name="setup.html",
        context={
            "base_href": BASE_HREF,
            "form": wizard.current_state_for_form(),
        },
    )


@app.get("/dashboard", response_class=HTMLResponse)
async def dashboard(request: Request):
    pk = _session_pubkey(request)
    if pk is None or pk not in identity.operator_pubkeys_hex():
        return RedirectResponse(BASE_HREF, status_code=303)
    caps = identity.caps_for(pk)
    summary = identity.identity_summary()
    return templates.TemplateResponse(
        request=request,
        name="dashboard.html",
        context={
            "base_href": BASE_HREF,
            "summary": summary,
            # who's looking + what they can do (template hides absent caps).
            "you_npub": identity.npub_encode(pk),
            "you_role": identity.role_of(pk),
            "caps": sorted(caps),
            "allowlist": identity.allowlist(),
            "allowlist_on": identity.allowlist_enabled(),
            "blocklist": identity.blocklist(),
            "require_signin": identity.require_signin(),
            "settings": identity.settings(),
            "telemetry": identity.telemetry(),
            # Team panel: editable role members per role + the immutable primary owner.
            "team": {r: identity.role_members(r) for r in identity.ROLE_FILES},
            "primary_owner_npub": summary.get("operator_npub"),
            # Studio / Gallery panel: the world's exhibit images on the volume.
            "studio_world": studio.world_name(),
            "studio_images": studio.list_images() if "studio" in caps else [],
            "studio_exhibits": studio.list_exhibits() if "studio" in caps else [],
            # World / Showcase panel.
            "world_status": studio.world_status() if "showcase" in caps else None,
            # Setup wizard: show a "finish setup" banner until it's completed, and a
            # findable "re-run setup" control (owner/admin only).
            "can_setup": "settings" in caps,
            "setup_complete": wizard.setup_complete(),
            "awaiting_public_host": wizard.awaiting_public_host(),
            # Use-case guide: the dashboard adapts to what kind of place this is, so
            # the operator can see at a glance who can do what.
            "server_type": wizard.server_type(),
            "is_gallery": wizard.is_gallery(),
            "visitors_open": studio.showcase_config().get("enabled", False) if "showcase" in caps else False,
        },
    )


# ─────────────────────────────── setup wizard (owner/admin) ───────────────────────────────


@app.post("/api/setup/apply")
async def setup_apply(
    request: Request,
    x_requested_with: str | None = Header(default=None, alias="X-Requested-With"),
):
    """Persist a completed wizard. Body is JSON: server_type, server_name, about,
    access, announce, keep_history, friends[], start_fresh_world."""
    _require_fetch(x_requested_with)
    pk = _require_cap(request, "settings")
    try:
        payload = await request.json()
    except Exception:
        raise HTTPException(400, "expected JSON body")
    if not isinstance(payload, dict):
        raise HTTPException(400, "expected a JSON object")
    # Stamp the operator who owns this world's content (recorded in the manifest).
    payload.setdefault("content_owner_npub", identity.npub_encode(pk))
    try:
        result = wizard.apply(payload)
    except ValueError as e:
        raise HTTPException(400, str(e))
    return JSONResponse(result)


@app.post("/api/world/create")
async def world_create(
    request: Request,
    x_requested_with: str | None = Header(default=None, alias="X-Requested-With"),
):
    """Initial publish — "Add a world". Generalises the setup wizard: name + kind
    (normal/gallery) + terrain (normal / flat+ground) + access. The engine
    (re)generates and serves that world; it's recorded in the manifest with the
    operator as content owner. Build spec §4 (POST /api/world/create)."""
    _require_fetch(x_requested_with)
    pk = _require_cap(request, "settings")
    try:
        payload = await request.json()
    except Exception:
        raise HTTPException(400, "expected JSON body")
    if not isinstance(payload, dict):
        raise HTTPException(400, "expected a JSON object")
    payload.setdefault("content_owner_npub", identity.npub_encode(pk))
    try:
        result = wizard.apply(payload)
    except ValueError as e:
        raise HTTPException(400, str(e))
    result["worlds"] = worlds.list_worlds()
    return JSONResponse(result)


@app.get("/api/worlds")
async def list_served_worlds(request: Request):
    """List the served worlds in the manifest, for the console's worlds panel.
    Build spec §4 (GET /api/worlds)."""
    _require_operator(request)
    return JSONResponse({"ok": True, "worlds": worlds.list_worlds()})


@app.get("/api/world/{world_id}/export")
async def world_export(request: Request, world_id: str):
    """Pull to edit — stream the served world packed as `.axeworld` so the operator
    can download, edit locally, and re-publish. The console packs the on-disk world
    folder at rest (engine stays HTTP-free). Build spec §4 (GET /api/world/<id>/export).

    Auth: `settings`-capable operator cookie (owner/admin) — export pulls the
    full world content, a content operation moderators don't hold, matching the
    publish gate. The signed-event variant (§3) lands with P3's game-driven
    publish path."""
    _require_cap(request, "settings")
    if not worlds.is_valid_world_id(world_id) or not worlds.is_served_world(world_id):
        raise HTTPException(400, "bad world id")
    try:
        data = await asyncio.to_thread(worlds.pack_world_dir, world_id)
    except worlds.WorldBusy as e:
        raise HTTPException(409, str(e)) from e
    if data is None:
        raise HTTPException(404, "no such world on this server")
    return Response(
        content=data,
        media_type="application/octet-stream",
        headers={"Content-Disposition": f'attachment; filename="{world_id}.axeworld"'},
    )


def _decode_publish_authz(value: str | None) -> dict:
    """The publish-authorization event from its header: JSON, or base64url of it."""
    if not value:
        raise HTTPException(403, "publish-unauthorized:missing-authz")
    text = value.strip()
    try:
        if not text.startswith("{"):
            text = base64.urlsafe_b64decode(text + "=" * (-len(text) % 4)).decode("utf-8")
        event = json.loads(text)
    except (ValueError, binascii.Error, UnicodeDecodeError):
        raise HTTPException(400, "authz must be a JSON event") from None
    if not isinstance(event, dict):
        raise HTTPException(400, "authz must be a JSON event")
    return event


@app.post("/api/world/{world_id}/publish")
async def world_publish(request: Request, world_id: str):
    """Update publish — the core publish-from-game path (build spec §3, §4).

    The game uploads the packed `.axeworld` (multipart, field `archive`) with an
    operator-signed authorization event in the `X-Axenstax-Publish-Authz` header
    (JSON or base64url JSON; NOT a cookie — the game isn't the console browser, so it
    carries its own proof). Everything in the event but the archive hash is checked
    BEFORE the upload is read (2026-12 security review, D2): signature, signer holds
    `settings`, this world, this server (`server` tag), freshness, and not already
    used. The upload is then read up to the cap, hashed, and checked against the
    event's `x` tag. The console unpacks the world into the slot, records it, and
    drops the restart sentinel so the engine reloads onto the new content."""
    if not worlds.is_valid_world_id(world_id) or not worlds.is_served_world(world_id):
        raise HTTPException(400, "bad world id")
    event = _decode_publish_authz(request.headers.get(PUBLISH_AUTHZ_HEADER))

    # Trusted-signer set = holders of the `settings` capability (owner/admin),
    # NOT every operator: a moderator holds only `access`, and the console's own
    # content routes (`world_create`, `setup_apply`) gate on `settings`. Publish
    # replaces world content, so it must match — otherwise a moderator key could
    # sign an authz for something the web console forbids them.
    signers = identity.pubkeys_with_cap("settings")
    server = identity.runtime_pubkey_hex()
    _operator, err = verify_publish_authorization(
        event, world_id, None, signers, server_pubkey_hex=server
    )
    if not err and publish_event_used(event):
        err = "replayed"
    if err:
        # One 403 for every authz failure — don't leak which check failed beyond
        # a short token (mirrors auth.py's verify error tokens).
        raise HTTPException(403, f"publish-unauthorized:{err}")

    # Only now is the body read. The middleware caps the bytes that arrive whatever
    # the headers say; the read below is capped again on the one file part.
    form = await request.form(max_files=1, max_fields=1)
    archive = form.get("archive")
    if not isinstance(archive, FormFile):
        raise HTTPException(400, "no archive")
    data = await archive.read(worlds.MAX_PUBLISH_UPLOAD_BYTES + 1)
    await form.close()
    if not data:
        raise HTTPException(400, "empty archive")
    if len(data) > worlds.MAX_PUBLISH_UPLOAD_BYTES:
        raise HTTPException(413, "archive too large")
    archive_sha = hashlib.sha256(data).hexdigest()

    operator, err = verify_publish_authorization(
        event, world_id, archive_sha, signers, server_pubkey_hex=server
    )
    if not err and not claim_publish_event(event):
        err = "replayed"
    if err:
        raise HTTPException(403, f"publish-unauthorized:{err}")

    ok, install_err = await asyncio.to_thread(worlds.install_published_world, world_id, data)
    if not ok:
        raise HTTPException(400, f"install-failed:{install_err}")

    # Record the publish on the manifest entry + cycle the engine onto it.
    entry = worlds.get_world(world_id) or {"id": world_id}
    entry["last_published_unix"] = int(time.time())
    entry["last_published_by"] = identity.npub_encode(operator)
    entry["last_published_hash"] = archive_sha
    worlds.record_world(entry)
    wizard.request_restart()

    log.info("Published world '%s' by operator %s", world_id, identity.npub_encode(operator))
    return JSONResponse({
        "ok": True,
        "world_id": world_id,
        "operator": identity.npub_encode(operator),
        "archive_sha256": archive_sha,
        "restart": True,
    })


@app.post("/api/public-host")
async def public_host_set(
    request: Request,
    public_host: str = Form(...),
    x_requested_with: str | None = Header(default=None, alias="X-Requested-With"),
):
    """The address players use: all the engine still needs when it is waiting for
    one, without re-running the wizard over the world."""
    _require_fetch(x_requested_with)
    _require_cap(request, "settings")
    try:
        return JSONResponse(wizard.set_public_host(public_host))
    except ValueError as e:
        raise HTTPException(400, str(e))


@app.post("/api/setup/skip")
async def setup_skip(
    request: Request,
    x_requested_with: str | None = Header(default=None, alias="X-Requested-With"),
):
    """The small-text 'skip for now' link — boot on defaults, keep nudging."""
    _require_fetch(x_requested_with)
    _require_cap(request, "settings")
    return JSONResponse(wizard.skip())


@app.post("/api/setup/reset")
async def setup_reset(
    request: Request,
    x_requested_with: str | None = Header(default=None, alias="X-Requested-With"),
):
    """Re-run setup: flip the console record so `/` routes back to the wizard. The
    engine keeps running on its current config until the re-run is applied."""
    _require_fetch(x_requested_with)
    _require_cap(request, "settings")
    return JSONResponse(wizard.reset())


@app.post("/api/gallery/visitors")
async def gallery_visitors(
    request: Request,
    open: str = Form(...),
    x_requested_with: str | None = Header(default=None, alias="X-Requested-With"),
):
    """The gallery 'Build mode ⇄ Open to visitors' switch. Open = arm the web kiosk
    (showcase.json) so anyone opening the link is read-only; Build = disarm it so the
    operator can edit. Live (applies to a visitor the next time they open the link) —
    no world change, no restart."""
    _require_fetch(x_requested_with)
    _require_cap(request, "showcase")
    on = open.lower() in ("1", "true", "yes", "on")
    cfg = studio.set_showcase_config(on, "board", 0)
    return JSONResponse({"ok": True, "visitors_open": cfg.get("enabled", False)})


# ─────────────────────────────── policy API (operator-gated) ───────────────────────────────


@app.post("/api/list/{which}/{action}")
async def list_edit(
    which: str,
    action: str,
    request: Request,
    npub: str = Form(...),
    x_requested_with: str | None = Header(default=None, alias="X-Requested-With"),
):
    _require_fetch(x_requested_with)
    _require_cap(request, "access")
    if which not in ("allow", "block") or action not in ("add", "remove"):
        raise HTTPException(400, "bad request")
    try:
        if action == "add":
            identity.add_to_list(which, npub)
        else:
            identity.remove_from_list(which, npub)
    except ValueError as e:
        raise HTTPException(400, str(e))
    return JSONResponse({"ok": True, "allowlist": identity.allowlist(), "blocklist": identity.blocklist()})


@app.post("/api/allowlist/off")
async def allowlist_off(
    request: Request,
    x_requested_with: str | None = Header(default=None, alias="X-Requested-With"),
):
    """Turn the allowlist off (deletes whitelist.txt). Emptying the list does not:
    an empty allowlist admits nobody."""
    _require_fetch(x_requested_with)
    _require_cap(request, "access")
    try:
        identity.allowlist_off()
    except OSError as e:
        raise HTTPException(500, f"couldn't remove the allowlist: {e}")
    return JSONResponse({"ok": True, "allowlist_on": identity.allowlist_enabled()})


@app.post("/api/require-signin")
async def require_signin_set(
    request: Request,
    on: str = Form(...),
    x_requested_with: str | None = Header(default=None, alias="X-Requested-With"),
):
    _require_fetch(x_requested_with)
    _require_cap(request, "require_signin")
    identity.set_require_signin(on.lower() in ("1", "true", "yes", "on"))
    return JSONResponse({"ok": True, "require_signin": identity.require_signin()})


@app.post("/api/settings")
async def settings_set(
    request: Request,
    x_requested_with: str | None = Header(default=None, alias="X-Requested-With"),
):
    _require_fetch(x_requested_with)
    _require_cap(request, "settings")
    form = await request.form()
    updates: dict = {}
    if "server_name" in form:
        v = str(form["server_name"]).strip()
        updates["server_name"] = v or None
    for key in ("about", "region", "privacy_level"):
        if key in form:
            updates[key] = str(form[key]).strip()
    if "announce" in form:
        updates["announce"] = str(form["announce"]).lower() in ("1", "true", "yes", "on")
    if "max_players" in form:
        raw = str(form["max_players"]).strip()
        updates["max_players"] = int(raw) if raw.isdigit() else None
    if "privacy_retention_days" in form:
        raw = str(form["privacy_retention_days"]).strip()
        updates["privacy_retention_days"] = int(raw) if raw.isdigit() else 0
    saved = identity.save_settings(updates)
    return JSONResponse({"ok": True, "settings": saved})


@app.post("/api/kick")
async def kick(
    request: Request,
    npub: str = Form(...),
    x_requested_with: str | None = Header(default=None, alias="X-Requested-With"),
):
    _require_fetch(x_requested_with)
    _require_cap(request, "access")
    try:
        identity.queue_kick(npub)
    except ValueError as e:
        raise HTTPException(400, str(e))
    return JSONResponse({"ok": True})


@app.post("/api/forget")
async def forget(
    request: Request,
    npub: str = Form(...),
    x_requested_with: str | None = Header(default=None, alias="X-Requested-With"),
):
    _require_fetch(x_requested_with)
    _require_cap(request, "privacy")
    try:
        identity.forget_player(npub)
    except ValueError as e:
        raise HTTPException(400, str(e))
    return JSONResponse({"ok": True, "erasure_pending": identity.erasure_pending(),
                         "telemetry": identity.telemetry()})


@app.post("/api/purge-history")
async def purge_history(
    request: Request,
    x_requested_with: str | None = Header(default=None, alias="X-Requested-With"),
):
    _require_fetch(x_requested_with)
    _require_cap(request, "privacy")
    identity.purge_history()
    return JSONResponse({"ok": True, "erasure_pending": identity.erasure_pending(),
                         "telemetry": identity.telemetry()})


# ─────────────────────────────── team / roles (owner + admin) ───────────────────────────────


@app.post("/api/team/{role}/{action}")
async def team_edit(
    role: str,
    action: str,
    request: Request,
    npub: str = Form(...),
    x_requested_with: str | None = Header(default=None, alias="X-Requested-With"),
):
    _require_fetch(x_requested_with)
    if role not in identity.ROLE_FILES or action not in ("add", "remove"):
        raise HTTPException(400, "bad request")
    # You need the matching manage_<role>s capability (owner: all; admin: moderators).
    caller = _require_cap(request, f"manage_{role}s")
    # A key holds one role, so adding it to `role` takes it out of the one it has.
    # Moving a key out of a role needs that role's capability too: an admin may not
    # demote an owner or another admin (2026-12 security review, D6).
    target = identity.npub_decode(npub.strip())
    if target is None:
        raise HTTPException(400, "not a valid npub")
    current = identity.role_of(target)
    if (action == "add" and current is not None and current != role
            and f"manage_{current}s" not in identity.caps_for(caller)):
        raise HTTPException(403, f"missing-capability:manage_{current}s")
    try:
        if action == "add":
            identity.add_role_member(role, npub)
        else:
            identity.remove_role_member(role, npub)
    except ValueError as e:
        raise HTTPException(400, str(e))
    return JSONResponse(
        {"ok": True, "team": {r: identity.role_members(r) for r in identity.ROLE_FILES}}
    )


# ─────────────────────────────── studio / gallery (admin+) ───────────────────────────────


@app.get("/api/studio/images")
async def studio_images(request: Request):
    _require_cap(request, "studio")
    return JSONResponse(
        {"ok": True, "world": studio.world_name(), "images": studio.list_images()}
    )


@app.post("/api/studio/upload")
async def studio_upload(
    request: Request,
    file: UploadFile = File(...),
    x_requested_with: str | None = Header(default=None, alias="X-Requested-With"),
):
    _require_fetch(x_requested_with)
    _require_cap(request, "studio")
    data = await file.read()
    try:
        name = studio.save_image(file.filename or "upload.png", data)
    except ValueError as e:
        raise HTTPException(400, str(e))
    return JSONResponse({"ok": True, "name": name, "images": studio.list_images()})


@app.post("/api/studio/delete")
async def studio_delete(
    request: Request,
    name: str = Form(...),
    x_requested_with: str | None = Header(default=None, alias="X-Requested-With"),
):
    _require_fetch(x_requested_with)
    _require_cap(request, "studio")
    try:
        studio.delete_image(name)
    except ValueError as e:
        raise HTTPException(400, str(e))
    return JSONResponse({"ok": True, "images": studio.list_images()})


# ─────────────────────────────── world / showcase (admin+) ───────────────────────────────


@app.post("/api/showcase")
async def showcase_set(
    request: Request,
    enabled: str = Form(...),
    exit_action: str = Form("board"),
    auto_loop_secs: str = Form("0"),
    x_requested_with: str | None = Header(default=None, alias="X-Requested-With"),
):
    _require_fetch(x_requested_with)
    _require_cap(request, "showcase")
    cfg = studio.set_showcase_config(
        enabled.lower() in ("1", "true", "yes", "on"), exit_action, auto_loop_secs
    )
    return JSONResponse({"ok": True, "showcase": cfg})


@app.get("/healthz")
async def healthz():
    return {"ok": True, "provisioned": bool(identity.operator_pubkeys_hex())}


if __name__ == "__main__":
    import uvicorn

    uvicorn.run(app, host="0.0.0.0", port=PORT, access_log=False)
