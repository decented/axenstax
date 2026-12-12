// Drive the actual bridge with a manually completed IndexedDB transaction.
// Commit and abort are separate from a request reporting success.
import { strict as assert } from 'node:assert';
import { webcrypto } from 'node:crypto';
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
                        getKey(key) { tx.wanted = key; return tx.probe = {}; },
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
    runInNewContext(js, { window, indexedDB, crypto: webcrypto, Uint8Array, ArrayBuffer, IDBKeyRange: { only: x => x } });
    return { window, transactions };
}

const write = (fn, byte = 1, base = 'opened') => fn('local', 'valley', new Uint8Array([byte]), '{}', base);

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
    transactions[0].read.result = { name: 'valley', revision: 'opened', meta: { display_name: 'Renamed' } };
    transactions[0].read.onsuccess();
    assert.equal(transactions[0].method, 'put');
    assert.equal(transactions[0].record.meta.display_name, 'Renamed');
    assert.equal(landed, false);
    transactions[0].oncomplete();
    await result;
    assert.equal(landed, true);
});

test('a new world reserves its original name exactly once, then advances only its own revision', async () => {
    const { window, transactions } = openStore();
    let base = null;
    let current;
    for (const action of ['add', 'put', 'put']) {
        const save = write(window.axenstax_save_world, 9, base);
        await setImmediate();
        const tx = transactions.at(-1);
        tx.read.result = current;
        tx.read.onsuccess();
        assert.equal(tx.method, action);
        tx.oncomplete();
        const receipt = await save;
        assert.equal(receipt.name, 'valley');
        assert.notEqual(receipt.revision, base);
        base = receipt.revision;
        current = tx.record;
    }
});

test('a stale tab preserves both visits even after deletion, recreation or another name collision', async () => {
    const { window, transactions } = openStore();
    for (const [base, current] of [
        [null, { revision: 'already-made' }],
        ['opened', undefined],
        ['opened', { revision: 'newer' }],
        [new Uint8Array([1]), { blob: new Uint8Array([2]) }],
    ]) {
        const save = write(window.axenstax_save_world, 9, base);
        await setImmediate();
        const tx = transactions.at(-1);
        tx.read.result = current;
        tx.read.onsuccess();
        assert.equal(tx.method, undefined);
        assert.equal(tx.wanted, 'local:valley (recovered)');
        tx.probe.result = tx.wanted;
        tx.probe.onsuccess();
        assert.equal(tx.wanted, 'local:valley (recovered 2)');
        tx.probe.onsuccess();
        assert.equal(tx.method, 'add');
        assert.equal(tx.record.key, tx.wanted);
        assert.equal(tx.record.blob[0], 9);
        tx.oncomplete();
        const receipt = await save;
        assert.equal(receipt.name, 'valley (recovered 2)');
        assert.equal(receipt.card.display_name, receipt.name);
        assert.equal(receipt.card.cloud_save, false);
    }
});

test('a pre-revision world upgrades only from the same bytes', async () => {
    const { window, transactions } = openStore();
    const save = write(window.axenstax_save_world, 5, new Uint8Array([4, 5]));
    await setImmediate();
    const [tx] = transactions;
    tx.read.result = { name: 'valley', blob: new Uint8Array([4, 5]).buffer };
    tx.read.onsuccess();
    assert.equal(tx.method, 'put');
    tx.oncomplete();
    assert.ok((await save).revision);
});

