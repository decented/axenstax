#!/usr/bin/env python3
"""Configuration lints for fixes that live in config, not code (2026-12 security review).

Each check pins one fix so a later edit cannot quietly undo it. Standard library
only, so check.sh runs it on a bare python3:

    python3 tools/config_lints.py

Exit status 0 when every check holds; otherwise each broken one is printed with the
finding it guards.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WORKFLOWS = ROOT / ".github" / "workflows"
problems: list[str] = []


def read(rel: str) -> str:
    return (ROOT / rel).read_text(encoding="utf-8")


def check(ok: bool, finding: str, what: str) -> None:
    if not ok:
        problems.append(f"{finding}: {what}")


def admin_block(caddyfile: str) -> str:
    """The body of the `handle_path /admin/*` block (brace matched)."""
    start = caddyfile.find("handle_path /admin/*")
    if start < 0:
        return ""
    open_at = caddyfile.find("{", start)
    depth = 0
    for i in range(open_at, len(caddyfile)):
        depth += {"{": 1, "}": -1}.get(caddyfile[i], 0)
        if depth == 0:
            return caddyfile[open_at:i + 1]
    return ""


def workflows() -> dict[str, str]:
    return {p.name: p.read_text(encoding="utf-8") for p in sorted(WORKFLOWS.glob("*.yml"))}


# D2: the console's bodies are capped at the proxy as well as in the app.
for rel in ("tools/dedicated-server/Caddyfile", "tools/dedicated-server/Caddyfile.domain"):
    block = admin_block(read(rel))
    check(block.count("request_body") >= 3 and "max_size" in block, "D2",
          f"{rel}: /admin must cap request bodies (request_body max_size per route)")

# D3 and D7: the dashboard owns the Server Card switch; no client addresses in the log.
entry = read("tools/dedicated-server/entrypoint.sh")
check("unset AXENSTAX_ANNOUNCE" in entry, "D3",
      "entrypoint.sh must drop a stale AXENSTAX_ANNOUNCE from server.env")
check("axenstax_engine::ws_transport=error" in entry, "D7",
      "entrypoint.sh must default RUST_LOG to silence ws_transport's per-connection lines")

# D10: workflows pin the deploy host key through ci-ssh-known-host.sh.
for name, text in workflows().items():
    check("ssh-keyscan" not in text and "ci-ssh-keyscan" not in text, "D10",
          f"{name} must not scan SSH host keys (use ci-ssh-known-host.sh)")
    if "HETZNER_SSH_KEY" in text:
        check("ci-ssh-known-host.sh" in text and "DEPLOY_HOST_KEY" in text, "D10",
              f"{name} connects to the box, so it must pin DEPLOY_HOST_KEY")
# The old scan stays only as ci-ssh-known-host.sh's fallback while DEPLOY_HOST_KEY
# is unset (the deploy must never stop on it), and must warn when it runs.
known = (ROOT / "tools/sites/deploy/ci-ssh-known-host.sh").read_text(encoding="utf-8")
check("::warning::DEPLOY_HOST_KEY is not set" in known, "D10",
      "ci-ssh-known-host.sh must warn when it falls back to the scan")

# D17: pinned dependencies and tools.
for req in sorted((ROOT / "tools/sites").glob("*/requirements*.txt")):
    for n, line in enumerate(req.read_text(encoding="utf-8").splitlines(), 1):
        s = line.strip()
        if not s or s.startswith(("#", "--hash", "-r ", "--")):
            continue
        check(re.match(r"^[A-Za-z0-9_.\-\[\]]+==[^=\s]+", s) is not None, "D17",
              f"{req.relative_to(ROOT)}:{n} is not pinned with == ({s})")
console_req = read("tools/sites/console/requirements.txt")
check("--hash=sha256:" in console_req, "D17", "console requirements must carry hashes")
check("--require-hashes" in read("tools/sites/console/Dockerfile"), "D17",
      "the console image must install with --require-hashes")
for name, text in workflows().items():
    for m in re.finditer(r"^[^#\n]*?\bcargo install[^\n]*", text, re.M):
        check("--version" in m.group(0) and "--locked" in m.group(0), "D17",
              f"{name}: '{m.group(0).strip()}' must pin --version and use --locked")
    for m in re.finditer(r"^\s*-?\s*uses:\s*([^\s#]+)", text, re.M):
        ref = m.group(1)
        if ref.startswith("./") or ref.startswith("docker://"):
            continue
        check(re.search(r"@[0-9a-f]{40}$", ref) is not None, "D17",
              f"{name}: action {ref} must be pinned by commit SHA")
server_docker = read("tools/dedicated-server/Dockerfile")
check("sha512sum -c" in server_docker and "CADDY_SHA512_AMD64" in server_docker, "D17",
      "the server image must check Caddy's download against a pinned hash")
check("| tar" not in server_docker, "D17",
      "the server image must not pipe a download straight into tar")

# D18: the research viewer stays on this machine and never echoes its key.
viewer = read("tools/research-viewer/app.py")
check('host="127.0.0.1"' in viewer and '"0.0.0.0"' not in viewer, "D18",
      "the research viewer must bind 127.0.0.1")
check("settings.api_key" not in read("tools/research-viewer/templates/settings.html"), "D18",
      "the research viewer's settings page must not render the saved key")

# D21: the unsigned AppImage zsync channel stays retired.
for rel, text in [("tools/packaging/build-local.sh", read("tools/packaging/build-local.sh")),
                  ("tools/sites/docs/app.py", read("tools/sites/docs/app.py"))] + \
                 [(f".github/workflows/{n}", t) for n, t in workflows().items()]:
    check("zsync|" not in text and ".zsync'" not in text and '"*.zsync"' not in text
          and "_AUTOUPDATE_NAMES" not in text and "appimagetool -u" not in text, "D21",
          f"{rel} must not build, collect or serve the retired zsync channel")

if problems:
    for p in problems:
        print(f"config lint FAILED {p}")
    sys.exit(1)
print("config lints: all hold")
