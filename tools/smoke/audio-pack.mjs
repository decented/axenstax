// Run from tools/smoke with node audio-pack.mjs or FIREFOX=1 node audio-pack.mjs.
// Uses the real game shell, CSP, service worker and Ogg assets with
// pwa-fixture.py's tiny engine stub.
// Only loopback HTTP, a disposable browser profile and Web Audio are needed.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { createServer } from "node:http";
import { fileURLToPath } from "node:url";
import { chromium, firefox } from "playwright";

const cwd = fileURLToPath(new URL(".", import.meta.url));
const [shell] = JSON.parse(execFileSync(process.env.PYTHON || "../sites/game/.venv/bin/python",
  ["pwa-fixture.py"], { cwd, maxBuffer: 4 << 20, env: { ...process.env, PYTHON_DOTENV_DISABLED: "1" } }));
const index = "/static/audio/v1/manifest.json";
const read = path => readFileSync(new URL("../sites/game" + path, import.meta.url));
const packs = JSON.parse(read(index));
const files = new Set([index, ...[...Object.values(packs.standard), ...Object.values(packs.ultra)].map(f => f.path)]);
const requests = [];
let corrupt, hold;
const server = createServer((req, res) => {
  const path = req.url;
  if (shell[path]) {
    const [headers, data] = shell[path];
    return res.writeHead(200, headers).end(Buffer.from(data, "base64"));
  }
  if (!files.has(path)) return res.writeHead(404).end();
  requests.push(path);

  const data = read(path);
  if (path === corrupt) data[data.length - 1] ^= 1;
  const send = () => res.writeHead(200, {
    "Content-Type": path === index ? "application/json" : "audio/ogg",
    "Last-Modified": "Thu, 01 Jan 2026 00:00:00 GMT",
  }).end(data);
  if (path === hold) return setTimeout(send, 400);
  send();
});
await new Promise(resolve => server.listen(0, "127.0.0.1", resolve));
const browser = process.env.FIREFOX === "1" ? await firefox.launch() : await chromium.launch({
  executablePath: process.env.CHROME_BIN,
  args: ["--disable-background-networking", "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1"] });
