// Disposable Chromium profile. Real loopback HTTP and workers, no installed
// game, real saves, external site, GPU or compiled engine required.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";

const cwd = fileURLToPath(new URL(".", import.meta.url));
const [current, next] = JSON.parse(execFileSync(process.env.PYTHON || "../sites/game/.venv/bin/python",
  ["pwa-fixture.py"], { cwd, maxBuffer: 4 << 20, env: { ...process.env, PYTHON_DOTENV_DISABLED: "1" } }));

// The exact worker, registration script and unconditional writer in 0.5.5.
// Use local Git history so this fixture never ships a second, stale bridge.
function released(file) {
  return execFileSync("git", ["show", "97417e9a158884165671f5734fd7cc7652c0223a:tools/sites/game/static/" + file],
    { cwd, encoding: "utf8", env: { ...process.env, GIT_NO_LAZY_FETCH: "1" } });
}
const legacy = {
  "/": '<script src="/static/sw-register.js"></script><script src="/static/world_store.js"></script>',
  "/sw.js": released("sw.js").replaceAll("__BUILD_ID__", "axenstax-engine-055abc_bg"),
  "/static/sw-register.js": released("sw-register.js"),
  "/static/world_store.js": released("world_store.js"),
};
let version = legacy;
let offline = false;
let corrupt = false;
let delayEngine = false;
let missingBoot = false;
const server = createServer((req, res) => {
  if (offline) return req.socket.destroy(); // includes worker requests during a cold boot
  const path = req.url;
  const send = (type, body) => res.writeHead(200, { "Content-Type": type, "Cache-Control": "no-cache" }).end(body);
  if (path === "/old-page") return send("text/html", legacy["/"]);
  if (version === legacy && legacy[path]) return send(path === "/" ? "text/html" : "text/javascript", legacy[path]);
  if (missingBoot && path.startsWith("/static/auth.js?")) return res.writeHead(503).end();
  if (corrupt && path.startsWith("/static/world_store.js?")) return send("text/javascript", legacy["/static/world_store.js"]);
  if (version !== legacy && version[path]) {
    const [headers, data] = version[path];
    // Keep the site's real Vary header and require a second variant to match.
    const variant = path.startsWith("/axenstax-engine-")
      ? { ...headers, vary: [headers.vary, "X-Test-Variant"].filter(Boolean).join(", ") } : headers;
    const serve = () => res.writeHead(200, variant).end(Buffer.from(data, "base64"));
    if (delayEngine && path.endsWith(".wasm")) {
      delayEngine = false;
      return setTimeout(serve, 16000);
    }
    return serve();
  }
  return send("text/plain", "network");
});
await new Promise(resolve => server.listen(0, "127.0.0.1", resolve));
const origin = "http://127.0.0.1:" + server.address().port;
const profile = mkdtempSync(join(tmpdir(), "axenstax-pwa-"));
let browser;

async function launch(name = "upgrade") {
  browser = await chromium.launchPersistentContext(join(profile, name), {
    executablePath: process.env.CHROME_BIN, viewport: { width: 580, height: 280 }, hasTouch: true,
    args: ["--disable-background-networking", "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1"],
  });
  browser.setDefaultTimeout(8000);
  await browser.addInitScript(() => {
    Object.defineProperty(navigator, "gpu", { value: { requestAdapter: async () => ({ limits: { maxTextureArrayLayers: 1024 } }) } });
    Object.defineProperty(indexedDB, "databases", { value: undefined });
    window.writes = 0;
    const transaction = IDBDatabase.prototype.transaction;
    IDBDatabase.prototype.transaction = function (name, mode, ...rest) {
      if (this.name === "axenstax_worlds" && mode === "readwrite") window.writes++;
      return transaction.call(this, name, mode, ...rest);
    };
  });
  if (offline) await browser.setOffline(true);
  return browser.pages()[0];
}

async function open(page) {
  await page.goto(origin);
  await page.waitForFunction(() => window.starts === 1 && navigator.serviceWorker.controller);
}

