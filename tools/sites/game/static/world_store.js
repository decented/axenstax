// Axe'n'Stax — IndexedDB world store (Phase 1α local-first worlds).
//
// Stores packed world blobs (tar+gzip, produced by pack_world on the Rust
// side) keyed by "<pubkey>:<world_name>". Per-pubkey scoping is the only
// isolation — no encryption at rest for alpha.
//
// Exposes these async functions on `window`:
//   axenstax_save_world(pubkey, name, bytes, meta, base)   → Promise<{name, card, revision}>
//   axenstax_create_world(pubkey, name, u8array, meta_json) → Promise<boolean> (false on collision)
//   axenstax_load_world(pubkey, name, withCard = false)    → Promise<bytes | {blob, card, revision} | null>
//   axenstax_edit_world(pubkey, name, title, description, stamp)  → Promise<void>
//   axenstax_list_worlds(pubkey)                           → Promise<Array<meta>>
//   axenstax_delete_world(pubkey, name, stamp)                    → Promise<void>
//   axenstax_profile_download(name, u8array)               → Promise<void>  (triggers a <name> .axeprofile download)
//   axenstax_pick_world_file()                             → Promise<{name, bytes} | null>
//   axenstax_pick_skin_file()                              → Promise<{name, bytes} | null>  (a 64×64 PNG skin)

