// Optional static audio. No service-worker routes or changes to the installed
// game. Only an explicit offline download writes to these two named caches.
(() => {
    'use strict';
    const MiB = 1024 * 1024;
    const manifest = '/static/audio/v1/manifest.json';
    const tiers = ['', 'standard', 'ultra'];
    const cacheName = tier => 'axenstax-audio-v1-' + tier;
    const size = bytes => (bytes / 1e6).toFixed(1) + ' MB';

    function validate(data, tier) {
        const entries = Object.entries(JSON.parse(new TextDecoder().decode(data))[tier]);
        if (!entries.length || entries.length > 512) throw Error('Invalid audio list');
        const assets = new Map();
        let total = 0;
        for (const [name, file] of entries) {
            const { path, bytes, sha256 } = file;
            if (!/^[\w-]+$/.test(name) || typeof path !== 'string' || typeof sha256 !== 'string' ||
                !/^\/static\/audio\/v1\/(?:[\w-]+\/)*[\w.-]+\.ogg$/.test(path) ||
                !Number.isSafeInteger(bytes) || bytes < 1 || bytes > 16 * MiB ||
                !/^[a-f0-9]{64}$/.test(sha256) ||
                !path.endsWith('.' + sha256.slice(0, 16) + '.ogg')) throw Error('Invalid audio file');
            // Some cues share a recording. Count, download and decode it once.
            const shared = assets.get(path);
            if (shared && (bytes !== shared.bytes || sha256 !== shared.sha256)) throw Error('Conflicting audio file');
            file.id = shared?.id ?? name;
            if (!shared) {
                total += bytes;
                assets.set(path, file);
            }
        }
        if (total > 256 * MiB) throw Error('Audio pack too large');
        return { files: new Map(entries), assets, data, total };
    }

    class InvalidRecording extends Error {}

    async function read(response, limit) {
        if (response?.status !== 200 || !response.body) throw Error('Audio unavailable');
        const reader = response.body.getReader();
        const bytes = new Uint8Array(limit);
        let used = 0;
        while (true) {
            const { value, done } = await reader.read();
            if (done) break;
            if (used + value.length > limit) {
                await reader.cancel();
                throw new InvalidRecording('Oversized audio file');
            }
            bytes.set(value, used);
            used += value.length;
        }
        return used === limit ? bytes.buffer : bytes.slice(0, used).buffer;
    }

    async function get(path, limit, signal, cache) {
        signal.throwIfAborted();
        const request = new AbortController();
        const abort = () => request.abort();
        signal.addEventListener('abort', abort, { once: true });
        const timeout = setTimeout(abort, path === manifest ? 5000 : 30000);
        try {
            const result = await fetch(path, {
                credentials: 'omit', mode: 'same-origin', redirect: 'error',
                cache, signal: request.signal,
            });
            return await read(result, limit);
        } finally {
            clearTimeout(timeout);
            signal.removeEventListener('abort', abort);
        }
    }

    async function index(tier, signal) {
        const limit = 256 * 1024;
        try {
            return validate(await get(manifest, limit, signal, 'no-store'), tier);
        } catch {
            signal.throwIfAborted();
            const saved = await caches.match(manifest, { cacheName: cacheName(tier) });
            return validate(await read(saved, limit), tier);
        }
    }

    async function verify(data, file) {
        if (data.byteLength !== file.bytes) throw new InvalidRecording('Incomplete audio file');
        const hash = new Uint8Array(await crypto.subtle.digest('SHA-256', data));
        const hex = Array.from(hash, b => b.toString(16).padStart(2, '0')).join('');
        if (hex !== file.sha256) throw new InvalidRecording('Audio checksum failed');
        return data;
    }

    // The file names contain the digest prefix. Reuse the HTTP cache after
    // playback, but always verify bytes and bypass a bad copy once.
    async function fetchRecording(file, signal, damaged) {
        if (!damaged) {
            try {
                return await verify(await get(file.path, file.bytes, signal, 'force-cache'), file);
            } catch (error) {
                if (!(error instanceof InvalidRecording)) throw error;
            }
        }
        return verify(await get(file.path, file.bytes, signal, 'reload'), file);
    }

    // Both playback and offline downloads may ask for the same file. Each
    // consumer can cancel independently, including during a quality switch.
    const transfers = new Map();
    async function shared(file, signal, damaged) {
        signal.throwIfAborted();
        const key = file.path + file.sha256;
        let transfer = transfers.get(key);
        if (!transfer) {
            const controller = new AbortController();
            const promise = fetchRecording(file, controller.signal, damaged);
            transfer = { controller, promise, users: 0 };
            transfers.set(key, transfer);
        }
        transfer.users++;
        const release = () => {
            if (--transfer.users === 0) {
                transfers.delete(key);
                transfer.controller.abort();
            }
        };
        signal.addEventListener('abort', release, { once: true });
        try {
            const data = await transfer.promise;
            signal.throwIfAborted();
            return data;
        } finally {
            signal.removeEventListener('abort', release);
            if (!signal.aborted) release();
        }
    }

    // Storage can be disabled independently of Web Audio and playback.
    async function load(tier, file, signal, saveTo) {
        let hit;
        try {
            hit = await caches.match(file.path, { cacheName: cacheName(tier) });
            if (hit) return await verify(await read(hit, file.bytes), file);
        } catch { /* blocked cache or damaged copy */ }
        const data = await shared(file, signal, !!hit);
        signal.throwIfAborted();
        if (saveTo) await saveTo.put(file.path, new Response(data));
        return data;
    }

    // Reserve room for saved worlds. Browser estimates are advisory, and a
    // write can still fail. Reuse good files across cancellations and retries.
    async function download(tier, pack, signal, report) {
        const key = cacheName(tier);
        const cache = await caches.open(key);
        const saved = new Set((await cache.keys()).map(r => new URL(r.url).pathname));
        const estimate = await navigator.storage?.estimate?.().catch(() => null);
        let required = pack.data.byteLength;
        for (const file of pack.assets.values()) {
            if (!saved.has(file.path)) required += file.bytes;
        }
        if (estimate && estimate.quota - estimate.usage < required + 8 * MiB) {
            throw new DOMException('Insufficient space', 'QuotaExceededError');
        }
        let bytes = 0;
        for (const file of pack.assets.values()) {
            signal.throwIfAborted();
            report('Downloading ' + size(bytes) + ' / ' + size(pack.total));
            await load(tier, file, signal, cache);
            bytes += file.bytes;
            saved.delete(file.path);
        }
        // Publish the list only after all files pass. A cancelled update
        // leaves the previous complete pack discoverable offline.
        signal.throwIfAborted();
        await cache.put(manifest, new Response(pack.data));
        saved.delete(manifest);
        for (const path of saved) {
            signal.throwIfAborted();
            await cache.delete(path);
        }
    }

    async function describe(tier, pack) {
        const key = cacheName(tier);
        const summary = 'On demand · ' + size(pack.total) + ' offline download';
        try {
            if (!(await caches.has(key))) return summary;
            const paths = new Set((await (await caches.open(key)).keys()).map(r => new URL(r.url).pathname));
            const n = [...pack.assets.values()].filter(f => paths.has(f.path)).length;
            if (n && n === pack.assets.size && paths.has(manifest)) {
                return 'Saved offline · ' + size(pack.total);
            }
            if (n) return 'Partly saved · ' + n + ' / ' + pack.assets.size + ' files';
            return summary;
        } catch {
            return 'On demand · offline storage unavailable';
        }
    }

    class AudioPack {
        constructor(quality) {
            this.tier = tiers[quality];
            this.life = new AbortController();
            this.status = 'Lightweight · no downloads';
            this.failed = new Map();
            this.revision = 0;
            if (this.tier) this.prepare();
        }

        prepare() {
            this.status = 'Checking audio pack…';
            this.checking = true;
            const revision = this.revision;
            this.ready = index(this.tier, this.life.signal).then(async pack => {
                this.files = pack.files;
                const status = await describe(this.tier, pack);
                if (!this.job && revision === this.revision) this.status = status;
                return pack;
            }).catch(() => {
                if (!this.job && revision === this.revision) this.status = 'Audio pack unavailable · retry when online';
                return null;
            }).finally(() => { this.checking = false; });
        }

        dispose() {
            this.life.abort();
            this.job?.abort();
        }

        action(action) {
            if (action === 'cancel' && this.job && !this.clearing) {
                this.job.abort();
                this.job = null;
                this.status = 'Cancelled · retry to resume';
                return;
            }
            if (this.clearing || !['clear', 'download', 'retry'].includes(action)) return;
            if (action !== 'clear' && (!this.tier || this.job)) return;
            this.job?.abort();
            this.revision++;
            const job = new AbortController();
            this.job = job;
            this.failed.clear();
            this.manage(action, job.signal).catch(e => {
                if (!job.signal.aborted) {
                    this.status = e.name === 'QuotaExceededError' ? 'Low storage · free space and retry'
                        : this.clearing ? 'Could not clear offline audio'
                        : 'Download incomplete · check connection or storage and retry';
                }
            }).finally(() => {
                if (this.job === job) {
                    this.job = null;
                    this.clearing = false;
                }
            });
        }

        async manage(action, signal) {
            if (action === 'clear') {
                this.clearing = true;
                this.status = 'Clearing offline audio…';
                await Promise.all(tiers.slice(1).map(t => caches.delete(cacheName(t))));
                this.status = 'Offline audio cleared';
                return;
            }
            if (!this.files && !this.checking) this.prepare();
            this.status = 'Checking download…';
            const pack = await this.ready;
            signal.throwIfAborted();
            if (!pack) throw Error('Audio pack unavailable');
            await download(this.tier, pack, signal, text => { this.status = text; });
            signal.throwIfAborted();
            this.failed.clear();
            this.status = 'Saved offline · ' + size(pack.total);
        }

        // Demand-driven decoding. No completion callback may start a voice:
        // the engine will ask again if a bed is still wanted or a cue repeats.
        async decode(ctx, name) {
            const file = this.files.get(name);
            const data = await load(this.tier, file, this.life.signal);
            this.life.signal.throwIfAborted();
            // decodeAudioData detaches its input. Other consumers may still
            // need the verified original to write the offline copy.
            return ctx.decodeAudioData(data.slice(0));
        }
    }

    window.AxenstaxAudioPack = AudioPack;
})();
