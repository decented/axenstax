#!/usr/bin/env bash
# Check the linked engine without executing it. Both Linux formats use it.
set -euo pipefail
export LC_ALL=C
limit=2.39
versions=$(readelf --wide --version-info "${1:?pass the Linux engine binary}" |
    sed -nE 's/.*Name: GLIBC_([0-9]+(\.[0-9]+)+) .*/\1/p' | sort -Vu)
[[ -n "$versions" ]] || { echo 'No glibc version requirements found' >&2; exit 1; }
highest=$(tail -n 1 <<< "$versions")
if ! printf '%s\n%s\n' "$highest" "$limit" | sort -V -C; then
    echo "Engine requires glibc $highest, above the Linux installer baseline $limit" >&2
    exit 1
fi
echo "Highest required glibc version $highest (limit $limit)"