(function () {
    'use strict';

    const DB_NAME = 'axenstax_worlds';
    // 0.5.5 opens version 1 for every operation and can replace a world
    // unconditionally. Advance only the database version, never the rows.
    const DB_VERSION = 2;
    const STORE = 'worlds';
    const script = typeof document !== 'undefined' && document.currentScript;
    const wrongPage = script?.src && script.dataset.worldStore !== '2';
    const review = new Error('Review the update before opening worlds.');
    const blocked = new Error('Close other tabs of the game and try again.');
    let waiting = false;
    let exporting = false;
    let needsReview = false;

    function openDb(action) {
        if (wrongPage) return Promise.reject(new Error('Refresh the game before opening worlds.'));
        if (waiting) return Promise.reject(blocked);
        if (exporting && action !== 'read') return Promise.reject(review);
        return new Promise((resolve, reject) => {
            const req = indexedDB.open(DB_NAME, exporting ? 1 : DB_VERSION);
            let stopped = false;
            let reason;
            function stop() {
                // An open request cannot be cancelled. Abort its upgrade if
                // the other tab eventually releases its connection.
                stopped = waiting = true;
                reject(blocked);
            }
            req.onblocked = stop;
            // A second open can queue behind another tab's blocked upgrade
            // without getting its own blocked event. Bound preflight only.
            const timer = action === 'check' || action === 'upgrade' || exporting
                ? setTimeout(stop, 10000) : null;
            req.onupgradeneeded = event => {
                if (timer) clearTimeout(timer);
                if (stopped || exporting) {
                    req.transaction.abort();
                } else if (event.oldVersion === 0) {
                    const store = req.result.createObjectStore(STORE, { keyPath: 'key' });
                    store.createIndex('by_pubkey', 'pubkey', { unique: false });
                } else if (action !== 'upgrade') {
                    // Atomic check under the upgrade lock. No databases()
                    // dependency and no race with an older tab's first save.
                    const count = req.transaction.objectStore(STORE).count();
                    count.onsuccess = () => {
                        if (count.result || action !== 'check') {
                            reason = review;
                            req.transaction.abort();
                        }
                    };
                }
            };
            req.onsuccess = () => {
                if (timer) clearTimeout(timer);
                if (stopped) {
                    waiting = false;
                    req.result.close();
                } else {
                    req.result.onversionchange = () => req.result.close();
                    resolve(req.result);
                }
            };
            req.onerror = () => {
                if (timer) clearTimeout(timer);
                if (stopped) waiting = false;
                reject(reason || req.error || new Error('open failed'));
            };
        });
    }

    async function prepare(approve = false) {
        try {
            const db = await openDb(approve && needsReview ? 'upgrade' : 'check');
            db.close();
            needsReview = false;
            return true;
        } catch (error) {
            if (error !== review) throw error;
            needsReview = true;
            return false;
        }
    }

    // Keep the preflight backup on the same sanitised export path as the
    // lobby. Only list and load may use version 1, both read-only.
    async function backupPrevious() {
        if (!needsReview || exporting) throw review;
        exporting = true;
        try {
            return await window.wasmBindings.backup_before_upgrade();
        } finally {
            exporting = false;
        }
    }

    function key(pubkey, name) {
        return pubkey + ':' + name;
    }

    function validPubkey(pk) {
        // "local" is the guest namespace for the login-free web sandbox — the
        // engine's `save::wasm_storage_key()` returns it when there's no pubkey.
        // Accept it alongside a 64-hex persona key so guest worlds save/load/list/
        // delete/export instead of throwing "bad pubkey".
        return pk === 'local' || (typeof pk === 'string' && /^[0-9a-f]{64}$/i.test(pk));
    }

    // A revision is local to this device and has no identity information.
    // getRandomValues also works on a household's plain HTTP origin.
    function freshRevision() {
        return Array.from(crypto.getRandomValues(new Uint8Array(16))).join('-');
    }

    // Legacy records lack a revision. Avoid writing a single byte or retaining
    // every archive merely to list the player's worlds. For a destructive
    // action we check the digest, then compare the exact bytes in the write.
    async function legacyStamp(blob) {
        if (!crypto.subtle) return 'legacy-unavailable';
        const hash = await crypto.subtle.digest('SHA-256', blob);
        return 'legacy-' + Array.from(new Uint8Array(hash)).join('-');
    }

    function cardRevision(record) {
        return record.card_revision || record.revision;
    }

    function sameVisit(current, base) {
        if (base === null) return current === undefined;
        if (!current) return false;
        if (typeof base === 'string') return base.length > 0 && current.revision === base;
        // Older records have no revision. Compare their actual bytes once.
        // Neither a one-second clock nor a size can distinguish two saves.
        if (current.revision || !(base instanceof Uint8Array)) return false;
        const bytes = current.blob instanceof ArrayBuffer ? new Uint8Array(current.blob) : current.blob;
        return bytes instanceof Uint8Array && bytes.length === base.length
            && bytes.every((value, i) => value === base[i]);
    }

    // The first writer keeps the name. Another tab may have deleted the old
    // record or saved a different walk since we opened it. Keep this visit as
    // a local copy, without restoring a deletion or replacing either version.
    function saveVisit(store, record, base, reject) {
        const req = store.get(record.key);
        req.onsuccess = () => {
            const current = req.result;
            if (sameVisit(current, base)) {
                if (current) {
                    // Editing a title never changes the gameplay revision.
                    // Keep any such edit that committed while this tab played.
                    Object.assign(record.meta, storedCard(current));
                    store.put(record);
                } else {
                    store.add(record);
                }
                return;
            }
            const title = record.meta.display_name || record.name;
            // Trial keys are hidden and reused. A recovered copy needs an
            // ordinary world card even if the visit was in a Trial.
            const original = record.name.replace(/^exp-/i, 'exp_');
            function reserve(n) {
                if (n > 16) {
                    reject(new Error('copies full'));
                    return;
                }
                const suffix = n === 1 ? ' (recovered)' : ' (recovered ' + n + ')';
                const candidate = original + suffix;
                const wanted = key(record.pubkey, candidate);
                const probe = store.getKey(wanted);
                probe.onsuccess = () => {
                    if (probe.result !== undefined) {
                        reserve(n + 1);
                        return;
                    }
                    record.key = wanted;
                    record.name = candidate;
                    record.meta.display_name = title + suffix;
                    record.meta.cloud_save = false;
                    store.add(record);
                };
            }
            reserve(1);
        };
    }

    // The current record, any suffix reservation and the resulting write
    // all belong to one transaction. The receipt leaves only on commit.
    async function write(pubkey, name, u8array, meta_json, createOnly, base) {
        if (!validPubkey(pubkey)) throw new Error('bad pubkey');
        if (!name) throw new Error('bad name');
        let meta;
        try { meta = JSON.parse(meta_json); }
        catch (e) { throw new Error('meta parse: ' + e.message); }
        const db = await openDb();
        try {
            return await new Promise((resolve, reject) => {
                const tx = db.transaction(STORE, 'readwrite');
                const store = tx.objectStore(STORE);
                // A successful request can still fail at commit. An error
                // bubbles from the request before tx.error is set on abort.
                tx.oncomplete = () => resolve(createOnly ? true : {
                    name: record.name, card: cardFor(record), revision: record.revision,
                });
                tx.onabort = () => {
                    if (createOnly && tx.error?.name === 'ConstraintError') resolve(false);
                    else reject(tx.error || new Error('The browser stopped the save.'));
                };
                const record = {
                    key: key(pubkey, name),
                    pubkey,
                    name,
                    blob: u8array,
                    meta,
                    revision: freshRevision(),
                    last_saved: Math.floor(Date.now() / 1000),
                    size: u8array.byteLength,
                };
                if (createOnly) store.add(record);
                else saveVisit(store, record, base, reject);
            });
        } catch (e) {
            if (e && e.name === 'QuotaExceededError') {
                throw new Error('quota');
            }
            throw e;
        } finally {
            db.close();
        }
    }

    function save(pubkey, name, u8array, meta_json, base) {
        if (base === undefined) return Promise.reject(new Error('Refresh the game before saving.'));
        return write(pubkey, name, u8array, meta_json, false, base);
    }

    function create(pubkey, name, u8array, meta_json) {
        return write(pubkey, name, u8array, meta_json, true);
    }

    // Some older rows have an incomplete label. Only an actual stored
    // field may win over the copy in the archive on open or export.
    function storedCard(record) {
        const card = {};
        if (typeof record.meta?.display_name === 'string') card.display_name = record.meta.display_name;
        if (typeof record.meta?.description === 'string') card.description = record.meta.description;
        if (typeof record.meta?.cloud_save === 'boolean') card.cloud_save = record.meta.cloud_save;
        return card;
    }

    function cardFor(record) {
        const meta = storedCard(record);
        return {
            display_name: meta.display_name || record.name,
            description: meta.description || '',
            cloud_save: !!meta.cloud_save,
        };
    }

    async function load(pubkey, name, withCard = false) {
        if (!validPubkey(pubkey)) throw new Error('bad pubkey');
        if (!name) throw new Error('bad name');
        const db = await openDb('read');
        try {
            return await new Promise((resolve, reject) => {
                const tx = db.transaction(STORE, 'readonly');
                const req = tx.objectStore(STORE).get(key(pubkey, name));
                tx.onabort = () => reject(tx.error || new Error('Could not open the saved world.'));
                tx.oncomplete = () => {
                    const rec = req.result;
                    if (!rec) { resolve(null); return; }
                    if (!(rec.blob instanceof Uint8Array || rec.blob instanceof ArrayBuffer)) {
                        reject(new Error('Missing world data.'));
                        return;
                    }
                    const blob = rec.blob instanceof Uint8Array
                        ? rec.blob
                        : new Uint8Array(rec.blob);
                    resolve(withCard ? { blob, card: storedCard(rec), revision: rec.revision || blob } : blob);
                };
                req.onerror = () => reject(req.error || new Error('get failed'));
            });
        } finally {
            db.close();
        }
    }

    // A confirmation belongs to the card that opened it. Never point it at
    // a newer record just because that record has the same folder name.
    async function changeCard(pubkey, name, stamp, patch) {
        if (!validPubkey(pubkey)) throw new Error('bad pubkey');
        if (!name || !stamp || typeof stamp !== 'string') throw new Error('bad card');
        const stale = new Error('World changed.');
        let legacy;
        if (stamp.startsWith('legacy-')) {
            if (stamp === 'legacy-unavailable') throw new Error('Save this world first.');
            legacy = await load(pubkey, name);
            if (!legacy || await legacyStamp(legacy) !== stamp) throw stale;
        }
        const db = await openDb();
        try {
            await new Promise((resolve, reject) => {
                const tx = db.transaction(STORE, 'readwrite');
                const store = tx.objectStore(STORE);
                tx.oncomplete = () => resolve();
                tx.onabort = () => reject(tx.error || new Error('The browser stopped the change.'));
                const req = store.get(key(pubkey, name));
                req.onsuccess = () => {
                    const record = req.result;
                    if (!record) {
                        reject(new Error('World no longer exists.'));
                        return;
                    }
                    const current = cardRevision(record);
                    if (current ? current !== stamp : !legacy || !sameVisit(record, legacy)) {
                        reject(stale);
                        return;
                    }
                    if (patch) {
                        record.meta = { ...record.meta, ...patch };
                        record.card_revision = freshRevision();
                        store.put(record);
                    } else {
                        store.delete(key(pubkey, name));
                    }
                };
            });
        } finally {
            db.close();
        }
    }

    async function edit(pubkey, name, title, description, stamp) {
        if (typeof title !== 'string' || typeof description !== 'string') throw new Error('bad edit');
        return changeCard(pubkey, name, stamp, { display_name: title, description });
    }

    function del(pubkey, name, stamp) {
        return changeCard(pubkey, name, stamp, null);
    }

    async function list(pubkey) {
        if (!validPubkey(pubkey)) throw new Error('bad pubkey');
        const db = await openDb('read');
        try {
            return await new Promise((resolve, reject) => {
                const tx = db.transaction(STORE, 'readonly');
                const store = tx.objectStore(STORE);
                const index = store.index('by_pubkey');
                const req = index.openCursor(IDBKeyRange.only(pubkey));
                const out = [];
                tx.onabort = () => reject(tx.error || new Error('Could not list saved worlds.'));
                tx.oncomplete = () => Promise.all(out).then(rows => {
                    if (rows.some(row => !row)) reject(new Error('Could not read the saved world.'));
                    else resolve(rows);
                }, reject);
                req.onsuccess = () => {
                    const cursor = req.result;
                    if (!cursor) return;
                    const r = cursor.value;
                    const entry = {
                        name: r.name,
                        size: r.size ?? r.blob?.byteLength ?? 0,
                        last_saved: r.last_saved ?? 0,
                        game_mode: (r.meta && r.meta.game_mode) || 'survival',
                        ...cardFor(r),
                        difficulty: (r.meta && r.meta.difficulty) || 'normal',
                    };
                    const stamp = cardRevision(r);
                    out.push(stamp ? { ...entry, stamp }
                        : legacyStamp(r.blob).then(stamp => ({ ...entry, stamp }), () => null));
                    cursor.continue();
                };
                req.onerror = () => reject(req.error || new Error('cursor failed'));
            });
        } finally {
            db.close();
        }
    }

    // No raw-blob download: the stored blob is the owner's own persistence (it
    // carries the PoP secret and an unwashed Plan keep), so a world leaves only
    // through the engine's export (`export_world_wasm`: the Rust scrub). The old
    // `axenstax_export_world` helper had no caller and was removed (Tier 3 S6a,
    // review 2).

    // "Take your worlds to native" — download a whole-profile bundle the
    // desktop app can import. `bytes` is the packed `.axeprofile` container
    // built engine-side (profile_bundle::pack); this only wraps it in a Blob
    // and drives a temporary <a download> click. Purely
    // local: nothing is uploaded, nothing leaves the machine.
    async function profileDownload(name, bytes) {
        const u8 = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
        const blob = new Blob([u8], { type: 'application/octet-stream' });
        const url = URL.createObjectURL(blob);
        try {
            const a = document.createElement('a');
            a.href = url;
            a.download = name || 'axenstax-profile.axeprofile';
            a.style.display = 'none';
            document.body.appendChild(a);
            a.click();
            document.body.removeChild(a);
        } finally {
            // Revoke after a tick so the download has a chance to start.
            setTimeout(() => URL.revokeObjectURL(url), 0);
        }
    }

    // Open a file picker for `.axeworld` files. Resolves with
    // { name, bytes } (basename without extension + the file as a Uint8Array)
    // once a file is chosen, or `null` if the picker is cancelled/closed.
    function pickWorldFile() {
        return new Promise((resolve, reject) => {
            const input = document.createElement('input');
            input.type = 'file';
            input.accept = '.axeworld';
            input.style.display = 'none';
            let settled = false;

            const cleanup = () => {
                if (input.parentNode) input.parentNode.removeChild(input);
            };

            input.addEventListener('change', () => {
                if (settled) return;
                settled = true;
                const file = input.files && input.files[0];
                if (!file) { cleanup(); resolve(null); return; }
                const basename = file.name.replace(/\.axeworld$/i, '');
                const reader = new FileReader();
                reader.onload = () => {
                    cleanup();
                    resolve({ name: basename, bytes: new Uint8Array(reader.result) });
                };
                reader.onerror = () => {
                    cleanup();
                    reject(reader.error || new Error('read failed'));
                };
                reader.readAsArrayBuffer(file);
            });

            // `cancel` fires when the picker is dismissed without a selection
            // (supported in modern Chromium). Treated as a no-op (null).
            input.addEventListener('cancel', () => {
                if (settled) return;
                settled = true;
                cleanup();
                resolve(null);
            });

            document.body.appendChild(input);
            input.click();
        });
    }

    // Open a file picker for a PNG skin (the player's 64×64 avatar texture).
    // Resolves with { name, bytes } (the original filename + the file as a
    // Uint8Array), or `null` if the picker is cancelled/closed. Unlike
    // pickWorldFile this needs no pubkey — it only reads a local file; the
    // caller decodes/validates the PNG and persists it via the cosmetic bridge.
    function pickSkinFile() {
        return new Promise((resolve, reject) => {
            const input = document.createElement('input');
            input.type = 'file';
            input.accept = '.png,image/png';
            input.style.display = 'none';
            let settled = false;

            const cleanup = () => {
                if (input.parentNode) input.parentNode.removeChild(input);
            };

            input.addEventListener('change', () => {
                if (settled) return;
                settled = true;
                const file = input.files && input.files[0];
                if (!file) { cleanup(); resolve(null); return; }
                const reader = new FileReader();
                reader.onload = () => {
                    cleanup();
                    resolve({ name: file.name, bytes: new Uint8Array(reader.result) });
                };
                reader.onerror = () => {
                    cleanup();
                    reject(reader.error || new Error('read failed'));
                };
                reader.readAsArrayBuffer(file);
            });

            // `cancel` fires when the picker is dismissed without a selection
            // (supported in modern Chromium). Treated as a no-op (null).
            input.addEventListener('cancel', () => {
                if (settled) return;
                settled = true;
                cleanup();
                resolve(null);
            });

            // Window-focus fallback: the `cancel` event isn't reliably delivered
            // on every dismiss path (OS dialog quirks), which would leave this
            // promise pending forever and the engine's `picking` flag stuck true
            // — disabling Upload for the rest of the session. The window regains
            // focus when the dialog closes, so on the first focus after opening,
            // give `change` a short grace period to win, then settle as cancelled
            // if no file was chosen. Guarded by `settled` so a real `change`
            // (or `cancel`) still takes precedence.
            const onFocus = () => {
                setTimeout(() => {
                    if (settled) return;
                    if (!input.files || input.files.length === 0) {
                        settled = true;
                        cleanup();
                        resolve(null);
                    }
                }, 400);
            };
            window.addEventListener('focus', onFocus, { once: true });

            document.body.appendChild(input);
            input.click();
        });
    }

    // Exhibits (Creator Gallery) — fetch one authored exhibit image, served
    // same-origin from the world's exhibit set. Sanitised ref; rejects on a bad
    // ref / HTTP error so the engine skips that exhibit and keeps walking. (The
    // server route is finalised in Phase 3/4; this is the client contract.)
    async function loadExhibitArt(world, imageRef) {
        const safe = String(imageRef).replace(/[^a-z0-9_.-]/gi, '');
        if (!safe || safe.indexOf('..') !== -1) throw new Error('bad exhibit ref');
        const resp = await fetch('/exhibits/' + safe, { cache: 'force-cache' });
        if (!resp.ok) throw new Error('exhibit ' + safe + ' HTTP ' + resp.status);
        const buf = await resp.arrayBuffer();
        return new Uint8Array(buf);
    }

    window.axenstax_store_version = wrongPage ? null : 2;
    window.axenstax_prepare_worlds = prepare;
    window.axenstax_backup_previous = backupPrevious;
    window.axenstax_save_world = save;
    window.axenstax_create_world = create;
    window.axenstax_load_world = load;
    window.axenstax_edit_world = edit;
    window.axenstax_load_exhibit_art = loadExhibitArt;
    window.axenstax_list_worlds = list;
    window.axenstax_delete_world = del;
    window.axenstax_profile_download = profileDownload;
    window.axenstax_pick_world_file = pickWorldFile;
    // Campaign G — pick an .axeghost file (a shared race ghost). Same
    // input-element flow as pickSkinFile, different accept filter.
    function pickGhostFile() {
        return new Promise((resolve, reject) => {
            const input = document.createElement('input');
            input.type = 'file';
            input.accept = '.axeghost,application/json';
            input.style.display = 'none';
            let settled = false;

            const cleanup = () => {
                if (input.parentNode) input.parentNode.removeChild(input);
            };

            input.addEventListener('change', () => {
                if (settled) return;
                settled = true;
                const file = input.files && input.files[0];
                if (!file) { cleanup(); resolve(null); return; }
                const reader = new FileReader();
                reader.onload = () => {
                    cleanup();
                    resolve({ name: file.name, bytes: new Uint8Array(reader.result) });
                };
                reader.onerror = () => {
                    cleanup();
                    reject(reader.error || new Error('read failed'));
                };
                reader.readAsArrayBuffer(file);
            });

            input.addEventListener('cancel', () => {
                if (settled) return;
                settled = true;
                cleanup();
                resolve(null);
            });

            document.body.appendChild(input);
            input.click();
        });
    }

    window.axenstax_pick_skin_file = pickSkinFile;
    window.axenstax_pick_ghost_file = pickGhostFile;
})();
