#!/usr/bin/env python3
"""Axe'n'Stax — marketing landing site (port 8096).

Public-facing product front door. Lives on axenstax.com in production. Routes:
`/` (pitch + Play), `/will-it-run` (WebGPU check), `/roadmap` (product roadmap),
`/more-games` (Android downloads), `/safety` (for parents), `/support` ("Support the project" — Lightning tip, merch,
contribute). Points out at the game, learn, wiki, and docs/project. The in-person
merch claim site is deliberately UNLINKED — reachable only by direct code URL.
"""

import asyncio
import html
import logging
import os
import re
from contextlib import asynccontextmanager, suppress
from pathlib import Path

from dotenv import load_dotenv
from fastapi import FastAPI, HTTPException, Request
from fastapi.responses import HTMLResponse, Response, StreamingResponse
from fastapi.staticfiles import StaticFiles
from fastapi.templating import Jinja2Templates

from releases import MORE_GAMES, ReleaseCatalogue

load_dotenv()
logging.basicConfig(level=os.environ.get("LOG_LEVEL", "WARNING").upper())
log = logging.getLogger(__name__)

BASE_DIR = Path(__file__).parent
CERTS_DIR = BASE_DIR / "certs"

PORT = int(os.environ.get("PORT", "8096"))
GAME_URL = os.environ.get("GAME_URL", "https://localhost:8094")
DOCS_URL = os.environ.get("DOCS_URL", "https://localhost:8095")
LEARN_URL = os.environ.get("LEARN_URL", "https://localhost:8098")
WIKI_URL = os.environ.get("WIKI_URL", "https://localhost:8097")
PROJECT_URL = os.environ.get("PROJECT_URL", "https://localhost:8099")
# The repo is public. Override with the SOURCE_URL env var only to point elsewhere.
SOURCE_URL = os.environ.get("SOURCE_URL", "").strip() or "https://github.com/decented/axenstax"
# Support page: Lightning tip target (LN address / LNURL — blank = "coming soon")
# and the future online shop (blank = "coming soon"). The merch claim site is
# deliberately NOT referenced here — it stays isolated, reachable only by code URL.
LIGHTNING_TIP = os.environ.get("LIGHTNING_TIP_ADDRESS", "").strip()
SHOP_URL = os.environ.get("SHOP_URL", "").strip()
# Patron "get in touch" — a full href (mailto:… / https://… / nostr:…). Patronage
# is a relationship, so this is a contact, not a checkout. Blank = "coming soon".
PATRON_CONTACT = os.environ.get("PATRON_CONTACT", "").strip()

catalogue = ReleaseCatalogue(MORE_GAMES, BASE_DIR / "data" / "more-games.json")


@asynccontextmanager
async def lifespan(app):
    catalogue.load()
    refresh = asyncio.create_task(catalogue.run())
    try:
        yield
    finally:
        refresh.cancel()
        with suppress(asyncio.CancelledError):
            await refresh


app = FastAPI(title="Axe'n'Stax — Marketing", lifespan=lifespan)

# Tight baseline CSP. No external script origins; one stylesheet, no fetches.
_BASELINE_CSP = (
    "default-src 'self'; "
    "script-src 'self'; "
    "style-src 'self' 'unsafe-inline'; "
    "connect-src 'self'; "
    "img-src 'self' data:; "
    "font-src 'self' data:; "
    "object-src 'none'; "
    "base-uri 'self'; "
    "form-action 'self'; "
    "frame-src 'none'; "
    "frame-ancestors 'none'"
)


@app.middleware("http")
async def _add_security_headers(request, call_next):
    response = await call_next(request)
    response.headers.setdefault("X-Frame-Options", "DENY")
    response.headers.setdefault("X-Content-Type-Options", "nosniff")
    response.headers.setdefault("Referrer-Policy", "no-referrer")
    scheme = request.url.scheme or ""
    forwarded = request.headers.get("x-forwarded-proto", "").lower()
    if scheme == "https" or forwarded == "https":
        response.headers.setdefault(
            "Strict-Transport-Security", "max-age=31536000; includeSubDomains"
        )
    ctype = response.headers.get("content-type", "").lower()
    if "text/html" in ctype:
        response.headers.setdefault("Content-Security-Policy", _BASELINE_CSP)
    return response


app.mount("/static", StaticFiles(directory=str(BASE_DIR / "static")), name="static")
templates = Jinja2Templates(directory=str(BASE_DIR / "templates"))


def _base_context() -> dict:
    return {
        "game_url": GAME_URL, "docs_url": DOCS_URL, "learn_url": LEARN_URL,
        "wiki_url": WIKI_URL, "project_url": PROJECT_URL, "source_url": SOURCE_URL,
    }


def _lightning_qr_data_uri(payload: str):
    """Inline SVG-data-URI QR for the Lightning tip, generated server-side so it
    works under the tight CSP (img-src 'self' data:) with no external scripts.
    Returns None if there's no address or the QR lib isn't installed — the page
    then degrades to the copyable address text only."""
    if not payload:
        return None
    try:
        import segno
    except ImportError:
        return None
    try:
        return segno.make(payload, error="m").svg_data_uri(scale=5, border=2)
    except Exception:  # never let a QR hiccup take down the page
        return None


@app.get("/", response_class=HTMLResponse)
async def home(request: Request):
    return templates.TemplateResponse(request=request, name="home.html", context=_base_context())


