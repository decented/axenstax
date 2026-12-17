#!/usr/bin/env python3
"""The console's HTTP boundary, driven through the real ASGI app in-process (no
server, no httpx): the 2026-12 security review's console items.

    ../console/.venv/bin/python test_http_security.py

  D1   sign-in origin comes from configuration, never from the Host header
  D2   bodies are capped before parsing; the cookie API refuses before reading
  D4   Forget / Purge queue an erasure for the engine and say it is pending
  D5   turning session history off erases what was kept
  D6   an admin can neither demote an owner nor move another admin
  D13  publish: bound to this server, one event one publish (through the route)
  D14  publish / export act only on a served world
  D15  issuing sign-in challenges stores nothing, so nobody can fill a pool
"""

import asyncio
import io
import json
import os
import sys
import tarfile
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).parent
sys.path.insert(0, str(HERE))

_TMP = Path(tempfile.mkdtemp(prefix="console-http-"))
os.environ["AXENSTAX_WORLDS_DIR"] = str(_TMP / "worlds")
os.environ.pop("AXENSTAX_IDENTITY_DIR", None)
os.environ["AXENSTAX_WORLD"] = "server-world"
os.environ["CONSOLE_PUBLIC_ORIGIN"] = "https://box.example:8443"
os.environ.pop("AXENSTAX_DOMAIN", None)
os.environ.pop("CONSOLE_DATA_DIR", None)
os.environ["PORT"] = "8101"

from test_publish_auth import _keypair, make_event  # noqa: E402  (signing helpers)

_fails = 0


def check(cond, msg):
    global _fails
    if cond:
        print(f"  ok  — {msg}")
    else:
        _fails += 1
        print(f" FAIL — {msg}")


# Keys: the primary owner (signs the attestation), a listed owner, two admins, the
# server's runtime key.
OWNER_KP, OWNER = _keypair(b"\x11" * 32)
_O2_KP, OWNER2 = _keypair(b"\x12" * 32)
ADMIN_KP, ADMIN = _keypair(b"\x21" * 32)
_A2_KP, ADMIN2 = _keypair(b"\x22" * 32)
_SRV_KP, SERVER = _keypair(b"\x31" * 32)

IDDIR = _TMP / "worlds" / ".identity"
IDDIR.mkdir(parents=True)
(IDDIR / "attestation.json").write_text(json.dumps(
    make_event(OWNER_KP, OWNER, kind=30420, tags=[["d", SERVER], ["name", "test"]])
))

import identity  # noqa: E402

(IDDIR / "owners.txt").write_text(identity.npub_encode(OWNER2) + "\n")
(IDDIR / "admins.txt").write_text(identity.npub_encode(ADMIN) + "\n" + identity.npub_encode(ADMIN2) + "\n")

import app as appmod  # noqa: E402
import auth  # noqa: E402

APP = appmod.app


# ─────────────────────────────── in-process ASGI driver ───────────────────────────────


def call(method, path, *, headers=None, body=b"", chunks=None, host="box.example:8443"):
    """(status, body_bytes, bytes_the_app_pulled). `chunks` is any iterable of byte
    strings, sent as one chunked body (no Content-Length)."""
    hdrs = [(b"host", host.encode())]
    for k, v in (headers or {}).items():
        hdrs.append((k.lower().encode("latin-1"), v.encode("latin-1")))
    if chunks is None:
        hdrs.append((b"content-length", str(len(body)).encode()))
        chunks = [body]
    it = iter(chunks)
    pulled = {"n": 0, "done": False}

    async def receive():
        if pulled["done"]:
            return {"type": "http.disconnect"}
        try:
            c = next(it)
        except StopIteration:
            pulled["done"] = True
            return {"type": "http.request", "body": b"", "more_body": False}
        pulled["n"] += len(c)
        return {"type": "http.request", "body": c, "more_body": True}

    out = []

    async def send(m):
        out.append(m)

    scope = {
        "type": "http", "asgi": {"version": "3.0"}, "http_version": "1.1",
        "method": method, "scheme": "http", "path": path, "raw_path": path.encode(),
        "query_string": b"", "root_path": "", "headers": hdrs,
        "client": ("127.0.0.1", 50000), "server": ("127.0.0.1", 8101),
    }
    asyncio.run(APP(scope, receive, send))
    status = next(m["status"] for m in out if m["type"] == "http.response.start")
    data = b"".join(m.get("body", b"") for m in out if m["type"] == "http.response.body")
    set_cookie = [v for m in out if m["type"] == "http.response.start"
                  for k, v in m.get("headers", []) if k == b"set-cookie"]
    return status, data, pulled["n"], set_cookie


