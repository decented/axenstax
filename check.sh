#!/usr/bin/env bash
# Axe'n'Stax verification harness. One command, green or red.
#
# Default: version parity, site Python tests, clippy + build + licence audit + test +
# trunk build + forbidden-symbol gate + bundle-size measure (5 MiB target, warns).
# With --smoke: also runs Playwright smoke against a running site.
# With --release: uses --release profile for cargo (slower, matches CI).
#
# The game site must already be running at https://localhost:8094 when --smoke
# is used. Start it with `tools/sites/start-all.sh` in another terminal.
#
# ── A gate that skips itself is worse than no gate ──────────────────────────
# It reads as a pass. v0.2.16 shipped with the bundle-size gate silently skipped
# because it was hidden behind a `tools/smoke/node_modules` check it never
# needed, and the run still printed ALL GREEN. So: every gate either RUNS or is
# counted a FAILURE, and the closing summary names exactly what was verified and
# what was not. Never add a gate whose "can't run" branch is a bare echo.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"

PROFILE_FLAG=""
PROFILE_LABEL="debug"
RUN_SMOKE=0

for arg in "$@"; do
    case "$arg" in
        --release) PROFILE_FLAG="--release"; PROFILE_LABEL="release" ;;
        --smoke) RUN_SMOKE=1 ;;
        -h|--help)
            echo "Usage: $0 [--release] [--smoke]"
            echo "  --release  use --release profile (slower, matches CI)"
            echo "  --smoke    run Playwright smoke (needs website running on :8094)"
            exit 0
            ;;
        *) echo "Unknown arg: $arg" >&2; exit 2 ;;
    esac
done

export PATH="$HOME/.cargo/bin:$PATH"

section() { printf "\n\033[1;36m== %s ==\033[0m\n" "$*"; }
ok()      { printf "\033[1;32mOK\033[0m %s\n" "$*"; }
fail()    { printf "\033[1;31mFAIL\033[0m %s\n" "$*" >&2; }

# Test runs leave multi-GB scratch dirs in $TMPDIR that nothing else removes
# (`axenstax-test-data-<pid>` is ~5 GB per run). Remove only those name
# patterns, and only when the trailing pid is no longer a live process, so a
# test run in flight elsewhere is never touched. Prints how much it freed.
clean_test_litter() {
    local dir="${TMPDIR:-/tmp}" before after d pid
    [ -d "$dir" ] || return 0
    before="$( { du -sk "$dir" 2>/dev/null || true; } | awk '{print $1+0}')"
    for d in "$dir"/axenstax-test-data-* "$dir"/axe_mirror_signet_* "$dir"/axenstax-signet-* "$dir"/axenstax-harness-*; do
        [ -d "$d" ] || continue
        pid="${d##*-}"
        case "$d" in */axe_mirror_signet_*) pid="${d##*_}" ;; esac
        case "$pid" in ''|*[!0-9]*) continue ;; esac
        # /proc/<pid> exists for any user's live process (kill -0 fails on
        # another user's). A run in another pid namespace (a sandbox) can still
        # look dead: run check.sh with its own TMPDIR in that case.
        [ -d "/proc/$pid" ] && continue
        kill -0 "$pid" 2>/dev/null && continue
        rm -rf -- "$d" 2>/dev/null || true
    done
    after="$( { du -sk "$dir" 2>/dev/null || true; } | awk '{print $1+0}')"
    echo "test litter in $dir: freed $(( (${before:-0} - ${after:-0}) / 1024 )) MiB"
}
clean_test_litter

failures=0
verified=()   # gates that actually ran and passed
notrun=()     # gates deliberately not run this invocation (opt-in only)

