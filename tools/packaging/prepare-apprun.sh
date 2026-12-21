#!/usr/bin/env bash
# cargo-packager 0.11.8 caches AppRun as 0764, then copies it with the
# build umask. A 0022 umask leaves 0744. The AppImage launcher needs 0755.
# Seed only the x86-64 launcher from the same upstream asset as the packager.
set -euo pipefail
[[ $(uname -s) == Linux && $(uname -m) == x86_64 ]] || exit 0
cache="${XDG_CACHE_HOME:-$HOME/.cache}"
[[ "$cache" == /* ]] || cache="$HOME/.cache"
dir="$cache/.cargo-packager/AppImage"
mkdir -p "$dir"
launcher="$dir/AppRun-x86_64"
digest=f30140a43a0a59e46db21bdefdf749b9e9f2c6946e92afabbacf98b8ae73fb4f
verify() {
    printf '%s  %s\n' "$digest" "$1" | sha256sum --check --status
}
if [[ ! -e "$launcher" ]]; then
    tmp=$(mktemp "$dir/.AppRun.XXXXXXXX")
    trap 'rm -f -- "$tmp"' EXIT
    curl --fail --location --silent --show-error --retry 3 \
        https://github.com/tauri-apps/binary-releases/releases/download/apprun-old/AppRun-x86_64 \
        -o "$tmp"
    verify "$tmp" || { echo "Unexpected AppRun download digest" >&2; exit 1; }
    chmod 0755 "$tmp"
    mv -T -- "$tmp" "$launcher"
fi
[[ -f "$launcher" && ! -L "$launcher" ]] && verify "$launcher" || {
    echo "Unexpected cached AppRun at $launcher. Check the file before repackaging." >&2
    exit 1
}
chmod 0755 "$launcher"