def cookie_for(pubkey_hex):
    value, _ = auth.mint_session_cookie(pubkey_hex)
    return f"{auth.COOKIE_NAME}={value}"


def form_post(path, fields, pubkey_hex):
    from urllib.parse import urlencode
    body = urlencode(fields).encode()
    return call("POST", path, body=body, headers={
        "content-type": "application/x-www-form-urlencoded",
        "x-requested-with": "fetch",
        "cookie": cookie_for(pubkey_hex),
    })


def new_challenge():
    status, data, _, _ = call("POST", "/auth/challenge")
    assert status == 200, status
    return json.loads(data)["challenge"]


def signin(origin, host, challenge=None):
    challenge = challenge or new_challenge()
    ev = make_event(OWNER_KP, OWNER, kind=21236, content="",
                    tags=[["challenge", challenge], ["origin", origin]])
    return call("POST", "/auth/verify", body=json.dumps({"authEvent": ev}).encode(), host=host,
                headers={"content-type": "application/json", "x-requested-with": "fetch"})


# ─────────────────────────────── D1 ───────────────────────────────


def test_d1_origin_is_configured_not_taken_from_host():
    print("test_d1_origin_is_configured_not_taken_from_host")
    status, data, _, cookies = signin("https://evil.example", host="evil.example")
    check(status == 403 and b"origin-mismatch" in data,
          f"an event for the attacker's page, posted with its Host, is refused: {status} {data[:80]}")
    check(b"CONSOLE_PUBLIC_ORIGIN" in data, f"the refusal names the setting to change: {data[:200]}")
    check(not cookies, "and no cookie is set")
    status, data, _, cookies = signin("https://box.example:8443", host="evil.example")
    check(status == 200 and cookies, f"the configured origin signs in whatever the Host: {status}")
    status, _, _, _ = signin("https://BOX.example:8443/", host="box.example:8443")
    check(status == 200, "an origin differing only in case / trailing slash still matches")
    origins = auth.allowed_origins()
    check("http://localhost:8101" in origins and "https://localhost:8443" in origins,
          "the local defaults stay")
    (IDDIR / "server.env").write_text("AXENSTAX_PUBLIC_HOST='play.example.org,10.0.0.5:6767'\n")
    origins = auth.allowed_origins()
    check({"https://play.example.org:8443", "https://play.example.org",
           "https://10.0.0.5:8443"} <= origins, "the wizard's public address(es) count as configured")
    (IDDIR / "server.env").unlink()
    check("https://play.example.org" not in auth.allowed_origins(), "and only while recorded")
    os.environ["AXENSTAX_DOMAIN"] = "play.example.net"
    check("https://play.example.net" in auth.allowed_origins(), "AXENSTAX_DOMAIN counts")
    del os.environ["AXENSTAX_DOMAIN"]
    status, data, _, _ = call("GET", "/")
    check(status == 200 and b"https://box.example:8443" in data,
          "the sign-in page lists the addresses it accepts")


# ─────────────────────────────── D15 ───────────────────────────────