@app.get("/will-it-run", response_class=HTMLResponse)
async def will_it_run(request: Request):
    """Self-serve WebGPU compatibility check. No sign-in required.

    Probes navigator.gpu.requestAdapter() in the browser and renders a
    green/red verdict with browser-specific remediation copy. Linked from
    the marketing hero hint so testers can validate their setup before
    bothering with Signet.
    """
    return templates.TemplateResponse(
        request=request, name="will_it_run.html", context=_base_context()
    )


@app.get("/support", response_class=HTMLResponse)
async def support(request: Request):
    """Ways to back the open-source project — Lightning tip, merch, contribute.
    Framed as supporting the project, not a merch store."""
    ctx = _base_context()
    ctx.update({
        "lightning_tip": LIGHTNING_TIP,
        "tip_qr": _lightning_qr_data_uri(LIGHTNING_TIP),
        "shop_url": SHOP_URL,
        "patron_contact": PATRON_CONTACT,
    })
    return templates.TemplateResponse(request=request, name="support.html", context=ctx)


@app.get("/experiences", response_class=HTMLResponse)
async def experiences(request: Request):
    """Experiences — what they are, the two official ones (Hash Dash, Satori Rush),
    and the coming create-and-share. Product-side showcase of the scenario layer."""
    return templates.TemplateResponse(request=request, name="experiences.html", context=_base_context())


@app.get("/more-games", response_class=HTMLResponse)
async def more_games(request: Request):
    """More games — Android APK downloads for Stampede, Twang Thang and Cluster Flock.
    Each card has an anchor (stampede, twang-thang, cluster-flock) that the in-game lobby links to.
    The background catalogue follows the games' signed release announcements."""
    ctx = _base_context()
    ctx["games"] = [dict(g, size_mb=round(g["size_bytes"] / 1_000_000), slug=_slug(g)) for g in catalogue.view()]
    return templates.TemplateResponse(request=request, name="more_games.html", context=ctx)


def _slug(game: dict) -> str:
    return game["name"].lower().replace(" ", "-")


APK_MEDIA_TYPE = "application/vnd.android.package-archive"
_APK_NOT_READY = (
    "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\">"
    "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">"
    "<title>Just a moment</title></head><body>"
    "<h1>{name} is being checked</h1>"
    "<p>This site is still checking the newest download against the game's signed release. "
    "Please try again in a minute.</p>"
    "<p><a href=\"/more-games\">Back to More games</a></p></body></html>"
)


@app.api_route("/more-games/{slug}.apk", methods=["GET", "HEAD"])
async def more_games_apk(slug: str, request: Request):
    """The verified APK, served from this site with Android headers so phones save a
    real .apk (the public host answers application/zip). Until a verified file is
    stored, answer 503 and ask the player to try again shortly: this site never hands
    out bytes it has not checked against the signed release, so it no longer redirects
    to the public host, whose download the browser does not check (2026-12 security
    review, D9). The file is opened here and streamed from the open handle, so a prune
    or replace after this point cannot fail the response. Nothing is logged: the site
    keeps no request logs."""
    game = next((g for g in catalogue.view() if _slug(g) == slug), None)
    if game is None:
        raise HTTPException(status_code=404)
    opened = catalogue.open_apk(game["package"])
    if opened is None:
        return HTMLResponse(
            _APK_NOT_READY.format(name=html.escape(game["name"])),
            status_code=503,
            headers={"Cache-Control": "no-cache", "Retry-After": "60"},
        )
    handle, size = opened
    version = re.sub(r"[^A-Za-z0-9._-]", "_", game["version"])
    headers = {
        "Cache-Control": "no-cache",
        "Content-Length": str(size),
        "Content-Disposition": f'attachment; filename="{game["name"].replace(" ", "")}-{version}.apk"',
    }
    if request.method == "HEAD":
        handle.close()
        return Response(media_type=APK_MEDIA_TYPE, headers=headers)

    async def body():
        try:
            while chunk := await asyncio.to_thread(handle.read, 1 << 20):
                yield chunk
        finally:
            handle.close()

    return StreamingResponse(body(), media_type=APK_MEDIA_TYPE, headers=headers)


@app.get("/roadmap", response_class=HTMLResponse)
async def roadmap(request: Request):
    """Product roadmap — 'what you can look forward to DOING' (experience voice).
    Deliberately shares no sentence with the engineering roadmap on .org; see
    docs/foundations/2026-06-08-site-content-architecture.md §4a."""
    return templates.TemplateResponse(request=request, name="roadmap.html", context=_base_context())


@app.get("/safety", response_class=HTMLResponse)
async def safety(request: Request):
    """For parents — is-this-gambling, real-Bitcoin-and-kids, what sign-in is, and
    privacy. The gatekeeper audience for a kids' game that mentions Bitcoin."""
    return templates.TemplateResponse(request=request, name="safety.html", context=_base_context())


@app.get("/privacy", response_class=HTMLResponse)
async def privacy(request: Request):
    """The one shared /privacy page for all six sites (2026-09-28 audit fix,
    go-live MUST #20) — every other site links here via MARKETING_URL rather
    than carrying its own copy. States exactly and only what the code does
    today. Signed off by the owner 2026-10-04 (DRAFT banner removed)."""
    return templates.TemplateResponse(request=request, name="privacy.html", context=_base_context())


if __name__ == "__main__":
    import uvicorn
    cert = CERTS_DIR / "cert.pem"
    key = CERTS_DIR / "key.pem"
    ssl_kwargs = {}
    if cert.exists() and key.exists():
        ssl_kwargs = {"ssl_certfile": str(cert), "ssl_keyfile": str(key)}
    uvicorn.run(app, host="0.0.0.0", port=PORT, log_level="info", access_log=False, **ssl_kwargs)