async function snapshot(page) {
  return page.evaluate(() => new Promise((resolve, reject) => {
    const req = indexedDB.open("axenstax_worlds");
    req.onerror = () => reject(req.error);
    req.onsuccess = () => {
      const db = req.result;
      const all = db.transaction("worlds").objectStore("worlds").getAll();
      all.onsuccess = () => resolve([db.version, all.result.map(r => ({ ...r, blob: [...r.blob] }))]);
      db.close();
    };
  }));
}

async function waiting(page) {
  await page.evaluate(async () => {
    window.registration = await navigator.serviceWorker.getRegistration();
  });
  await page.waitForFunction(() => window.registration.waiting?.state === "installed");
}

async function activate() {
  for (const page of browser.pages()) await page.close();
  // Wait for activation in the actual worker, without opening another
  // controlled tab that would hold up the handover.
  const worker = browser.serviceWorkers().at(-1);
  await worker.evaluate(async () => {
    for (let i = 0; i < 200; ++i) {
      if (!self.registration.waiting && self.registration.active?.state === "activated") return;
      await new Promise(resolve => setTimeout(resolve, 25));
    }
    throw new Error("Worker did not activate");
  });
}

async function upgrade() {
  const old = await launch();
  await old.goto(origin);
  await old.waitForFunction(() => navigator.serviceWorker.controller);
  await old.reload(); // populate the old mutable script cache and arm its reload listener
  await old.evaluate(async () => {
    window.untouched = true;
    await caches.open("axenstax-r5-42");
    const other = await caches.open("another-app");
    await other.put("/api/private", new Response("other app"));
    for (const name of ["bank", "exp-hidden"]) {
      await axenstax_save_world("local", name, new Uint8Array([11]), JSON.stringify({ display_name: name, seed: 42 }));
    }
    window.pendingRename = await axenstax_load_world("local", "bank");
  });
  const before = await snapshot(old);
  assert.equal(before[0], 1);
  version = current;
  corrupt = true;
  const fresh = await browser.newPage();
  await fresh.goto(origin);
  await fresh.waitForFunction(() => document.getElementById("errors")?.textContent.includes("do not match"));
  assert.equal(await fresh.evaluate(() => !!window.starts || !!window.axenstax_save_world), false);
  assert.deepEqual(await snapshot(old), before);
  assert.equal(await fresh.evaluate(async () => !!(await navigator.serviceWorker.getRegistration()).waiting), false);
  corrupt = false;
  missingBoot = true;
  await fresh.reload();
  await fresh.waitForFunction(() => document.getElementById("errors")?.textContent.includes("could not load"));
  assert.deepEqual(await snapshot(old), before);
  missingBoot = false;
  // A blocked open refuses promptly. Releasing the old handle later must
  // not complete an upgrade that the player never authorised.
  await old.evaluate(() => new Promise(resolve => {
    const req = indexedDB.open("axenstax_worlds", 1);
    req.onsuccess = () => { window.pinned = req.result; resolve(); };
  }));
  await fresh.reload();
  await fresh.waitForFunction(() => document.getElementById("errors")?.textContent.includes("Cannot open"));
  await old.evaluate(() => pinned.close());
  assert.deepEqual(await snapshot(old), before);
  await fresh.reload();
  const dialog = fresh.locator("#world-upgrade");
  await dialog.waitFor();
  await waiting(fresh);
  assert.equal(await dialog.evaluate(d => d.scrollHeight > d.clientHeight && d.scrollWidth <= d.clientWidth), true);
  await fresh.keyboard.press("Escape");
  await dialog.waitFor({ state: "hidden" });
  assert.equal(await fresh.evaluate(() => !!window.starts), false);
  assert.deepEqual(await snapshot(old), before);
  await fresh.reload();
  await dialog.waitFor();
  await fresh.evaluate(() => window.refuseBackup = true);
  await fresh.keyboard.press("Tab");
  await fresh.keyboard.press("Enter");
  await fresh.waitForFunction(() => document.getElementById("upgrade-result").textContent.includes("Backup failed"));
  assert.deepEqual(await snapshot(old), before);
  await fresh.evaluate(() => window.refuseBackup = false);
  const file = fresh.waitForEvent("download");
  await fresh.locator("#upgrade-backup").tap();
  assert.equal((await file).suggestedFilename(), "fixture.axeprofile");
  assert.deepEqual(await snapshot(old), before);
  assert.equal(await fresh.evaluate(() => window.writes), 0);
  await old.evaluate(() => new Promise(resolve => {
    const req = indexedDB.open("axenstax_worlds", 1);
    req.onsuccess = () => { window.pinned = req.result; resolve(); };
  }));
  await fresh.locator("#upgrade-accept").tap();
  await fresh.waitForFunction(() => document.getElementById("upgrade-result").textContent.includes("Cannot open"));
  await old.evaluate(() => pinned.close());
  assert.deepEqual(await snapshot(old), before);
  await fresh.locator("#upgrade-accept").tap();
  await fresh.waitForFunction(() => window.starts === 1);
  assert.deepEqual(await snapshot(fresh), [2, before[1]]);
  await fresh.evaluate(async () => {
    const { revision } = await axenstax_load_world("local", "bank", true);
    await axenstax_save_world("local", "bank", new Uint8Array([22]), "{}", revision);
  });
  const saved = await snapshot(fresh);
  assert.equal(saved[1][0].blob[0], 22);
  assert.equal(await old.evaluate(() => window.untouched), true);
  assert.deepEqual(await old.evaluate(async () => {
    const bytes = new Uint8Array([33]);
    const operations = [
      axenstax_save_world("local", "bank", bytes, "{}"),
      axenstax_delete_world("local", "bank"),
      axenstax_save_world("local", "bank", pendingRename, '{"display_name":"rename"}'),
      axenstax_create_world("local", "incoming", bytes, "{}"),
      axenstax_list_worlds("local"),
      axenstax_load_world("local", "bank"),
    ];
    return (await Promise.allSettled(operations)).map(result => result.reason?.name);
  }), Array(6).fill("VersionError"));
  // An older shell receiving new scripts must also refuse access.
  const mixed = await browser.newPage();
  await mixed.goto(origin + "/old-page");
  await assert.rejects(mixed.evaluate(() => axenstax_create_world("local", "incoming", new Uint8Array([1]), "{}")), /Refresh/);
  assert.deepEqual(await snapshot(fresh), saved);
  await activate();
  await browser.close();
  console.log("Old controller, mixed scripts, blocked upgrade, refusal, backup, v1 preservation and six stale operations passed.");
  return saved;
}