def test_d15_challenges_cannot_be_exhausted():
    print("test_d15_challenges_cannot_be_exhausted")
    statuses = {call("POST", "/auth/challenge")[0] for _ in range(1001)}
    check(statuses == {200}, f"1,001 challenges in a row are all issued: {statuses}")
    status, _, _, _ = signin("https://box.example:8443", host="box.example:8443")
    check(status == 200, "a sign-in still works after them")
    ch = new_challenge()
    check(signin("https://box.example:8443", "box.example:8443", ch)[0] == 200, "a challenge works once")
    status, data, _, _ = signin("https://box.example:8443", "box.example:8443", ch)
    check(status == 403 and b"unknown-challenge" in data, "and never twice")
    status, data, _, _ = signin("https://box.example:8443", "box.example:8443", "ab" * 32)
    check(status == 403 and b"unknown-challenge" in data, "a challenge we never issued is refused")
    old, _ = auth.issue_challenge(now=int(time.time()) - auth.CHALLENGE_TTL - 5)
    check(not auth.challenge_is_ours(old), "an expired challenge is not ours any more")


# ─────────────────────────────── D2 ───────────────────────────────


def _megabytes(n):
    block = b"\0" * (1024 * 1024)
    for _ in range(n):
        yield block


def _authz(world, sha, **kw):
    tags = [["world", world], ["x", sha], ["nonce", os.urandom(4).hex()], ["server", SERVER]]
    return make_event(OWNER_KP, OWNER, kind=auth.PUBLISH_AUTHZ_KIND, tags=tags, **kw)


def test_d2_bodies_are_capped_before_parsing():
    print("test_d2_bodies_are_capped_before_parsing")
    cap = appmod._body_cap("POST", "/api/world/server-world/publish")
    check(cap <= 64 * 1024 * 1024 + 64 * 1024, f"the publish cap is the engine's 64 MiB world bound: {cap}")
    # A chunked 129 MiB upload with a valid authorization: cut off at the cap.
    ev = _authz("server-world", "ab" * 32)
    boundary = "b0undary"
    head = (f"--{boundary}\r\nContent-Disposition: form-data; name=\"archive\"; filename=\"w.axeworld\"\r\n"
            "Content-Type: application/octet-stream\r\n\r\n").encode()

    def body():
        yield head
        yield from _megabytes(129)

    status, _, pulled, _ = call("POST", "/api/world/server-world/publish", chunks=body(), headers={
        "content-type": f"multipart/form-data; boundary={boundary}",
        "x-axenstax-publish-authz": json.dumps(ev),
    })
    check(status == 413, f"a chunked 129 MiB publish is refused 413: {status}")
    check(pulled <= cap + 1024 * 1024 + len(head), f"and no more than the cap was read: {pulled}")
    # No authorization: refused before a byte of the body is read.
    status, data, pulled, _ = call("POST", "/api/world/server-world/publish", chunks=body(), headers={
        "content-type": f"multipart/form-data; boundary={boundary}"})
    check(status == 403 and pulled == 0, f"a publish with no authz is refused unread: {status} {pulled}")
    # A forged authorization: refused before the body is read too.
    bad = dict(ev, sig="00" * 64)
    status, data, pulled, _ = call("POST", "/api/world/server-world/publish", chunks=body(), headers={
        "content-type": f"multipart/form-data; boundary={boundary}",
        "x-axenstax-publish-authz": json.dumps(bad)})
    check(status == 403 and pulled == 0, f"a forged authz is refused unread: {status} {pulled}")
    # An honest Content-Length over the cap: refused unread.
    huge = {"x-axenstax-publish-authz": json.dumps(ev), "content-length": str(200 * 1024 * 1024)}
    status, _, pulled, _ = call("POST", "/api/world/server-world/publish", chunks=iter(()), headers=huge)
    check(status == 413 and pulled == 0, f"a declared 200 MiB body is refused unread: {status} {pulled}")
    # /auth/verify with 1 MiB of chunked JSON (no sign-in possible there): 413.
    status, _, pulled, _ = call("POST", "/auth/verify", chunks=_megabytes(1), headers={
        "content-type": "application/json", "x-requested-with": "fetch"})
    check(status == 413 and pulled <= 1024 * 1024, f"a 1 MiB sign-in body is refused 413: {status}")
    # The cookie API: no session, no body read.
    status, _, pulled, _ = call("POST", "/api/settings", chunks=_megabytes(2), headers={
        "content-type": "application/x-www-form-urlencoded", "x-requested-with": "fetch"})
    check(status == 403 and pulled == 0, f"a signed-out POST to the API is refused unread: {status} {pulled}")
    # And a signed-in one still works.
    status, data, _, _ = form_post("/api/settings", {"server_name": "Kept"}, OWNER)
    check(status == 200 and json.loads(data)["settings"]["server_name"] == "Kept",
          f"a signed-in settings change still works: {status}")


