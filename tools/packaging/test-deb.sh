#!/usr/bin/env bash
# Simulate an upgrade against isolated dpkg records, with no external sources.
set -euo pipefail
export LC_ALL=C
deb=$(realpath "${1:?pass the packaged amd64 deb}")
bash "$(dirname "$0")/check-deb.sh" "$deb"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cd "$tmp"
mkdir -p lists/partial archives/partial sources
touch empty.list
simulate() {
    apt-get -s --no-download -o Dir::Etc::sourcelist="$tmp/empty.list" \
        -o Dir::Etc::sourceparts="$tmp/sources" -o Dir::State::status="$tmp/status" \
        -o Dir::State::lists="$tmp/lists" -o Dir::Cache="$tmp" \
        -o Dir::Cache::pkgcache="" -o Dir::Cache::srcpkgcache="" install "$deb"
}
record() {
    printf 'Package: %s\nVersion: %s\nArchitecture: amd64\nStatus: install ok installed\nDescription: fixture\n\n' "$1" "$2"
}
{
    record axe-n-stax 0.10.0
    record libc6 2.39
    record libasound2t64 1.0.29
    record libgcc-s1 4.2
    record libudev1 183
} > minimum
cp minimum status
simulate > plan
grep -F 'Inst axe-n-stax [0.10.0]' plan
for pair in 2.39:2.38 1.0.29:1.0.28 4.2:4.1 183:182; do
    awk -v old="${pair%:*}" -v new="${pair#*:}" '$1 == "Version:" && $2 == old { $2 = new } { print }' minimum > status
    if simulate > plan 2>&1; then
        echo "Unexpected upgrade with version ${pair#*:}" >&2
        exit 1
    fi
    grep -F "(>= ${pair%:*})" plan
done
