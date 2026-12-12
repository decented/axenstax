// Use the compiled taster's actual export, then open the file with the native
// test in docs/testing/millrace-upgrade.md. No accounts or installed profiles.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFile, writeFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";

const [source, out] = process.argv.slice(2);
assert(source && out, "Supply a disposable 0.5.5 .axeworld and a new .axeprofile path");
const base = new URL(process.env.AXE_SMOKE_BASE || "http://127.0.0.1:8094/");
assert(["127.0.0.1", "localhost", "[::1]"].includes(base.hostname) && base.protocol === "http:");
const bytes = await readFile(source);
const expected = createHash("sha256").update(bytes).digest("hex");
const legacy = execFileSync("git", ["show",
  "97417e9a158884165671f5734fd7cc7652c0223a:tools/sites/game/static/world_store.js"], {
  cwd: fileURLToPath(new URL(".", import.meta.url)),
  env: { ...process.env, GIT_NO_LAZY_FETCH: "1" }, encoding: "utf8",
});

async function original(page, version) {
  const snapshot = await page.evaluate(async () => {
    const db = await new Promise((resolve, reject) => {
      const req = indexedDB.open("axenstax_worlds");
      req.onsuccess = () => resolve(req.result);
      req.onerror = () => reject(req.error);
    });
    try {
      const table = db.transaction("worlds").objectStore("worlds");
      const rows = await new Promise((resolve, reject) => {
        const req = table.getAll();
        req.onsuccess = () => resolve(req.result);
        req.onerror = () => reject(req.error);
      });
      const data = rows.find(x => x.name === "valley").blob;
      const sha = new Uint8Array(await crypto.subtle.digest("SHA-256", data));
      return { hash: Array.from(sha, b => b.toString(16).padStart(2, "0")).join(""),
        version: db.version, names: rows.map(r => r.name).sort() };
    } finally { db.close(); }
  });
  assert.equal(snapshot.hash, expected);
  assert.equal(snapshot.version, version);
  return snapshot.names;
}

const browser = await chromium.launch({
  executablePath: process.env.CHROME_BIN || undefined,
  args: ["--enable-unsafe-webgpu", "--enable-features=Vulkan", "--use-angle=vulkan",
    "--disable-background-networking", "--disable-extensions", "--disable-sync"],
});
try {
  // Use a fresh origin in an ephemeral browser. The worker update is tested
  // separately by pwa.mjs. Here we need exactly the specified compiled build.
  const context = await browser.newContext({ serviceWorkers: "block", acceptDownloads: true });
  await context.route("**/*", route => {
    if (new URL(route.request().url()).origin !== base.origin) return route.abort();
    return route.continue();
  });
  const old = await context.newPage();
  const fixture = new URL("/test-previous-card", base).href;
  await old.route(fixture, route => route.fulfill({ contentType: "text/html", body: "<title>Previous</title>" }));
  await old.goto(fixture);
  await old.addScriptTag({ content: legacy });
  await old.evaluate(async data => {
    const card = { display_name: "The lower landing", description: "From the old tab" };
    const blob = Uint8Array.from(atob(data), c => c.charCodeAt(0));
    await window.axenstax_save_world("local", "valley", blob, JSON.stringify(card));
    await window.axenstax_save_world("local", "broken", blob.slice(0, 7), "{}");
  }, bytes.toString("base64"));

  const page = await context.newPage();
  const button = page.locator("#upgrade-backup");
  const downloads = [];
  page.on("download", file => downloads.push(file));
  page.on("pageerror", err => console.error(err.message));
  await page.goto(base.href);
  await button.click();
  await page.waitForFunction(() => document.querySelector("#upgrade-result").textContent.includes("Backup failed"));
  assert.match(await page.locator("#upgrade-result").textContent(), /No file downloaded\. Could not read 1 /);
  assert.equal(downloads.length, 0);
  assert.deepEqual(await original(old, 1), ["broken", "valley"]);
  // This tab represents the previous writer. Remove only our deliberate
  // truncation and retry without reloading the new page.
  await old.evaluate(() => window.axenstax_delete_world("local", "broken"));
  await old.close();
  const pending = page.waitForEvent("download");
  await button.click();
  const file = await pending;
  assert.match(file.suggestedFilename(), /\.axeprofile$/);
  const profile = await readFile(await file.path());
  assert.equal(profile.subarray(0, 8).toString(), "AXEPROFL");
  assert.equal(profile.readUInt32LE(9), 2); // One world and the Trials entry.
  assert.deepEqual(await original(page, 1), ["valley"]);
  assert.equal(downloads.length, 1);

  await page.locator("#upgrade-accept").click();
  await page.locator("#world-upgrade").waitFor({ state: "hidden" });
  assert.deepEqual(await original(page, 2), ["valley"]);
  await writeFile(out, profile, { flag: "wx", mode: 0o600 });
  console.log("Compiled export refused a partial backup, retried and preserved the original across the upgrade.");
} finally {
  await browser.close();
}