# ─────────────────────────────── D13 / D14 through the route ───────────────────────────────


def _axeworld():
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w:gz") as tf:
        for name, data in (("world_meta.json", b"{}"), ("world.dat", b"dat")):
            ti = tarfile.TarInfo(name)
            ti.size = len(data)
            tf.addfile(ti, io.BytesIO(data))
    return buf.getvalue()


def _publish(world, archive, event):
    boundary = "xYz"
    body = (f"--{boundary}\r\nContent-Disposition: form-data; name=\"archive\"; filename=\"w.axeworld\"\r\n"
            "Content-Type: application/octet-stream\r\n\r\n").encode() + archive + f"\r\n--{boundary}--\r\n".encode()
    return call("POST", f"/api/world/{world}/publish", body=body, headers={
        "content-type": f"multipart/form-data; boundary={boundary}",
        "x-axenstax-publish-authz": json.dumps(event)})


def test_d13_d14_publish_route():
    print("test_d13_d14_publish_route")
    import hashlib
    archive = _axeworld()
    sha = hashlib.sha256(archive).hexdigest()
    ev = _authz("server-world", sha)
    status, data, _, _ = _publish("server-world", archive, ev)
    check(status == 200, f"a valid publish is installed: {status} {data[:120]}")
    status, data, _, _ = _publish("server-world", archive, ev)
    check(status == 403 and b"replayed" in data, f"the same event again is refused: {status} {data[:80]}")
    ev_other = make_event(OWNER_KP, OWNER, kind=auth.PUBLISH_AUTHZ_KIND, tags=[
        ["world", "server-world"], ["x", sha], ["server", "cd" * 32]])
    status, data, _, _ = _publish("server-world", archive, ev_other)
    check(status == 403 and b"audience-mismatch" in data, "an event for another server is refused")
    profile = _TMP / "worlds" / "profile"
    profile.mkdir(exist_ok=True)
    (profile / "keep").write_text("precious")
    status, _, _, _ = _publish("profile", archive, _authz("profile", sha))
    check(status == 400 and (profile / "keep").read_text() == "precious",
          "a publish to the engine's profile folder is refused and leaves it alone")
    status, _, _, _ = _publish("not-served", archive, _authz("not-served", sha))
    check(status == 400, "a publish to a world this server does not serve is refused")
    status, _, _, _ = call("GET", "/api/world/not-served/export", headers={"cookie": cookie_for(OWNER)})
    check(status == 400, "and so is its export")


# ─────────────────────────────── D6 ───────────────────────────────


def test_d6_admin_cannot_demote_owners_or_admins():
    print("test_d6_admin_cannot_demote_owners_or_admins")
    npub = identity.npub_encode
    status, _, _, _ = form_post("/api/team/moderator/add", {"npub": npub(OWNER2)}, ADMIN)
    check(status == 403, f"an admin cannot move a listed owner to moderator: {status}")
    check(npub(OWNER2) in identity.role_members("owner"), "the owner is still in owners.txt")
    status, _, _, _ = form_post("/api/team/moderator/add", {"npub": npub(OWNER)}, ADMIN)
    check(status == 403, "nor the primary owner")
    status, _, _, _ = form_post("/api/team/moderator/add", {"npub": npub(ADMIN2)}, ADMIN)
    check(status == 403 and npub(ADMIN2) in identity.role_members("admin"),
          f"nor another admin: {status}")
    _kp, newcomer = _keypair(b"\x41" * 32)
    status, _, _, _ = form_post("/api/team/moderator/add", {"npub": npub(newcomer)}, ADMIN)
    check(status == 200, "an admin can still add a new moderator")
    status, _, _, _ = form_post("/api/team/moderator/add", {"npub": npub(ADMIN2)}, OWNER)
    check(status == 200 and npub(ADMIN2) in identity.role_members("moderator"),
          f"an owner can demote an admin: {status}")