try {
  const page = await browser.newPage();
  const errors = [];
  page.on("pageerror", e => errors.push(e.message));
  page.setDefaultTimeout(15000);
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "gpu", { value: { requestAdapter: async () => ({ limits: { maxTextureArrayLayers: 1024 } }) } });
    window.addEventListener("pointerdown", () => {
      window.ctx = new AudioContext({ sampleRate: 48000 });
      window.sources = [];
      window.panners = [];
      window.route = new WeakMap();
      window.delays = [];
      window.filters = [];
      window.disconnected = new WeakSet();
      const disconnect = AudioNode.prototype.disconnect;
      AudioNode.prototype.disconnect = function (...args) {
        disconnected.add(this);
        return disconnect.apply(this, args);
      };
      const connect = AudioNode.prototype.connect;
      AudioNode.prototype.connect = function (to, ...args) {
        if (!route.has(this)) route.set(this, to);
        return connect.call(this, to, ...args);
      };
      window.decoded = 0;
      for (const [method, nodes] of [["createBufferSource", sources], ["createStereoPanner", panners],
        ["createDelay", delays], ["createBiquadFilter", filters]]) {
        const create = ctx[method].bind(ctx);
        ctx[method] = (...args) => { const node = create(...args); nodes.push(node); return node; };
      }
      const decode = ctx.decodeAudioData.bind(ctx);
      ctx.decodeAudioData = async data => { const buffer = await decode(data); decoded++; return buffer; };
      axenstax_audio_attach(ctx);
      ctx.resume();
    }, { once: true });
  });
  async function boot() {
    await page.waitForFunction(() => window.starts === 1 && navigator.serviceWorker.controller);
    await page.mouse.click(30, 100);
    await page.waitForFunction(() => window.ctx?.state === "running");
  }
  const quality = q => page.evaluate(n => axenstax_audio_configure(n, 0.75, 0.5, 0.25, 0.125), q);
  const action = name => page.evaluate(a => axenstax_audio_offline_action(a), name);
  const status = prefix => page.waitForFunction(s => axenstax_audio_offline_status().startsWith(s), prefix);
  await page.goto("http://127.0.0.1:" + server.address().port);
  await boot();
  await quality(0);
  await action("download");
  assert.equal(await page.evaluate(() => axenstax_audio_play("grass1", 1, 0, 1)), false);
  assert.equal(await page.evaluate(() => {
    axenstax_audio_configure(1, 0.75, 0.5, 0.25, 0.125);
    return axenstax_audio_play("ui", 1, 0, 1);
  }), false, "miss while manifest pending");
  await status("On demand");
  assert.deepEqual(requests, [index], "no pack fetched at boot or in Lightweight");
  await page.waitForFunction(() => axenstax_audio_bed("lobby", 0.5));
  assert.equal(await page.evaluate(() => sources.at(-1).loop), true);
  assert.deepEqual(requests, [index, packs.standard.lobby.path], "no one-shot bank while in the lobby");
  assert.equal(await page.evaluate(() => axenstax_audio_play("grass1", 1, 0, 1)), false);
  await page.waitForFunction(() => decoded >= 2);
  assert.equal(await page.evaluate(() => sources.length), 1, "no late cue");
  assert.deepEqual(await page.evaluate(() => {
    const played = axenstax_audio_play("grass1", 0.5, -0.75, 1.25);
    const pan = panners.at(-1), source = sources.at(-1), effects = route.get(pan);
    return [played, pan.pan.value, source.playbackRate.value, route.get(effects).gain.value,
      effects.gain.value, route.get(source).gain.value];
  }), [true, -0.75, 1.25, 0.75, 0.25, 0.5]);
  assert.equal(await page.evaluate(() => {
    for (let i = 0; i < 35; ++i) axenstax_audio_play("grass1", 1, 0, 1);
    return sources.filter(s => !s.loop && s.onended).length;
  }), 24, "one-shot cap");
  assert.equal(await page.evaluate(() => {
    axenstax_audio_configure(1, 0, 1, 1, 1);
    return sources.some(s => s.onended) || axenstax_audio_play("grass1", 1, 0, 1);
  }), false, "master mute");
  await quality(1);
  await page.waitForFunction(() => axenstax_audio_bed("lobby", 0.5));
  assert.equal(await page.evaluate(() => sources.at(-1).loop), true);
  await page.waitForFunction(() => axenstax_audio_bed("woodland", 0.5));
  await page.waitForFunction(() => decoded >= 6);
  assert(requests.some(p => p.endsWith(".ogg") && ![
    packs.standard.grass1.path, packs.standard.lobby.path, packs.standard.woodland.path,
  ].includes(p)), "warm short effects after first gameplay cue");
  assert.deepEqual(await page.evaluate(() => {
    axenstax_audio_bed("lobby", 0);
    sources.at(-1).playbackRate.value = 128;
    return [sources.at(-1).loop, sources.slice(-2).every(s => s.onended)];
  }), [false, true], "both voices present during music fade");
  await page.waitForFunction(() => !sources.at(-1).onended);
  assert.equal(await page.evaluate(() => {
    const before = sources.length;
    axenstax_audio_bed("woodland", 1);
    return sources.length === before;
  }), true, "no restart at natural end");
  assert.equal(await page.evaluate(() => {
    axenstax_audio_suspend(true);
    return axenstax_audio_play("grass1", 1, 0, 1);
  }), false);
  await page.evaluate(() => axenstax_audio_suspend(false));

  await page.evaluate(() => { navigator.storage.estimate = async () => ({ quota: 10, usage: 9 }); });
  await action("download");
  await status("Low storage");
  await page.evaluate(() => { delete navigator.storage.estimate; });
  hold = packs.standard.cave_music.path;
  const requested = page.waitForRequest(req => req.url().endsWith(hold));
  await action("retry");
  await status("Downloading");
  await requested;
  await page.evaluate(async () => {
    axenstax_audio_bed("cave_music", 1);
    await caches.keys();
  });
  await action("cancel");
  await status("Cancelled");
  await page.waitForFunction(() => axenstax_audio_bed("cave_music", 1));
  assert.equal(requests.filter(path => path === hold).length, 1, "cancel leaves shared playback request alive");
  corrupt = packs.standard.trials.path;
  hold = null;
  await action("retry");
  await status("Download incomplete");
  assert.equal(requests.filter(path => path === corrupt).length, 2, "bad HTTP cache bypassed once");
  corrupt = null;
  await action("retry");
  await status("Saved offline");
  for (const name of ["grass1", "lobby", "woodland", "cave_music"]) {
    assert.equal(requests.filter(path => path === packs.standard[name].path).length, 1,
      "download reuses played " + name);
  }
  await page.context().setOffline(true);
  await page.reload();
  await boot();
  await quality(1);
  await status("Saved offline");
  await page.evaluate(async path => {
    const cache = await caches.open("axenstax-audio-v1-standard");
    const data = new Uint8Array(await (await cache.match(path)).arrayBuffer());
    data[data.length - 1] ^= 1;
    await cache.put(path, new Response(data));
  }, packs.standard.grass1.path);
  assert.equal(await page.evaluate(() => axenstax_audio_play("grass1", 1, 0, 1)), false);
  await page.evaluate(async () => {
    const library = new AxenstaxAudioPack(1);
    await library.ready;
    try { await library.decode(ctx, "grass1"); }
    catch { return; }
    throw Error("Damaged cached sample decoded");
  });
  await page.waitForFunction(() => axenstax_audio_bed("forest", 1));
  assert.equal(await page.evaluate(() => sources.at(-1).loop), true);
  for (const call of ["bird1", "cow", "pig", "sheep", "chicken", "wolf", "cat"]) {
    if (!(call in packs.standard)) continue;
    await page.waitForFunction(name => axenstax_audio_play(name, 1, 0, 1), call);
    assert.equal(await page.evaluate(() => route.get(panners.at(-1)).gain.value), 0.125, call + " uses ambience");
  }
  await page.waitForFunction(() => axenstax_audio_bed("cave", 1));
  await page.waitForFunction(() => route.get(route.get(delays[0])).gain.value > 0.12);
  assert.deepEqual(await page.evaluate(() => {
    const times = delays.map(node => Math.round(node.delayTime.value * 1000));
    const wet = route.get(route.get(delays[0]));
    const master = route.get(wet);
    return [times, filters[0].type, filters[0].frequency.value, route.get(master).threshold.value];
  }), [[53, 91], "lowpass", 2500, -5], "damped reflections and headroom");
  assert.equal(await page.evaluate(() => {
    const wet = route.get(route.get(delays[0]));
    axenstax_audio_configure(1, 1, 1, 0, 1);
    return disconnected.has(wet) && disconnected.has(filters[0]);
  }), true, "effects mute drops stored reflections");
  await quality(1);
  assert.equal(await page.evaluate(() => {
    axenstax_audio_bed("cave", 1);
    axenstax_audio_suspend(true);
    return delays.length === 4 && disconnected.has(filters[1]);
  }), true, "fresh delay after mute, dropped on focus loss");
  await page.evaluate(() => axenstax_audio_suspend(false));
  assert.equal(await page.evaluate(() => {
    axenstax_audio_bed("cave", 1);
    Object.defineProperty(document, "hidden", { value: true, configurable: true });
    document.dispatchEvent(new Event("visibilitychange"));
    const silent = disconnected.has(filters.at(-1)) && !sources.some(s => s.onended) &&
      !axenstax_audio_bed("forest", 1) && !axenstax_audio_play("bird1", 1, 0, 1);
    delete document.hidden;
    return silent;
  }), true, "hidden tab releases all sources and reflections");
  await action("clear");
  await status("Offline audio cleared");
  const caches = await page.evaluate(() => window.caches.keys());
  assert(caches.some(k => k.startsWith("axenstax-r")) && !caches.some(k => k.startsWith("axenstax-audio-")));
  await page.context().setOffline(false);
  await quality(2);
  await status("On demand");
  await page.waitForFunction(() => axenstax_audio_play("grass1", 1, 0, 1));
  assert(requests.includes(packs.ultra.grass1.path));

  for (const tier of [1, 2]) {
    const result = await page.evaluate(async tier => {
      const library = new AxenstaxAudioPack(tier);
      const { files } = await library.ready;
      const seams = {};
      let bytes = 0;
      for (const name of files.keys()) {
        const buf = await library.decode(ctx, name);
        bytes += buf.length * buf.numberOfChannels * 4;
        if (["lobby", "stream", "rain", "cave", "forest", "wind", "surf", "submerged", "embers"].includes(name)) {
          if (buf.numberOfChannels !== 2) throw Error(name + " must be stereo");
          for (let c = 0; c < buf.numberOfChannels; ++c) {
            const channel = buf.getChannelData(c);
            let differences = 0;
            for (let i = 1; i < channel.length; ++i) differences += (channel[i] - channel[i - 1]) ** 2;
            const jump = Math.abs(channel[0] - channel.at(-1)) / Math.sqrt(differences / channel.length);
            seams[name] = Math.max(seams[name] ?? 0, +jump.toFixed(2));
          }
        }
      }
      return { files: files.size, bytes, seams };
    }, tier);
    console.log(tier === 1 ? "Standard" : "Ultra", result);
    assert(Object.values(result.seams).every(n => Number.isFinite(n) && n < 10), "loop join is an ordinary sample step");
  }
  // Exercise eviction and pinning using short real AudioBuffers whose
  // reported lengths model larger recordings without allocating them.
  await quality(0);
  await page.evaluate(() => {
    window.largeDecodes = [];
    AxenstaxAudioPack.prototype.decode = async (context, name) => {
      largeDecodes.push(name);
      const buffer = context.createBuffer(1, 4096, 48000);
      Object.defineProperty(buffer, "length", { value: 8 * 1024 * 1024 });
      return buffer;
    };
  });
  await quality(1);
  await status("On demand");
  await page.waitForFunction(() => axenstax_audio_bed("lobby", 1));
  for (const name of ["ui", "confirm", "ui"]) {
    assert.equal(await page.evaluate(key => axenstax_audio_play(key, 1, 0, 1), name), false, "LRU miss");
  }
  assert.equal(await page.evaluate(() => axenstax_audio_bed("lobby", 0)), true, "active buffer pinned");
  assert.deepEqual(await page.evaluate(() => largeDecodes), ["lobby", "ui", "confirm", "ui"]);
  // Measure the actual compressor and trim at a quiet level, then with
  // eight coherent full-scale voices (well above typical gameplay).
  const peaks = await page.evaluate(async () => {
    const offline = new OfflineAudioContext(2, 48000, 48000);
    const create = offline.createGain.bind(offline);
    let master;
    offline.createGain = () => { const g = create(); master ??= g; return g; };
    axenstax_audio_attach(offline);
    axenstax_audio_configure(0, 1, 1, 1, 1);
    const tone = offline.createOscillator();
    const level = create();
    level.gain.setValueAtTime(0.05, 0);
    level.gain.setValueAtTime(8, 0.5);
    tone.connect(level).connect(master);
    tone.start();
    const samples = (await offline.startRendering()).getChannelData(0);
    return [Math.max(...samples.slice(0, 20000)), Math.max(...samples.slice(24000))];
  });
  assert(peaks[0] > 0.035 && peaks[0] < 0.06 && peaks[1] > 0.4 && peaks[1] < 1, JSON.stringify(peaks));
  console.log("Quiet / overload output peaks", peaks);
  assert.deepEqual(errors, []);
  console.log("Audio bridge, mixer, integrity, storage, offline reload and fallback passed");
} finally {
  await browser.close();
  server.closeAllConnections();
  server.close();
}
