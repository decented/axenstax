// Exercise actual IndexedDB commits with two pages of a disposable profile.
// No server, installed game, existing browser profile or compiled Wasm needed.
import { readFileSync } from "node:fs";
import assert from "node:assert/strict";
import { chromium } from "playwright";

const source = readFileSync(new URL("../sites/game/static/world_store.js", import.meta.url), "utf8");
const origin = "http://127.0.0.1:33001";

async function open(page) {
  await page.goto(origin);
  await page.addScriptTag({ content: source });
}

function save(page, name, value, base) {
  return page.evaluate(([n, byte, revision]) =>
    axenstax_save_world("local", n, new Uint8Array([byte]), "{}", revision),
    [name, value, base]);
}

function largeWrite(page, create, base) {
  return page.evaluate(([importing, revision]) => {
    // Fill with incompressible data. A long run of zeros need not reach quota.
    const bytes = new Uint8Array(4 * 1024 * 1024);
    for (let i = 0; i < bytes.length; i += 65536) {
      crypto.getRandomValues(bytes.subarray(i, i + 65536));
    }
    return importing
      ? axenstax_create_world("local", "incoming", bytes, "{}")
      : axenstax_save_world("local", "bank", bytes, "{}", revision);
  }, [create, base]);
}

function read(page, name) {
  return page.evaluate(async n => {
    const v = await axenstax_load_world("local", n, true);
    return v && { size: v.blob.length, byte: v.blob[0], card: v.card, revision: v.revision };
  }, name);
}

function listing(page) {
  return page.evaluate(() => axenstax_list_worlds("local"));
}

async function quota(a, b) {
  const devtools = await a.context().newCDPSession(a);
  // Set the limit before the first write. Chromium can cache space granted
  // to an open database even if its origin's quota is lowered afterwards.
  const limit = 512 * 1024;
  await devtools.send("Storage.overrideQuotaForOrigin", { origin, quotaSize: limit });
  const state = await devtools.send("Storage.getUsageAndQuota", { origin });
  assert.equal(state.overrideActive, true);
  assert.equal(state.quota, limit);
  const original = await save(a, "bank", 42, null);
  const before = await listing(b);
  const stored = await read(b, "bank");
  assert.equal(stored.byte, 42);
  assert.equal(stored.revision, original.revision);
  for (const create of [false, true]) {
    await assert.rejects(largeWrite(a, create, original.revision), /Error: quota\b/);
    await open(b);
    assert.deepEqual(await listing(b), before);
    assert.deepEqual(await read(b, "bank"), stored);
    assert.equal(await read(b, "incoming"), null);
  }
  await devtools.send("Storage.overrideQuotaForOrigin", { origin });
  const retried = await largeWrite(a, false, original.revision);
  assert.equal(retried.name, "bank");
  assert.notEqual(retried.revision, original.revision);
  await open(b);
  const result = await read(b, "bank");
  assert.equal(result.revision, retried.revision);
  assert.equal(result.size, 4 * 1024 * 1024);
  assert.equal((await listing(a)).length, 1);
  await devtools.detach();
}

async function twoVisits(a, b) {
  const stamp = async () => (await listing(a)).find(row => row.name === "hill").stamp;
  const rename = (page, title, seen) => page.evaluate(([text, revision]) =>
    axenstax_edit_world("local", "hill", text, "Beside the quarry", revision), [title, seen]);
  const remove = (page, seen) => page.evaluate(s => axenstax_delete_world("local", "hill", s), seen);
  const first = await save(a, "hill", 1, null);
  const seen = await stamp();
  const old = await read(b, "hill");
  assert.equal(old.revision, first.revision);
  await rename(b, "Ridge", seen);
  const edited = await stamp();
  assert.notEqual(edited, seen);
  await assert.rejects(rename(a, "Stale", seen));
  const next = await save(a, "hill", 2, first.revision);
  assert.equal(next.card.display_name, "Ridge");
  assert.equal(next.card.description, "Beside the quarry");
  await assert.rejects(remove(b, edited));
  const copy = await save(b, "hill", 3, old.revision);
  assert.equal(copy.name, "hill (recovered)");
  assert.equal((await read(b, "hill")).byte, 2);
  assert.equal((await read(a, copy.name)).byte, 3);
  assert.equal((await save(b, copy.name, 4, copy.revision)).name, copy.name);
  const race = await Promise.all([save(a, "hill", 5, next.revision), save(b, "hill", 6, next.revision)]);
  assert.deepEqual(race.map(r => r.name).sort(), ["hill", "hill (recovered 2)"]);
  await open(a);
  for (const [index, receipt] of race.entries()) {
    const actual = await read(a, receipt.name);
    assert.equal(actual.byte, index + 5);
    assert.equal(actual.revision, receipt.revision);
  }
  const active = race.find(r => r.name === "hill");
  await remove(a, await stamp());
  const afterDelete = await save(b, "hill", 7, active.revision);
  assert.equal(await read(b, "hill"), null);
  assert.equal(afterDelete.name, "hill (recovered 3)");
  assert.equal((await read(a, afterDelete.name)).byte, 7);
  assert.equal((await read(a, copy.name)).byte, 4);
}

const browser = await chromium.launch({ executablePath: process.env.CHROME_BIN });
try {
  const context = await browser.newContext({ serviceWorkers: "block" });
  await context.route("**/*", route => route.fulfill({
    contentType: "text/html", body: "<!doctype html><title>Disposable local store</title>",
  }));
  const pages = await Promise.all([context.newPage(), context.newPage()]);
  await Promise.all(pages.map(open));
  await quota(...pages);
  await twoVisits(...pages);
  await context.close();
  console.log(`Chromium ${browser.version()} passed quota, import refusal, retry and two-tab recovery.`);
} finally {
  await browser.close();
}