# ─────────────────────────────── D4 / D5 ───────────────────────────────


def _sessions(*npubs):
    (IDDIR / "sessions.jsonl").write_text("".join(
        json.dumps({"npub": n, "connect_unix": 1, "disconnect_unix": 2}) + "\n" for n in npubs))


def test_d4_d5_erasure_is_queued_for_the_engine():
    print("test_d4_d5_erasure_is_queued_for_the_engine")
    a, b = identity.npub_encode("aa" * 32), identity.npub_encode("bb" * 32)
    queue = IDDIR / "forget"
    queue.unlink(missing_ok=True)
    _sessions(a, b)
    status, data, _, _ = form_post("/api/forget", {"npub": a}, OWNER)
    check(status == 200 and json.loads(data)["erasure_pending"], "Forget answers that the erasure is pending")
    check(queue.read_text().split() == [a], "the npub is queued for the engine, which owns the log")
    check(a not in (IDDIR / "sessions.jsonl").read_text(), "and the file is rewritten too (engine stopped)")
    status, _, _, _ = form_post("/api/forget", {"npub": "x\ny"}, OWNER)
    check(status == 400, "a line break cannot reach the queue")
    queue.unlink()
    _sessions(a, b)
    status, data, _, _ = form_post("/api/forget", {"npub": b.upper()}, OWNER)
    check(status == 200 and queue.read_text().split() == [b], "an upper-case paste is queued as the engine's lower case")
    check(b not in (IDDIR / "sessions.jsonl").read_text(), "and its sessions are rewritten out of the log")
    queue.rename(IDDIR / "forget.applying")
    check(identity.erasure_pending(), "an erasure the engine is applying is still pending")
    (IDDIR / "forget.applying").unlink()
    check(not identity.erasure_pending(), "nothing queued or applying: not pending")
    status, data, _, _ = form_post("/api/purge-history", {}, OWNER)
    check(status == 200 and queue.read_text().split()[-1] == "*", "Purge queues '*'")
    status, data, _, _ = call("GET", "/dashboard", headers={"cookie": cookie_for(OWNER)})
    check(b"Erasure requested" in data, "the dashboard says the erasure is pending")
    queue.unlink()
    identity.save_settings({"privacy_level": "sessions", "privacy_retention_days": 30})
    _sessions(a, b)
    identity.save_settings({"privacy_level": "none", "privacy_retention_days": 0})
    check(queue.exists() and queue.read_text().split() == ["*"], "turning history off queues '*' (D5)")
    check((IDDIR / "sessions.jsonl").read_text() == "", "and empties the kept log")
    queue.unlink()
    identity.save_settings({"server_name": "x"})
    check(not queue.exists(), "an unrelated settings change queues nothing")


def main():
    for t in (test_d1_origin_is_configured_not_taken_from_host,
              test_d15_challenges_cannot_be_exhausted,
              test_d2_bodies_are_capped_before_parsing,
              test_d13_d14_publish_route,
              test_d6_admin_cannot_demote_owners_or_admins,
              test_d4_d5_erasure_is_queued_for_the_engine):
        t()
    print()
    if _fails:
        print(f"{_fails} check(s) FAILED")
        sys.exit(1)
    print("all console HTTP security checks passed")


if __name__ == "__main__":
    main()