section "version parity"
# game/engine/Cargo.toml and tools/packaging/packager.toml MUST agree.
#
# cargo-packager stamps artefact NAMES from packager.toml, and the docs site
# derives the published version from those filenames — so a drift means the
# download page (and /download/latest.json, and therefore the in-game update
# indicator) advertises a version that is not what the binary reports.
#
# This is not hypothetical: v0.2.16 bumped only Cargo.toml, leaving packager.toml
# at 0.2.15. The published AppImage was v0.2.16 code wearing a 0.2.15 label for
# four days, and the in-game indicator would have reported "(dev)" on a
# perfectly current build. Cheap to check, silent and confusing when wrong.
engine_ver="$(grep -m1 '^version = ' game/engine/Cargo.toml | cut -d'"' -f2)"
packager_ver="$(grep -m1 '^version = ' tools/packaging/packager.toml | cut -d'"' -f2)"
if [ -n "$engine_ver" ] && [ "$engine_ver" = "$packager_ver" ]; then
    ok "engine and packager versions agree ($engine_ver)"
    verified+=("version parity")
else
    fail "version drift: game/engine/Cargo.toml=$engine_ver but tools/packaging/packager.toml=$packager_ver"
    failures=$((failures + 1))
fi

section "docs-site unit tests (/download/latest.json contract)"
# tools/sites/docs/versioning.py is deliberately pure (no FastAPI) so this runs
# on a bare python3 — no site venv, so it can never be "skipped in a fresh
# worktree". It is the server half of the contract the native in-game update
# indicator relies on; update_check.rs pins the client half.
if command -v python3 >/dev/null 2>&1; then
    if (cd tools/sites/docs && python3 -m unittest discover -s . -p 'test_*.py' -q); then
        ok "docs-site tests pass"
        verified+=("docs-site unit tests")
    else
        fail "docs-site tests failed"
        failures=$((failures + 1))
    fi
else
    fail "python3 not found — docs-site tests could NOT run"
    failures=$((failures + 1))
fi

section "config lints (security fixes kept in config)"
# tools/config_lints.py pins fixes that live in Caddyfiles, workflows, Dockerfiles
# and requirement files (proxy body caps, the pinned deploy host key, dependency
# pins, the retired zsync channel). Bare python3, standard library only.
if command -v python3 >/dev/null 2>&1 && python3 tools/config_lints.py; then
    ok "config lints hold"
    verified+=("config lints")
else
    fail "config lints failed (see above)"
    failures=$((failures + 1))
fi

section "site unit tests (console, game, marketing, claim)"
# Every site's own tests, each in that site's own venv (tools/sites/<site>/.venv,
# the one start.sh builds): the sites pin different FastAPI/Starlette versions, so
# one shared venv would test a combination nobody deploys. docs is NOT here — its
# gate above is deliberately venv-free and runs on a bare python3.
#
# Same rule as every other gate in this file: a missing prerequisite is a FAILURE
# with the exact fix printed, never a quiet skip. Venvs are not auto-created (a
# surprise pip install over the network); run the printed line once.
#
# Two runner styles, and they are NOT interchangeable:
#   pytest  — game, marketing, claim: plain `assert` tests.
#   script  — console: stdlib scripts whose check() counts failures and sets the
#             exit status from main(). Under pytest every function would "pass"
#             whatever it found, so they are run as scripts and the exit code
#             is what counts.
SITES_DIR="tools/sites"

# Registered sites: "<site>|<runner>|<modules the venv must import>|<pip args>"
site_tests=(
    "console|script|secp256k1|-r requirements.txt"
    "game|pytest|pytest respx httpx fastapi|-r requirements.txt -r requirements-dev.txt"
    "marketing|pytest|pytest httpx fastapi|-r requirements.txt -r requirements-dev.txt"
    "claim|pytest|pytest httpx fastapi requests|-r requirements.txt -r requirements-dev.txt"
)

# A linked git worktree has no .venv of its own (they are gitignored), so fall
# back to the main checkout's venv for the same site rather than failing every
# fresh worktree. Not a skip — the tests still run, in a venv with the right deps.
# awk reads to the end (no early exit): an early exit can kill git with SIGPIPE,
# and under pipefail that stops this whole script with status 141.
main_checkout="$(git worktree list --porcelain 2>/dev/null | awk '/^worktree / && !seen { sub(/^worktree /, ""); print; seen = 1 }')"

site_venv_python() {
    local site="$1"
    if [ -x "$ROOT/$SITES_DIR/$site/.venv/bin/python" ]; then
        echo "$ROOT/$SITES_DIR/$site/.venv/bin/python"
    elif [ -n "$main_checkout" ] && [ "$main_checkout" != "$ROOT" ] \
            && [ -x "$main_checkout/$SITES_DIR/$site/.venv/bin/python" ]; then
        echo "$main_checkout/$SITES_DIR/$site/.venv/bin/python"
    fi
}