test('failure to reserve any of sixteen copies changes no record', async () => {
    const { window, transactions } = openStore();
    const save = write(window.axenstax_save_world);
    await setImmediate();
    const [tx] = transactions;
    tx.read.onsuccess();
    for (let n = 0; n < 16; ++n) {
        tx.probe.result = tx.wanted;
        tx.probe.onsuccess();
    }
    assert.equal(tx.method, undefined);
    tx.oncomplete();
    await assert.rejects(save, /copies full/);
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
    const edit = window.axenstax_edit_world('local', 'valley', 'Millrace', 'By the river', 'listed').then(() => { done = true; });
    await setImmediate();
    const [tx] = transactions;
    assert.equal(tx.mode, 'readwrite');
    assert.equal(tx.key, 'local:valley');
    const newer = new Uint8Array([12, 37, 81]);
    tx.read.result = {
        key: tx.key, name: 'valley', revision: 'listed', blob: newer, size: 3, last_saved: 75,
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
    const edit = window.axenstax_edit_world('local', 'valley', 'Millrace', 'By the river', 'listed');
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
            display_name: 'Bankside', description: 'The path',
        });
    }
});

test('abort after the request refuses a read, edit or deletion', async () => {
    const { window, transactions } = openStore();
    for (const operation of ['load', 'edit', 'delete']) {
        const pending = operation === 'edit'
            ? window.axenstax_edit_world('local', 'valley', 'New', '', 'listed')
            : window['axenstax_' + operation + '_world']('local', 'valley', 'listed');
        await setImmediate();
        const tx = transactions.at(-1);
        if (tx.read) {
            tx.read.result = { name: 'valley', revision: 'listed', blob: new Uint8Array([4]) };
            tx.read.onsuccess?.();
        }
        tx.abort('AbortError');
        await assert.rejects(pending, /AbortError/);
    }
});

test('an older card cannot rename or delete a world replaced under the same key', async () => {
    const { window, transactions } = openStore();
    for (const stamp of ['new save', 'new edit']) {
        for (const action of ['edit', 'delete']) {
            const change = action === 'edit'
                ? window.axenstax_edit_world('local', 'valley', 'Bankside', '', 'old card')
                : window.axenstax_delete_world('local', 'valley', 'old card');
            await setImmediate();
            const tx = transactions.at(-1);
            tx.read.result = stamp === 'new save'
                ? { name: 'valley', revision: stamp }
                : { name: 'valley', revision: 'old card', card_revision: stamp };
            tx.read.onsuccess();
            tx.oncomplete();
            assert.equal(tx.method, undefined);
            await assert.rejects(change, /changed/);
        }
    }
});

test('a legacy confirmation checks exact bytes again inside the final write', async () => {
    const { window, transactions } = openStore();
    const original = { name: 'valley', blob: new Uint8Array([8, 5]) };
    const listing = window.axenstax_list_worlds('local');
    await setImmediate();
    const tx = transactions[0];
    tx.cursor.result = { value: original, continue() {} };
    tx.cursor.onsuccess();
    tx.oncomplete();
    const [entry] = await listing;
    assert.equal(entry.size, 2);
    assert.ok(entry.stamp.startsWith('legacy-'));
    for (const changed of [true, false]) {
        const change = window.axenstax_delete_world('local', 'valley', entry.stamp);
        await setImmediate();
        const read = transactions.at(-1);
        read.read.result = original;
        read.oncomplete();
        for (let i = 0; i < 1000 && read === transactions.at(-1); ++i) await setImmediate();
        assert.notEqual(read, transactions.at(-1));
        const write = transactions.at(-1);
        write.read.result = changed ? { ...original, blob: new Uint8Array([4, 2]) } : original;
        write.read.onsuccess();
        write.oncomplete();
        if (changed) {
            await assert.rejects(change, /changed/);
            assert.equal(write.method, undefined);
        } else {
            await change;
            assert.equal(write.method, 'delete');
            assert.equal(write.key, 'local:valley');
        }
    }
});

test('a recovered Trial has an ordinary lobby key', async () => {
    const { window, transactions } = openStore();
    const save = window.axenstax_save_world('local', 'EXP-valley', new Uint8Array([4]), '{}', 'opened');
    await setImmediate();
    const tx = transactions[0];
    tx.read.result = { name: 'EXP-valley', revision: 'other' };
    tx.read.onsuccess();
    tx.probe.onsuccess();
    tx.oncomplete();
    assert.equal((await save).name, 'exp_valley (recovered)');
});
