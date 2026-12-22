#!/usr/bin/env bash
# Analyse the packaged ELF without executing it. Run on the release baseline.
set -euo pipefail
export LC_ALL=C
[[ $# == 1 && -f "$1" ]] || { echo "Expected one .deb" >&2; exit 1; }
deb=$(realpath "$1")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
mkdir debian
touch debian/control
dpkg-deb -x "$deb" debian/axe-n-stax
engine=debian/axe-n-stax/usr/bin/axenstax-engine
test -x "$engine"
actual=$(dpkg-deb -f "$deb" Depends)
required=$(dpkg-shlibdeps -O "$engine")
required=${required#shlibs:Depends=}
if [[ -z "$required" || "$actual" != "$required" ]]; then
    printf 'Debian runtime dependency mismatch\nExpected: %s\nFound: %s\n' "$required" "$actual" >&2
    exit 1
fi
echo "Verified Depends: $actual"
