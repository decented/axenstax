#!/usr/bin/env bash
# Exercise the same copy cargo-packager makes inside its generated AppDir.
# The first run downloads the pinned launcher into a disposable cache.
set -euo pipefail
[[ $(uname -s) == Linux && $(uname -m) == x86_64 ]] || exit 0
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
export XDG_CACHE_HOME="$work/cache"
prepare="$(dirname "$0")/prepare-apprun.sh"
launcher="$XDG_CACHE_HOME/.cargo-packager/AppImage/AppRun-x86_64"
umask 022
bash "$prepare"
cp "$launcher" "$work/new"
test "$(stat -c %a "$work/new")" = 755
chmod 0764 "$launcher"
cp "$launcher" "$work/before"
test "$(stat -c %a "$work/before")" = 744
bash "$prepare"
cp "$launcher" "$work/after"
test "$(stat -c %a "$work/after")" = 755
cmp "$work/before" "$work/after"
echo 'Clean and warm AppRun copies are 0755 with identical payloads'
printf 'unexpected' > "$launcher"
chmod 0600 "$launcher"
if bash "$prepare"; then exit 1; fi
test "$(stat -c %a "$launcher")" = 600
test "$(cat "$launcher")" = unexpected
echo 'Rejected unexpected cached bytes without changing them'