async function recovery(saved) {
  offline = true;
  const page = await launch();
  await open(page);
  assert.deepEqual(await snapshot(page), saved);
  const keys = await page.evaluate(() => caches.keys());
  assert(keys.includes("another-app") && keys.includes("axenstax-r5-42"));
  assert(!keys.some(k => k.startsWith("axenstax-r3-")), JSON.stringify(keys));
  const game = keys.find(k => k.startsWith("axenstax-r4-"));
  assert(game);
  await page.evaluate(async key => {
    const cache = await caches.open(key);
    const wasm = (await cache.keys()).find(req => req.url.endsWith(".wasm"));
    for (const [url, headers] of [[wasm.url, { "X-Test-Variant": "other" }], [wasm.url + "?other", {}]]) {
      const response = await fetch(url, { headers }).catch(() => null);
      if (response) throw new Error("Offline engine response crossed a variant boundary");
    }
  }, game);
  await page.evaluate(async key => {
    const cache = await caches.open(key);
    await cache.delete((await cache.keys()).find(req => req.url.endsWith(".wasm")));
  }, game);
  assert.equal((await page.reload()).status(), 503);
  await page.evaluate(key => caches.delete(key), game);
  assert.equal((await page.reload()).status(), 503);
  assert.match(await page.textContent("body"), /Reconnect and reload/);
  offline = false;
  await browser.setOffline(false);
  await open(page);
  assert.deepEqual(await snapshot(page), saved);
  const privatePaths = ["/auth", "/auth/check", "/api/private", "/mc-skin?name=demo", "/other", "/static/auth.js?private"];
  await page.evaluate(async paths => {
    for (const path of paths) {
      for (const method of ["GET", "POST"]) {
        if (await (await fetch(path, { method })).text() !== "network") throw new Error("Unexpected cache hit");
      }
    }
  }, privatePaths);
  const cached = await page.evaluate(async key => (await (await caches.open(key)).keys()).map(r =>
    new URL(r.url).pathname + new URL(r.url).search), game);
  assert(!cached.some(path => privatePaths.includes(path)));
  assert(cached.some(path => path.endsWith(".wasm")));
  offline = true;
  await browser.setOffline(true);
  await open(page);
  assert.deepEqual(await snapshot(page), saved);
  console.log("Cold offline launch, scoped cleanup, cache loss, online repair and private routes passed.");
  offline = false;
  await browser.setOffline(false);
  version = next;
  // A failed install must leave an already activated r4 copy usable.
  corrupt = true;
  await page.evaluate(async () => {
    const reg = await navigator.serviceWorker.getRegistration();
    const failed = new Promise(resolve => reg.addEventListener("updatefound", () => {
      const installing = reg.installing;
      installing.addEventListener("statechange", () => {
        if (installing.state === "redundant") resolve();
      });
    }, { once: true }));
    await reg.update();
    await Promise.race([failed, new Promise((_, reject) =>
      setTimeout(() => reject(new Error("Broken worker did not fail")), 15000))]);
  });
  offline = true;
  await browser.setOffline(true);
  await open(page);
  assert.equal(await page.evaluate(() => !!window.nextRelease), false);
  assert.deepEqual(await snapshot(page), saved);
  corrupt = offline = false;
  await browser.setOffline(false);
  await page.evaluate(async () => {
    window.untouched = true;
    await (await navigator.serviceWorker.getRegistration()).update();
  });
  await waiting(page);
  assert.equal(await page.evaluate(() => window.untouched && !window.nextRelease), true);
  await activate();
  offline = true;
  await browser.setOffline(true);
  const nextPage = await browser.newPage();
  await open(nextPage);
  assert.equal(await nextPage.evaluate(() => window.nextRelease), true);
  assert.deepEqual(await snapshot(nextPage), saved);
  console.log("Script-only upgrade waited for close, then booted offline.");
}