# Guard against the quietest failure: a site gains a test_*.py but nothing here
# (or in the docs gate) runs it. Any site with tests must be registered above.
for tf in "$SITES_DIR"/*/test_*.py; do
    [ -e "$tf" ] || continue
    s="${tf#"$SITES_DIR"/}"; s="${s%%/*}"
    [ "$s" = "docs" ] && continue
    registered=0
    for spec in "${site_tests[@]}"; do [ "${spec%%|*}" = "$s" ] && registered=1; done
    if [ "$registered" -eq 0 ]; then
        fail "$SITES_DIR/$s has tests ($tf) that nothing runs — register '$s' in check.sh's site_tests list"
        failures=$((failures + 1))
        break
    fi
done

for spec in "${site_tests[@]}"; do
    IFS='|' read -r site runner modules pipargs <<<"$spec"
    py="$(site_venv_python "$site")"
    if [ -z "$py" ]; then
        fail "$SITES_DIR/$site/.venv missing — site tests could NOT run. Fix: (cd $SITES_DIR/$site && python3 -m venv .venv && .venv/bin/pip install $pipargs)"
        failures=$((failures + 1))
        continue
    fi
    if ! "$py" -c "import ${modules// /, }" 2>/dev/null; then
        fail "$site venv ($py) is missing a test dependency (need: $modules). Fix: (cd $SITES_DIR/$site && $py -m pip install $pipargs)"
        failures=$((failures + 1))
        continue
    fi
    site_ok=1
    if [ "$runner" = "pytest" ]; then
        # -p no:cacheprovider keeps .pytest_cache out of the tree. Exit 5 (no
        # tests collected) is a failure by pytest's own rules — kept that way.
        (cd "$SITES_DIR/$site" && PYTHONDONTWRITEBYTECODE=1 "$py" -m pytest -q -p no:cacheprovider) || site_ok=0
    else
        ran=0
        for tf in "$SITES_DIR/$site"/test_*.py; do
            [ -e "$tf" ] || continue
            ran=$((ran + 1))
            if ! out="$(cd "$SITES_DIR/$site" && PYTHONDONTWRITEBYTECODE=1 "$py" "$(basename "$tf")" 2>&1)"; then
                printf '%s\n' "$out" | tail -25
                echo "  failing script: $tf (re-run: cd $SITES_DIR/$site && $py $(basename "$tf"))" >&2
                site_ok=0
            fi
        done
        [ "$ran" -gt 0 ] || { echo "  no test_*.py found for $site" >&2; site_ok=0; }
    fi
    if [ "$site_ok" -eq 1 ]; then
        ok "$site site tests pass"
        verified+=("site tests: $site ($runner)")
    else
        fail "$site site tests failed"
        failures=$((failures + 1))
    fi
done

section "published Signet npm consumers and browser world store"
if command -v node >/dev/null 2>&1; then
    if node --test tools/sites/test-signet-login-package.mjs tools/sites/console/test-console-login.mjs tools/sites/game/test-world-store.mjs; then
        ok "published Signet consumers and browser world store pass"
        verified+=("Signet npm consumers and browser world store")
    else
        fail "Signet npm consumer or browser world store checks failed"
        failures=$((failures + 1))
    fi
else
    fail "node not found — Signet npm consumer and browser world store checks could NOT run"
    failures=$((failures + 1))
fi

section "cargo clippy ($PROFILE_LABEL)"
if (cd game/engine && cargo clippy $PROFILE_FLAG -- -D warnings); then
    ok "clippy clean (-D warnings)"
    verified+=("clippy -D warnings")
else
    fail "clippy errored"
    failures=$((failures + 1))
fi

section "cargo build ($PROFILE_LABEL)"
if (cd game/engine && cargo build $PROFILE_FLAG); then
    ok "native build green"
    verified+=("native build")
else
    fail "native build broken"
    failures=$((failures + 1))
fi

section "no test tooling in the player binary"
# The scripted rider (feature `scripted-rider`, docs/testing/scripted-rider.md) must never reach a player
# build. Cargo's own record of the build above (a no-op rebuild, read as JSON) must show the engine built
# without the feature and no rider binary; then the engine binary Cargo names must not hold the marker.
rider_verdict=$(cd game/engine && cargo build $PROFILE_FLAG --message-format=json 2>/dev/null | python3 -c '
import json, subprocess, sys
exe, bad = None, []
for line in sys.stdin:
    try:
        m = json.loads(line)
    except ValueError:
        continue
    if m.get("reason") != "compiler-artifact" or not m.get("package_id", "").count("axenstax-engine"):
        continue
    if "scripted-rider" in m.get("features", []):
        bad.append("built with the scripted-rider feature")
    if m["target"]["name"] == "axenstax-rider":
        bad.append("the rider binary was built")
    if m["target"]["name"] == "axenstax-engine" and m.get("executable"):
        exe = m["executable"]
if exe is None:
    bad.append("no engine binary in the build record")
else:
    rc = subprocess.run(["grep", "-aq", "axenstax-scripted-rider", exe]).returncode
    if rc == 0:
        bad.append("the engine binary holds the marker: " + exe)
    elif rc != 1:
        bad.append("could not read " + exe)
print("; ".join(bad) if bad else "clean")
')
if [ "$rider_verdict" = "clean" ]; then
    ok "the engine build holds no scripted rider"
    verified+=("no rider in the engine binary")
else
    fail "scripted rider check: ${rider_verdict:-no answer}"
    failures=$((failures + 1))
fi

section "licence audit (cargo-deny)"
# Keeps the third-party licence audit current instead of a one-time scan done
# by hand: a future crate bump that pulls in GPL/AGPL/SSPL/unknown now fails
# this gate instead of going unnoticed until someone reads the dependency
# tree by eye. Allow-list lives in tools/packaging/deny.toml (kept in step
# with tools/packaging/about.toml's THIRD-PARTY-NOTICES generator).
# cargo-deny isn't installed on demand (a surprise heavy compile); a missing
# tool fails the gate with the exact pinned install line.
if command -v cargo-deny >/dev/null 2>&1; then
    if (cd game/engine && cargo deny --config "$ROOT/tools/packaging/deny.toml" check licenses); then
        ok "licence audit clean"
        verified+=("cargo deny check licenses")
    else
        fail "disallowed or unrecognised licence in the dependency graph"
        failures=$((failures + 1))
    fi
else
    fail "cargo-deny not installed — run: cargo install cargo-deny --version 0.20.2 --locked"
    failures=$((failures + 1))
fi

section "cargo test ($PROFILE_LABEL)"
# Status comes from the subshell DIRECTLY — no pipeline. The old form was
# `cargo test ... | tail -5`, whose exit status is `tail`'s, and which therefore
# reported success for a failing suite unless `pipefail` happened to be set 40
# lines above. It was correct, but only by action at a distance: deleting one
# word from `set -euo pipefail` would have blinded the entire test gate silently.
# Redirecting to a log and tailing it afterwards removes that coupling — and
# shows MORE output on failure, not less.
test_log="$(mktemp)"
# `--lib`, not `--bin axenstax-engine`: the engine is a lib + thin bin shim so
# Android can build a cdylib (a bin target cannot be dlopen'd by NativeActivity).
# Every #[cfg(test)] module lives in the library, so `--bin` would silently run
# ZERO tests and still pass.
if (cd game/engine && CARGO_INCREMENTAL=0 cargo test --lib $PROFILE_FLAG --quiet) >"$test_log" 2>&1; then
    tail -5 "$test_log"
    # A zero-test "pass" is the failure mode the --bin/--lib switch exists to
    # prevent, so count what actually ran. The suite is well into the hundreds;
    # anything under 100 means the wrong target was tested.
    passed_total="$(awk '/test result: ok\./ { for (i = 1; i <= NF; i++) if ($i == "passed;") s += $(i - 1) } END { print s + 0 }' "$test_log")"
    if [ "${passed_total:-0}" -ge 100 ]; then
        ok "all tests pass ($passed_total)"
        verified+=("cargo test ($passed_total tests)")
    else
        fail "only ${passed_total:-0} tests ran — wrong cargo test target?"
        failures=$((failures + 1))
    fi
else
    tail -40 "$test_log"
    fail "tests failed"
    failures=$((failures + 1))
fi
rm -f "$test_log"
clean_test_litter

section "trunk build (wasm)"
if (cd game/engine && trunk build); then
    ok "wasm build green"
    verified+=("trunk wasm build")
else
    fail "wasm build broken"
    failures=$((failures + 1))
fi

section "forbidden-symbol gate (web bundle)"
# Proves the web build still carries none of the native-only chat surface (the
# room plug, guardian copy, the policy file, the URL scheme). cfg is what keeps
# them out; this is what proves the cfg still works after a refactor. Node
# built-ins only, so it needs no npm install — and a missing `node` is a
# FAILURE, not a shrug, per this file's own rule at the top.
if command -v node >/dev/null 2>&1; then
    if (cd tools/smoke && node forbidden-symbol.mjs); then
        ok "no native-only chat surface in the web bundle"
        verified+=("forbidden-symbol gate")
    else
        fail "native-only chat surface leaked into the web bundle"
        failures=$((failures + 1))
    fi
else
    fail "node not found — forbidden-symbol gate could NOT run (install Node to gate the bundle)"
    failures=$((failures + 1))
fi

section "bundle size (target 5 MiB brotli)"
# A TARGET, not a hard limit (owner, 2026-11-08): keep the web build as light as
# it can be and aim for 5 MiB brotli; going over warns but does not fail the run.
# bundle-size.mjs exits 2 when over the target and 1 only on a real error (no
# dist). It uses only Node built-ins, so it needs NO npm install — it was once
# gated behind tools/smoke/node_modules and silently skipped in a fresh worktree
# while the run still printed ALL GREEN. A missing `node` is still a FAILURE.
if command -v node >/dev/null 2>&1; then
    bundle_rc=0
    (cd tools/smoke && node bundle-size.mjs) || bundle_rc=$?
    if [ "$bundle_rc" -eq 0 ]; then
        ok "bundle size under the 5 MiB target"
        verified+=("bundle size measured (under 5 MiB target)")
    elif [ "$bundle_rc" -eq 2 ]; then
        printf "\033[1;33mWARN\033[0m bundle size over the 5 MiB target (not a failure; keep it as light as possible)\n"
        verified+=("bundle size measured (OVER the 5 MiB target, warning only)")
    else
        fail "bundle size could not be measured"
        failures=$((failures + 1))
    fi
else
    fail "node not found — bundle size could NOT be measured (install Node)"
    failures=$((failures + 1))
fi

if [ "$RUN_SMOKE" -eq 1 ]; then
    section "playwright smoke"
    if [ ! -d tools/smoke/node_modules ]; then
        fail "tools/smoke/node_modules missing — run: (cd tools/smoke && npm install && npx playwright install chromium)"
        failures=$((failures + 1))
    elif (cd tools/smoke && node smoke.mjs); then
        ok "smoke passed"
        verified+=("playwright smoke")
    else
        fail "smoke failed"
        failures=$((failures + 1))
    fi
else
    notrun+=("playwright smoke — pass --smoke (needs the game site on :8094)")
fi

# Say what was actually checked. "ALL GREEN" on its own invites being read as
# "everything is verified", which is how a skipped gate slips through unnoticed.
section "what this run verified"
if [ "${#verified[@]}" -gt 0 ]; then
    for g in "${verified[@]}"; do printf "  \033[1;32m✓\033[0m %s\n" "$g"; done
fi
if [ "${#notrun[@]}" -gt 0 ]; then
    for g in "${notrun[@]}"; do printf "  \033[1;33m–\033[0m %s \033[1;33m[NOT RUN]\033[0m\n" "$g"; done
fi

if [ "$failures" -eq 0 ]; then
    if [ "${#notrun[@]}" -gt 0 ]; then
        section "ALL GREEN (${#verified[@]} gates — see NOT RUN above)"
    else
        section "ALL GREEN (${#verified[@]} gates, nothing skipped)"
    fi
    exit 0
else
    section "$failures FAILURE(S)"
    exit 1
fi
