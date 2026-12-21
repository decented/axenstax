// Each installed worker owns one verified game shell and all its boot files.
// An update waits for the last game window to close, including windows with
// older registration scripts which would reload on a change of controller.
const CACHE_REV = 4;
const CACHE = 'axenstax-r' + CACHE_REV + '-__BUILD_ID__';
const ASSETS = __ASSETS__;
const paths = Object.keys(ASSETS);

async function installGame() {
    const glue = paths.filter(path => /^\/axenstax-engine-[a-f0-9]+\.js$/.test(path));
    if (glue.length !== 1 || !ASSETS[glue[0].replace(/\.js$/, '_bg.wasm')]) {
        throw new Error('Incomplete game bundle');
    }
    // addAll commits atomically. A rollout mid-install, a truncated response
    // or storage pressure must leave the working generation intact. Reuse
    // content-addressed files in the HTTP cache when they match the digest.
    const cache = await caches.open(CACHE);
    await cache.addAll(paths.map(path => new Request(path, {
        integrity: ASSETS[path], redirect: 'error', mode: 'same-origin',
        cache: path.startsWith('/axenstax-engine-') ? 'default' : 'no-cache',
    })));
    return cache;
}

self.addEventListener('install', event => {
    event.waitUntil(installGame());
});

self.addEventListener('activate', event => {
    event.waitUntil((async () => {
        // Previous game workers used the engine stem, a timestamp or "dev".
        const ours = /^axenstax-r(?:4-[a-f0-9]{64}|[123]-(?:axenstax-engine-[a-f0-9]+_bg|\d{10}|dev))$/;
        for (const name of await caches.keys()) {
            if (name !== CACHE && ours.test(name)) await caches.delete(name);
        }
        await self.clients.claim();
    })());
});

async function launch() {
    try {
        const cache = await caches.open(CACHE);
        const saved = new Set((await cache.keys()).map(req => req.url));
        if (paths.every(path => saved.has(new URL(path, self.location).href))) {
            return await cache.match('/');
        }
        // Eviction does not necessarily remove the registration. Repair a
        // partial or missing installation before loading any of its scripts.
        return await (await installGame()).match('/');
    } catch (_) {
        // There may be a newer deployment or no room to cache a whole copy.
        // Use its own stamped page online without mutating this generation.
        try {
            return await fetch('/', { cache: 'no-cache' });
        } catch (_) {
            return new Response('The offline game is incomplete. Reconnect and reload. Keep this site’s data to protect your saved worlds.', {
                status: 503, headers: { 'Content-Type': 'text/plain; charset=utf-8' },
            });
        }
    }
}

// Optional texture packs are fetched on demand. A quota failure must not
// prevent the online game from using a texture.
async function texture(request) {
    const cached = await caches.match(request, { cacheName: CACHE });
    if (cached) return cached;
    const response = await fetch(request, { redirect: 'error' });
    if (response.ok) {
        try { await (await caches.open(CACHE)).put(request, response.clone()); }
        catch (_) { /* optional */ }
    }
    return response;
}

// Installation uses same-origin GETs without Origin. Chromium can send
// Origin on the anonymous module and WASM loads, missing Vary: Origin even
// for this site's own verified files. Only reconcile those two requests.
async function bootAsset(req, path) {
    const hit = await caches.match(req, { cacheName: CACHE });
    if (hit) return hit;
    if (!/^\/axenstax-engine-[a-f0-9]+(?:_bg\.wasm|\.js)$/.test(path) ||
        req.mode !== 'cors' || req.headers.get('Origin') !== self.location.origin) {
        return fetch(req);
    }

    const cache = await caches.open(CACHE);
    const keys = (await cache.keys()).filter(key => key.url === req.url);
    if (keys.length !== 1 || keys[0].headers.has('Origin')) return fetch(req);
    const saved = await cache.match(keys[0]);
    if (!saved || saved.type !== 'basic' || saved.redirected) return fetch(req);
    const allow = saved.headers.get('Access-Control-Allow-Origin');
    if (allow && allow !== self.location.origin && allow !== '*') return fetch(req);
    const vary = (saved.headers.get('Vary') || '').toLowerCase().split(',').map(h => h.trim());
    if (!vary.includes('origin') || vary.some(h => !h || h === '*' ||
        (h !== 'origin' && keys[0].headers.get(h) !== req.headers.get(h)))) return fetch(req);
    return saved;
}

self.addEventListener('fetch', event => {
    const req = event.request;
    const url = new URL(req.url);
    if (req.method !== 'GET' || url.origin !== self.location.origin) return;
    if (req.mode === 'navigate' && ['/', '/index.html', '/game'].includes(url.pathname)) {
        event.respondWith(launch());
        return;
    }
    // Exact, public resources only. No cache access for API, auth, skin
    // lookups, arbitrary same-origin URLs or queries with private data.
    const path = url.pathname + url.search;
    if (path !== '/' && Object.hasOwn(ASSETS, path)) {
        event.respondWith(bootAsset(req, path));
    } else if (/^\/static\/packs\/(?:index\.json|[\w-]+\/[\w/-]+\.png)$/.test(path)) {
        event.respondWith(texture(req));
    }
});
