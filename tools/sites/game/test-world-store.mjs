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
    runInNewContext(js, { window, indexedDB, IDBKeyRange: { only: x => x } });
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
