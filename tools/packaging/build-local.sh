#!/usr/bin/env bash
# Build the Linux installers (AppImage + .deb) locally from the engine release binary.
# This is the solo-verifiable half of Track A: Linux signs/packages cleanly with no
# accounts. Windows/macOS go through the CI workflow (native-packages.yml).
#
#   tools/packaging/build-local.sh [formats...]   # default: appimage
#
# Output lands in tools/packaging/staging/ (gitignored).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
PKG_DIR="$ROOT/tools/packaging"
STAGING="$PKG_DIR/staging"
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/build}"
# linuxdeploy/appimagetool run with --appimage-extract-and-run, which unpacks
# into $TMPDIR and executes from there. On hosts where /tmp is mounted noexec
# (this laptop: tmpfs nosuid,nodev,noexec) that dies with "Permission denied",
# so point TMPDIR at the build tree, which is executable.
export TMPDIR="${TMPDIR:-$CARGO_TARGET_DIR/tmp}"; mkdir -p "$TMPDIR"

FORMATS=("${@:-appimage}")

echo "== building engine release binary =="
(cd "$ROOT/game/engine" && cargo build --release)
BIN="$CARGO_TARGET_DIR/release/axenstax-engine"
[ -x "$BIN" ] || { echo "engine binary not found at $BIN" >&2; exit 1; }

echo "== staging binary into $STAGING =="
rm -rf "$STAGING"
mkdir -p "$STAGING"
cp "$BIN" "$STAGING/axenstax-engine"

echo "== generating THIRD-PARTY-NOTICES.txt =="
# cargo-about isn't assumed to be installed on every dev machine — install it
# on demand, same as native-packages.yml does in CI.
# MUST land in $PKG_DIR itself, not $STAGING: cargo-packager chdirs into the
# config file's directory before resolving relative `resources` globs (same
# reason `icons` in packager.toml is relative to that directory, not --out-dir).
command -v cargo-about >/dev/null 2>&1 || cargo install cargo-about --features cli --locked
(cd "$ROOT/game/engine" && cargo about generate \
  "$PKG_DIR/about.hbs" -c "$PKG_DIR/about.toml" \
  -o "$PKG_DIR/THIRD-PARTY-NOTICES.txt")

echo "== packaging: ${FORMATS[*]} =="
# cargo-packager's -f takes one value per flag (Vec, no delimiter) — give each format its
# own -f, or it reads the 2nd as a subcommand.
fmt_args=()
for f in "${FORMATS[@]}"; do
    fmt_args+=(-f "$f")
    if [[ "$f" == appimage ]]; then
        bash "$PKG_DIR/prepare-apprun.sh"
        umask 022
    fi
done
cargo packager -c "$PKG_DIR/packager.toml" -o "$STAGING" "${fmt_args[@]}" --verbose
for f in "${FORMATS[@]}"; do
    if [[ "$f" == deb ]]; then
        bash "$PKG_DIR/check-deb.sh" "$STAGING"/*.deb
    fi
done

# The AppImage zsync auto-update channel (an unsigned `-latest-` AppImage + .zsync that
# AppImageUpdate would fetch with no signature check) is RETIRED (2026-12 security
# review, D21). The in-app updater follows the signed kind-30063 release event instead.

echo "== artifacts =="
find "$STAGING" -maxdepth 2 \( -name "*.AppImage" -o -name "*.deb" \) -print
