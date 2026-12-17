"""Request-body limits for the Operator Console, enforced before anything parses a body.

2026-12 security review, D2: FastAPI parses a multipart (`File(...)`/`Form(...)`) or
JSON body in full before the route function runs, a chunked body skips any
`Content-Length` check, and uvicorn has no body limit of its own. So anyone who could
reach `/admin` could fill the disk the worlds share, or the host's memory, without
signing in. This ASGI middleware sits in front of every route and:

  1. refuses a body whose declared `Content-Length` is over the route's cap (413),
     without reading any of it;
  2. counts the bytes that actually arrive and stops at the cap (413), whatever the
     headers said, so a chunked or lying request is cut off too;
  3. for the cookie-authenticated API (`POST /api/...`), refuses a request that does
     not carry a signed-in operator's session (403) before reading its body.

The routes keep their own, finer checks (capabilities, the publish signature).
Caddy's `request_body` in both shipped Caddyfiles is the outer limit.
"""

from collections.abc import Awaitable, Callable
import json

Scope = dict
Message = dict
Receive = Callable[[], Awaitable[Message]]
Send = Callable[[Message], Awaitable[None]]


class _BodyTooLarge(Exception):
    pass


class BodyLimitMiddleware:
    """`cap_for(method, path)` gives the byte cap for a request; `gate(scope)` returns
    None to let it through, or `(status, detail)` to refuse it before its body is read."""

    def __init__(self, app, cap_for: Callable[[str, str], int],
                 gate: Callable[[Scope], tuple[int, str] | None]):
        self.app = app
        self.cap_for = cap_for
        self.gate = gate

    async def __call__(self, scope: Scope, receive: Receive, send: Send) -> None:
        if scope.get("type") != "http":
            await self.app(scope, receive, send)
            return
        method = scope.get("method", "GET").upper()
        path = scope.get("path", "")
        cap = self.cap_for(method, path)

        refusal = self.gate(scope)
        if refusal is not None:
            await _reply(send, refusal[0], refusal[1])
            return

        declared = _header(scope, b"content-length")
        if declared is not None:
            try:
                if int(declared) > cap:
                    await _reply(send, 413, "request body too large")
                    return
            except ValueError:
                await _reply(send, 400, "bad Content-Length")
                return

        state = {"received": 0, "too_large": False, "replied": False}

        async def limited_receive() -> Message:
            message = await receive()
            if message.get("type") == "http.request":
                state["received"] += len(message.get("body", b""))
                if state["received"] > cap:
                    state["too_large"] = True
                    raise _BodyTooLarge()
            return message

        async def guarded_send(message: Message) -> None:
            # Once the body ran over, whatever the app answers (FastAPI turns a failed
            # body read into a 400) is replaced by one 413.
            if state["too_large"]:
                if not state["replied"] and message.get("type") == "http.response.start":
                    state["replied"] = True
                    await _reply(send, 413, "request body too large")
                return
            if message.get("type") == "http.response.start":
                state["replied"] = True
            await send(message)

        try:
            await self.app(scope, limited_receive, guarded_send)
        except _BodyTooLarge:
            pass
        except Exception:
            if not state["too_large"]:
                raise
        if state["too_large"] and not state["replied"]:
            state["replied"] = True
            await _reply(send, 413, "request body too large")


def _header(scope: Scope, name: bytes) -> str | None:
    for k, v in scope.get("headers") or []:
        if k.lower() == name:
            return v.decode("latin-1")
    return None


def cookie_from_scope(scope: Scope, name: str) -> str:
    """The value of cookie `name` in the request, or ""."""
    raw = _header(scope, b"cookie") or ""
    for part in raw.split(";"):
        k, sep, v = part.strip().partition("=")
        if sep and k == name:
            return v
    return ""


async def _reply(send: Send, status: int, detail: str) -> None:
    body = json.dumps({"detail": detail}).encode("utf-8")
    await send({
        "type": "http.response.start",
        "status": status,
        "headers": [
            (b"content-type", b"application/json"),
            (b"content-length", str(len(body)).encode("ascii")),
            (b"connection", b"close"),
        ],
    })
    await send({"type": "http.response.body", "body": body})
