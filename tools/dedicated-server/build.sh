#!/usr/bin/env bash
# Build the Axe'n'Stax dedicated-server image.
#
# Compiles the release `--server` binary ON THE HOST (per CLAUDE.md: builds run on
# the host, not in the container), stages it with the static stub page (./web/) under
# ./stage/, then builds the Docker image. Re-run after engine changes.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
ENGINE="$ROOT/game/engine"
STAGE="$HERE/stage"

echo "==> [1/3] building release server binary"
( cd "$ENGINE" && CARGO_TARGET_DIR="$ROOT/build" cargo build --release --bin axenstax-engine )

echo "==> [2/3] staging artifacts (the binary and the static stub page; no wasm)"
rm -rf "$STAGE"
mkdir -p "$STAGE/web"
cp "$ROOT/build/release/axenstax-engine" "$STAGE/axenstax-engine"
cp -r "$HERE/web/." "$STAGE/web/"

echo "==> [3/3] building Docker images (server + console), tagged as the GHCR names"
( cd "$HERE" && docker compose -f docker-compose.build.yml build )

cat <<'EOF'

Done. The images are tagged ghcr.io/decented/axenstax-{server,operator-console}:latest,
so the pull file finds them locally — start the server with:

    cd tools/dedicated-server && docker compose up -d

Run the setup wizard at https://<this-box-ip>:8443/admin: it asks for the address
players use, which the game server won't start without (or set AXENSTAX_PUBLIC_HOST).

Then share, from any machine on the same network:

    Join → ws://<this-box-ip>:6767   (from the Axe'n'Stax desktop app)

A browser at https://<this-box-ip>:8443 sees only a page that says so.

EOF
