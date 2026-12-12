# Browser update and offline restart

Use a checkout with local history back to `97417e9a`, the game site's Python
environment, Playwright and Chromium installed. From the repository root run

```sh
(cd tools/smoke && npm run offline)
(cd tools/smoke && npm run storage)
node --test tools/sites/game/test-world-store.mjs
tools/sites/game/.venv/bin/python -m pytest tools/sites/game/test_offline_taster.py -q
```

Set `PYTHON` or `CHROME_BIN` to absolute executable paths if needed.
The offline smoke uses a loopback port, private temporary Chromium profiles
and synthetic data. It reads the released 0.5.5 worker and bridge from
local Git history. The new pages and worker come from a temporary copy of
the FastAPI site. The WASM stand-in checks the boot and backup calls.
It downloads a dummy byte, never a usable profile. The first launch test
deliberately takes longer than 15 seconds.

The checks cover an older controller, script integrity failure, a blocked
upgrade released late, Escape, backup refusal and retry, keyboard and touch
at 580 × 280, exact row preservation, stale operations, an offline browser
restart, cache loss, private requests and a failed then successful
script-only update. No player profile, real game server or GPU is needed.

## Release check with a real bundle

Use only a disposable browser profile and a synthetic game. Serve the older
and newer full sites successively on the same loopback origin. Deploy the
new site code and matching Trunk output together.

1. In 0.5.5 save an ordinary world, change its title and record a Trial.
   Save and close the older game before upgrading.
2. Open 0.6 and choose **Back up to a file**. Check the download. Choose
   **Not now** and verify the database still has version 1. Import the
   `.axeprofile` into a disposable desktop 0.6 profile. Verify the title,
   build and Trial. Repeat with a malformed synthetic archive beside a
   readable one. Expect an explicit refusal and no partial download.
3. With the valid fixture choose **Update and play**. Open, save and reopen
   the same world. Check that a 0.5.5 tab held back specifically for this
   check can no longer save or delete. Keep no unsaved work in it.
4. Let the worker finish installing. Close every game window, disconnect,
   then reopen the game. Verify the world and Trial on the real renderer.
   If the offline files have been evicted, reconnect and reload. Keep the
   site's stored data.