async function emptyLegacyStore() {
  offline = false;
  version = legacy;
  const page = await launch("empty");
  await page.goto(origin + "/seed");
  await page.addScriptTag({ content: legacy["/static/world_store.js"] });
  await page.evaluate(() => axenstax_list_worlds("local"));
  assert.deepEqual(await snapshot(page), [1, []]);
  version = current;
  await open(page);
  assert.deepEqual(await snapshot(page), [2, []]);
  console.log("An empty v1 database opened without a prompt.");
}

async function firstVisit() {
  version = current;
  offline = false;
  const page = await launch("first");
  delayEngine = true;
  await page.goto(origin, { waitUntil: "commit" });
  await page.waitForFunction(() => document.querySelector("#status")?.textContent.includes("Still loading"), null, { timeout: 20000 });
  await page.waitForFunction(() => window.starts === 1 && navigator.serviceWorker.controller);
  assert.deepEqual(await snapshot(page), [2, []]);
  offline = true;
  await browser.setOffline(true);
  await open(page);
  assert.deepEqual(await snapshot(page), [2, []]);
  console.log("Slow first load and immediate offline restart passed.");
}

try {
  await recovery(await upgrade());
  await browser.close();
  await emptyLegacyStore();
  await browser.close();
  await firstVisit();
} finally {
  await browser?.close();
  server.close();
  rmSync(profile, { recursive: true, force: true });
}
