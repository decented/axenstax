// Drive the actual bridge with a manually completed IndexedDB transaction.
// Commit and abort are separate from a request reporting success.
import { strict as assert } from 'node:assert';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { setImmediate } from 'node:timers/promises';
import { runInNewContext } from 'node:vm';

const js = readFileSync(new URL('./static/world_store.js', import.meta.url), 'utf8');

function openStore() {
    const window = {};
    const transactions = [];
    const database = {
        transaction(name, mode) {
            assert.equal(name, 'worlds');
            const tx = {
                mode,
                objectStore() {
                    return {
                        add(record) { tx.method = 'add'; tx.record = record; },
                        put(record) { tx.method = 'put'; tx.record = record; },
                        get(key) { tx.key = key; return tx.read = {}; },
                        delete(key) { tx.method = 'delete'; tx.key = key; },
                        index() {
                            return { openCursor() { return tx.cursor = {}; } };
                        },
                    };
                },
                abort(name) {
                    this.error = new DOMException(name, name);
                    this.onabort();
                },
            };
            transactions.push(tx);
            return tx;
        },
        close() {},
    };
    const indexedDB = {
        open() {
            const req = { result: database };
            queueMicrotask(() => req.onsuccess());
            return req;
        },
    };
    runInNewContext(js, { window, indexedDB, Uint8Array, ArrayBuffer, IDBKeyRange: { only: x => x } });
    return { window, transactions };
}

const write = (fn, byte = 1) => fn('local', 'valley', new Uint8Array([byte]), '{}');

test('concurrent restores are create-only and report a collision separately', async () => {
    const { window, transactions } = openStore();
    const first = write(window.axenstax_create_world);
    const second = write(window.axenstax_create_world, 2);
    await setImmediate();
    assert.equal(transactions.length, 2);
    for (const tx of transactions) {
        assert.equal(tx.method, 'add');
        assert.equal(tx.record.key, 'local:valley');
    }
    transactions[0].oncomplete();
    transactions[1].abort('ConstraintError');
    assert.deepEqual(await Promise.all([first, second]), [true, false]);
});

test('an ordinary save still replaces its record and waits for commit', async () => {
    const { window, transactions } = openStore();
    let landed = false;
    const result = write(window.axenstax_save_world).then(() => { landed = true; });
    await setImmediate();
    assert.equal(transactions[0].method, 'put');
    assert.equal(landed, false);
    transactions[0].oncomplete();
    await result;
    assert.equal(landed, true);
});

test('quota and abort reject both kinds of write without claiming a collision', async () => {
    for (const action of ['axenstax_save_world', 'axenstax_create_world']) {
        const { window, transactions } = openStore();
        const quota = write(window[action]);
        const abort = write(window[action]);
        await setImmediate();
        transactions[0].abort('QuotaExceededError');
        transactions[1].abort('AbortError');
        await Promise.all([assert.rejects(quota, /quota/), assert.rejects(abort, /AbortError/)]);
    }
});

test('a list aborted after the last cursor read is not an empty world list', async () => {
    const { window, transactions } = openStore();
    const listing = window.axenstax_list_worlds('local');
    await setImmediate();
    const [tx] = transactions;
    tx.cursor.result = null;
    tx.cursor.onsuccess();
    tx.abort('AbortError');
    await assert.rejects(listing, /AbortError/);
});

test('a rename preserves newer gameplay bytes and all world rules in one transaction', async () => {
    const { window, transactions } = openStore();
    let done = false;
    const edit = window.axenstax_edit_world('local', 'valley', 'Millrace', 'By the river').then(() => { done = true; });
    await setImmediate();
    const [tx] = transactions;
    assert.equal(tx.mode, 'readwrite');
    assert.equal(tx.key, 'local:valley');
    const newer = new Uint8Array([12, 37, 81]);
    tx.read.result = {
        key: tx.key, name: 'valley', blob: newer, size: 3, last_saved: 75,
        meta: { display_name: 'Valley', version: 52, commands_enabled: false, seed: 200 },
    };
    tx.read.onsuccess();
    await setImmediate();
    assert.equal(tx.method, 'put');
    assert.equal(tx.record.blob, newer);
    assert.equal(tx.record.last_saved, 75);
    assert.deepEqual({ ...tx.record.meta }, {
        display_name: 'Millrace', description: 'By the river', version: 52, commands_enabled: false, seed: 200,
    });
    assert.equal(transactions.length, 1);
    assert.equal(done, false);
    tx.oncomplete();
    await edit;
    assert.equal(done, true);
});

test('an edit of a missing record never recreates it or claims success', async () => {
    const { window, transactions } = openStore();
    const edit = window.axenstax_edit_world('local', 'valley', 'Millrace', 'By the river');
    await setImmediate();
    const [tx] = transactions;
    tx.read.onsuccess();
    assert.equal(tx.method, undefined);
    tx.oncomplete();
    await assert.rejects(edit, /no longer exists/);
});

test('open returns the label and bytes of the same committed record', async () => {
    const { window, transactions } = openStore();
    for (const withCard of [true, false]) {
        const opened = window.axenstax_load_world('local', 'valley', withCard);
        await setImmediate();
        const tx = transactions.at(-1);
        tx.read.result = {
            name: 'valley', blob: new Uint8Array([23]).buffer, meta: { display_name: 'Bankside', description: 'The path' },
        };
        tx.oncomplete();
        const result = await opened;
        assert.deepEqual([...(withCard ? result.blob : result)], [23]);
        if (withCard) assert.deepEqual({ ...result.card }, {
            display_name: 'Bankside', description: 'The path', cloud_save: false,
        });
    }
});

test('abort after the request refuses a read, edit or deletion', async () => {
    const { window, transactions } = openStore();
    for (const operation of ['load', 'edit', 'delete']) {
        const pending = window['axenstax_' + operation + '_world']('local', 'valley', 'New', '');
        await setImmediate();
        const tx = transactions.at(-1);
        if (tx.read) {
            tx.read.result = { name: 'valley', blob: new Uint8Array([4]) };
            tx.read.onsuccess?.();
        }
        tx.abort('AbortError');
        await assert.rejects(pending, /AbortError/);
    }
});
