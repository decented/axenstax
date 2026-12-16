#!/usr/bin/env bash
# Start Caddy + the Axe'n'Stax game server, and forward SIGTERM so the world saves
# cleanly on `docker stop`.
#
# New in the setup-wizard build (docs/superpowers/specs/2026-06-21-server-setup-wizard-design.md):
#   • First-run GATE — Caddy (hence the Operator Console at /admin) comes up
#     immediately, but the engine WAITS until the operator finishes the setup
#     wizard (the console writes .identity/setup-complete). That way the operator's
#     chosen game mode + kind-of-place apply to the FIRST world, with no throwaway
#     default world. Set AXENSTAX_SKIP_WIZARD=1 to boot on the compose defaults (no
#     gate). It still needs AXENSTAX_PUBLIC_HOST or AXENSTAX_DOMAIN, or it waits (see
#     ADDRESS GATE below).
#   • CONFIG SOURCE — before launching, the engine sources .identity/server.env
#     (shell-quoted AXENSTAX_* overrides the console wrote); these win over the
#     compose defaults.
#   • RESTART-WATCHER — .identity/restart cycles the engine (re-sourcing the env);
#     .identity/reset-world archives the world so it's recreated fresh in a newly
#     chosen mode. Both are honoured here because the console runs in a SEPARATE
#     container and can't `docker restart` the engine itself.
#   • PUBLISHED WORLDS — the console leaves a published world whole as <id>.published,
#     and it goes in here, while no engine runs: one still running would save the old
#     world over it as it stopped.
#   • ADDRESS GATE — the engine refuses to boot without the address players use
#     (AXENSTAX_PUBLIC_HOST / AXENSTAX_DOMAIN), and an engine that exits takes the
#     container with it. So with no address the box waits here, console up, until
#     compose or the console (server.env) names one.
#
# NB: not `set -e` — the supervise loop handles failures itself.
set -uo pipefail

WORLDS="${AXENSTAX_WORLDS_DIR:-/worlds}"
IDDIR="$WORLDS/.identity"
mkdir -p "$WORLDS" /certs "$IDDIR"
# Tells the console that this entrypoint puts published worlds in (worlds.py).
: > "$IDDIR/takes-published"

# Pick the TLS front. With AXENSTAX_DOMAIN set (a VPS with a real DNS name),
# use the ACME Caddyfile — Caddy fetches a real Let's Encrypt cert, no warning.
# Otherwise fall back to the self-signed :8443 front (LAN / no-domain).
if [ -n "${AXENSTAX_DOMAIN:-}" ]; then
    CADDYFILE=/etc/caddy/Caddyfile.domain
    echo "[entrypoint] ACME mode — serving https://${AXENSTAX_DOMAIN} (needs :80 + :443 reachable)"
else
    CADDYFILE=/etc/caddy/Caddyfile
    if [ ! -s /certs/server.crt ] || [ ! -s /certs/server.key ]; then
        echo "[entrypoint] generating self-signed TLS cert…"
        openssl req -x509 -newkey rsa:2048 -nodes \
            -keyout /certs/server.key -out /certs/server.crt -days 3650 \
            -subj "/CN=axenstax-server" \
            -addext "subjectAltName=DNS:localhost,IP:127.0.0.1" >/dev/null 2>&1
    fi
fi

SERVER_PID=""
CADDY_PID=""
# An address named in compose stays good alongside whatever the wizard adds.
COMPOSE_PUBLIC_HOST="${AXENSTAX_PUBLIC_HOST:-}"
# The Server Card switch is the dashboard's (console.json, re-read live). Only an
# explicit AXENSTAX_ANNOUNCE in compose (or --announce) may force it on; a value an
# older console wrote into server.env must not, or turning the card off in the
# dashboard changes nothing (2026-12 security review, D3).
COMPOSE_ANNOUNCE="${AXENSTAX_ANNOUNCE:-}"

# No player addresses in the container log (red line: we never collect IPs). The
# engine's WebSocket listener names the peer address on connect and on a refused or
# failed handshake; keep that module to errors only unless the operator sets
# RUST_LOG themselves (2026-12 security review, D7: the engine fix drops the address
# from those lines; this keeps older engines quiet too).
export RUST_LOG="${RUST_LOG:-info,axenstax_engine::ws_transport=error}"

shutdown() {
    echo "[entrypoint] shutting down…"
    [ -n "$SERVER_PID" ] && kill -TERM "$SERVER_PID" 2>/dev/null || true
    [ -n "$SERVER_PID" ] && wait "$SERVER_PID" 2>/dev/null || true
    [ -n "$CADDY_PID" ] && kill -TERM "$CADDY_PID" 2>/dev/null || true
    exit 0
}
trap shutdown TERM INT

# Stop the game server for a restart: SIGTERM saves the world first, so give it
# the same time `docker stop` is allowed (stop_grace_period, 120 s), then SIGKILL
# so a wedged server can't hang the restart with the engine down.
STOP_SECS="${AXENSTAX_STOP_SECS:-120}"
stop_engine() {
    [ -n "$SERVER_PID" ] || return 0
    kill -TERM "$SERVER_PID" 2>/dev/null || true
    waited=0
    while kill -0 "$SERVER_PID" 2>/dev/null && [ "$waited" -lt $((STOP_SECS * 5)) ]; do
        sleep 0.2
        waited=$((waited + 1))
    done
    if kill -0 "$SERVER_PID" 2>/dev/null; then
        echo "[entrypoint] game server still running ${STOP_SECS}s after SIGTERM — killing it"
        kill -KILL "$SERVER_PID" 2>/dev/null || true
    fi
    wait "$SERVER_PID" 2>/dev/null || true
}

