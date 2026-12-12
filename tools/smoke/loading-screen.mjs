// Check the browser's download screen before the WASM engine takes over.
// Run offline with npm run loading after installing Playwright and Chromium.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { chromium } from "playwright";

const source = path => readFileSync(new URL("../../" + path, import.meta.url), "utf8");
const index = source("game/engine/index.html");
const loader = source("tools/sites/game/static/loading-screen.js");
const deck = JSON.parse(source("game/engine/assets/loading_tips.json"));
const browser = await chromium.launch({ executablePath: process.env.CHROME_BIN });
try {
  for (const [width, height, hasTouch] of [
    [766, 336, true], [580, 320, true], [640, 280, true], [768, 576, true],
    [320, 580, true], [360, 541, true], [1280, 720, false],
  ]) {
    const reducedMotion = width === 580 ? "reduce" : "no-preference";
    const page = await browser.newPage({ viewport: { width, height }, hasTouch, reducedMotion });
    await page.route("**/*", route => {
      switch (new URL(route.request().url()).pathname) {
        case "/": return route.fulfill({ contentType: "text/html", body: index });
        case "/static/loading-screen.js": return route.fulfill({ contentType: "text/javascript", body: loader });
        case "/loading_tips.json": return route.fulfill({ json: deck });
        default: return route.fulfill({ status: 204 });
      }
    });
    // Advance only the real card rotation and skip its fade between samples.
    await page.addInitScript(() => {
      window.setInterval = tick => { window.nextCard = tick; };
      window.setTimeout = tick => tick();
    });
    await page.goto("http://127.0.0.1/");
    await page.locator("#ls-card").waitFor({ state: "visible", timeout: 3000 });
    const samples = await page.evaluate(count => {
      const el = selector => document.querySelector(selector);
      return Array.from({ length: count }, () => {
        const title = el("#ls-card .t").textContent;
        const body = el("#ls-card .b").textContent;
        for (const selector of ["#ls-mark", "#ls-word", "#ls-bar", "#status", "#ls-card", "#ls-card .b"]) {
          const area = el(selector).getBoundingClientRect();
          if (!area.width || !area.height || area.top < 0 || area.left < 0 ||
              area.bottom > innerHeight || area.right > innerWidth) {
            throw new Error(`${innerWidth}×${innerHeight} clips ${selector} for ${title}`);
          }
        }
        if (matchMedia("(prefers-reduced-motion: reduce)").matches) {
          for (const selector of ["#ls-hero", "#ls-bar > i"]) {
            if (getComputedStyle(el(selector)).animationName !== "none") throw new Error(selector + " moves");
          }
        }
        window.nextCard();
        return [title, body];
      });
    }, deck.length);
    assert.deepEqual(samples.sort(), deck.map(c => [c.title, hasTouch && c.touch || c.body]).sort());
    console.log(`${width}×${height} · all ${deck.length} cards fit · ${hasTouch ? "touch" : "keyboard"}`);
    await page.close();
  }
} finally {
  await browser.close();
}
