#!/usr/bin/env bash
# ci-ssh-known-host.sh — pin the deploy box's SSH host key for CI.
#
# Replaces ci-ssh-keyscan.sh (2026-12 security review, D10). Scanning the key at
# deploy time trusted whatever answered on first contact, and then
# `StrictHostKeyChecking=yes` checked the box against that same key, so an on-path
# attacker could take the upload and make a deploy look successful. The expected key
# now comes from the repository, set once by whoever owns the box (until it is set, the old scan is used with a warning):
#
#   DEPLOY_HOST_KEY   (repository variable or secret) one or more lines, each either
#                     a full known_hosts line (`host keytype base64`) or just
#                     `keytype base64` (the host name is added here). Get it on the box
#                     with `cat /etc/ssh/ssh_host_ed25519_key.pub`, or from a machine
#                     that already trusts it with `ssh-keygen -F <host>`.
#
# Usage: DEPLOY_HOST_KEY=... ci-ssh-known-host.sh <host> [port]
# Env override (local testing): KNOWN_HOSTS_FILE (default ~/.ssh/known_hosts).
set -euo pipefail

host="${1:?usage: ci-ssh-known-host.sh <host> [port]}"
port="${2:-22}"

if [ -z "${DEPLOY_HOST_KEY:-}" ]; then
  # Not pinned yet: keep deploying as before (scan on first contact) and say so, so
  # the deploy never stops on this. Setting DEPLOY_HOST_KEY switches to the pin.
  echo "::warning::DEPLOY_HOST_KEY is not set, so the box's SSH host key is scanned at deploy time (trust on first use). Set DEPLOY_HOST_KEY to the box's public host key line to pin it." >&2
  exec bash "$(dirname "$0")/ci-ssh-keyscan.sh" "$host" "$port"
fi

ssh_dir="$HOME/.ssh"
known_hosts="${KNOWN_HOSTS_FILE:-$ssh_dir/known_hosts}"
mkdir -p "$(dirname "$known_hosts")"
chmod 700 "$(dirname "$known_hosts")" 2>/dev/null || true

if [ "$port" = "22" ]; then
  name="$host"
else
  name="[$host]:$port"
fi

tmp="$(mktemp)"
trap 'rm -f "$tmp"' EXIT
written=0
while IFS= read -r line || [ -n "$line" ]; do
  line="${line%$'\r'}"
  line="$(printf '%s' "$line" | sed 's/^[[:space:]]*//; s/[[:space:]]*$//')"
  [ -z "$line" ] && continue
  case "$line" in
    \#*) continue ;;
    ssh-*|ecdsa-*|sk-*) printf '%s %s\n' "$name" "$line" >> "$tmp" ;;
    *) printf '%s\n' "$line" >> "$tmp" ;;
  esac
  written=$((written + 1))
done <<< "$DEPLOY_HOST_KEY"

if [ "$written" -eq 0 ]; then
  echo "::error::DEPLOY_HOST_KEY holds no key line. Nothing was deployed." >&2
  exit 1
fi
if ! fingerprints="$(ssh-keygen -l -f "$tmp" 2>&1)"; then
  echo "::error::DEPLOY_HOST_KEY is not a valid host key line: ${fingerprints}. Nothing was deployed." >&2
  exit 1
fi
if ! ssh-keygen -F "$name" -f "$tmp" >/dev/null 2>&1; then
  echo "::error::DEPLOY_HOST_KEY names no key for ${name} (a full known_hosts line must start with that host). Nothing was deployed." >&2
  exit 1
fi

# Only the pinned key(s): nothing scanned, nothing from an earlier step.
cp "$tmp" "$known_hosts"
chmod 600 "$known_hosts"
echo "pinned ${written} host key line(s) for ${name}:"
printf '%s\n' "$fingerprints"