# Caddy front (HTTPS + static + /admin console + ws proxy). Started FIRST so the
# Operator Console is reachable while the engine waits for first-run setup.
caddy run --config "$CADDYFILE" --adapter caddyfile &
CADDY_PID=$!

# ── first-run gate ──────────────────────────────────────────────────────────────
# The engine doesn't create/serve a world until the operator finishes setup (the
# console writes .identity/setup-complete). Skip with AXENSTAX_SKIP_WIZARD=1.
if [ "${AXENSTAX_SKIP_WIZARD:-0}" != "1" ]; then
    announced=0
    while [ ! -f "$IDDIR/setup-complete" ]; do
        if ! kill -0 "$CADDY_PID" 2>/dev/null; then
            echo "[entrypoint] caddy exited while waiting for setup — aborting"
            exit 1
        fi
        if [ "$announced" = 0 ]; then
            echo "[entrypoint] waiting for first-run setup — open /admin and finish the wizard…"
            announced=1
        fi
        sleep 3
    done
fi

# The console writes shell-quoted AXENSTAX_* overrides here; sourced AFTER the
# base (compose) env is in place, so the wizard's choices win.
load_engine_env() {
    unset AXENSTAX_PUBLIC_HOST
    if [ -f "$IDDIR/server.env" ]; then
        # shellcheck disable=SC1090
        set -a; . "$IDDIR/server.env"; set +a
    fi
    if [ -n "$COMPOSE_ANNOUNCE" ]; then
        export AXENSTAX_ANNOUNCE="$COMPOSE_ANNOUNCE"
    else
        unset AXENSTAX_ANNOUNCE
    fi
    wizard_host="${AXENSTAX_PUBLIC_HOST:-}"
    export AXENSTAX_PUBLIC_HOST="${COMPOSE_PUBLIC_HOST}${COMPOSE_PUBLIC_HOST:+${wizard_host:+,}}${wizard_host}"
}

# ── address gate ────────────────────────────────────────────────────────────────
wait_for_public_address() {
    announced=0
    while :; do
        load_engine_env
        [ -n "${AXENSTAX_PUBLIC_HOST}${AXENSTAX_DOMAIN:-}" ] && break
        if ! kill -0 "$CADDY_PID" 2>/dev/null; then
            echo "[entrypoint] caddy exited while waiting for an address — aborting"
            exit 1
        fi
        if [ "$announced" = 0 ]; then
            echo "[entrypoint] waiting for this server's public address: enter it in the console at /admin, or set AXENSTAX_PUBLIC_HOST in compose (a domain or public IP; a LAN IP or localhost is valid too)"
            : > "$IDDIR/awaiting-public-host"
            announced=1
        fi
        sleep 3
    done
    rm -f "$IDDIR/awaiting-public-host"
}

# ── put published worlds in ─────────────────────────────────────────────────────
# Only with no engine running. The world each one replaces, as its engine last saved
# it, is kept as <id>.bak until the next publish. Cut short between the two renames,
# the next start finishes it.
take_published() {
    for new in "$WORLDS"/*.published; do
        [ -f "$new/world.dat" ] || continue
        slot="${new%.published}"
        if [ -e "$slot" ]; then
            rm -rf "$slot.bak"
            if ! mv -T "$slot" "$slot.bak"; then
                echo "[entrypoint] couldn't set ${slot} aside — the published world waits for the next start"
                continue
            fi
        fi
        if mv -T "$new" "$slot"; then
            echo "[entrypoint] published world is in → ${slot}"
        else
            echo "[entrypoint] couldn't put the published world in — keeping the one that was there"
            [ -e "$slot.bak" ] && mv -T "$slot.bak" "$slot"
        fi
        sync "$WORLDS" 2>/dev/null || true
    done
}

# ── launch the engine (sourcing the wizard's chosen config) ─────────────────────
launch_engine() {
    wait_for_public_address
    # Honour a one-shot fresh-world request: the operator chose a new kind of place
    # that needs a brand-new world (game mode is baked in at world creation). The
    # current world is ARCHIVED (renamed aside), never deleted — recoverable.
    if [ -f "$IDDIR/reset-world" ]; then
        rm -f "$IDDIR/reset-world"
        wdir="$WORLDS/${AXENSTAX_WORLD:-server-world}"
        if [ -d "$wdir" ]; then
            ts="$(date +%Y%m%d-%H%M%S)"
            echo "[entrypoint] archiving world → ${wdir}.archived-${ts}"
            mv "$wdir" "${wdir}.archived-${ts}" 2>/dev/null || true
        fi
    fi
    # Before the published worlds: a publish that lands after this asks again.
    rm -f "$IDDIR/restart"
    take_published
    echo "[entrypoint] starting game server (gamemode=${AXENSTAX_GAMEMODE:-survival}, showcase=${AXENSTAX_SHOWCASE:-0})"
    axenstax-engine --server &
    SERVER_PID=$!
}
launch_engine

# ── supervise: honour restart requests; exit if caddy/engine die otherwise ──────
while true; do
    sleep 2
    # Operator asked for a clean restart (new config / fresh world).
    if [ -f "$IDDIR/restart" ]; then
        echo "[entrypoint] restart requested — cycling the game server"
        stop_engine
        launch_engine
        continue
    fi
    # Caddy died → the box is unusable; let the container restart.
    if ! kill -0 "$CADDY_PID" 2>/dev/null; then
        echo "[entrypoint] caddy exited — shutting down"
        shutdown
    fi
    # Engine exited on its own (crash / clean exit; save already flushed) → restart container.
    if [ -n "$SERVER_PID" ] && ! kill -0 "$SERVER_PID" 2>/dev/null; then
        echo "[entrypoint] game server exited — shutting down"
        shutdown
    fi
done
