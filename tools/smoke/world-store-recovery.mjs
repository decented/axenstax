// Exercise rollback, retry and duplicate restore reservations in real IndexedDB.
// The byte arrays are storage fixtures, not engine-generated world archives.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { chromium } from 'playwright';

const source = readFileSync(new URL('../sites/game/static/world_store.js', import.meta.url), 'utf8');
const origin = 'http://127.0.0.1:33002';

async function visit(context) {
    const page = await context.newPage();
    await page.goto(origin);
    await page.addScriptTag({ content: source });
    return page;
}

function create(page, name, bytes, title) {
    return page.evaluate(([name, bytes, title]) => window.axenstax_create_world(
        'local', name, new Uint8Array(bytes), JSON.stringify({ display_name: title }),
    ), [name, bytes, title]);
}

function save(page, name, bytes, revision) {
    return page.evaluate(([name, bytes, revision]) => window.axenstax_save_world(
        'local', name, new Uint8Array(bytes), '{}', revision,
    ), [name, bytes, revision]);
}

function read(page, name) {
    return page.evaluate(async name => {
        const record = await window.axenstax_load_world('local', name, true);
        if (!record) return null;
        return { bytes: [...record.blob], revision: record.revision, card: record.card };
    }, name);
}

function list(page) {
    return page.evaluate(() => window.axenstax_list_worlds('local'));
}

// Cancel a real readwrite transaction after the mutation request succeeds.
// The bridge must reject and the database must roll back that mutation.
async function abortAfterRequest(page, operation) {
    await page.evaluate(operation => {
        const prototype = IDBObjectStore.prototype;
        const original = prototype[operation];
        window.mutationSucceeded = false;
        prototype[operation] = function (...args) {
            prototype[operation] = original;
            const request = original.apply(this, args);
            request.addEventListener('success', () => {
                window.mutationSucceeded = true;
                this.transaction.abort();
            });
            return request;
        };
    }, operation);
}

async function verifyAbort(page, pending) {
    await assert.rejects(pending, /AbortError|browser stopped the save/i);
    assert.equal(await page.evaluate(() => window.mutationSucceeded), true);
}

const browser = await chromium.launch({ executablePath: process.env.CHROME_BIN });
try {
    const context = await browser.newContext({ serviceWorkers: 'block' });
    // The disposable origin's entire page is supplied locally. Abort every
    // other request, and never use an installed browser profile.
    await context.route('**/*', route => route.request().url() === origin + '/'
        ? route.fulfill({ contentType: 'text/html', body: '<title>Local world recovery fixture</title>' })
        : route.abort());
    const a = await visit(context);
    const b = await visit(context);
    const original = await save(a, 'mill', [3, 5, 8, 13], null);
    const old = await read(b, 'mill');
    const before = await list(b);

    await abortAfterRequest(a, 'put');
    await verifyAbort(a, save(a, 'mill', [21, 34], original.revision));
    assert.deepEqual(await list(b), before);
    assert.deepEqual(await read(b, 'mill'), old);
    const saved = await save(a, 'mill', [21, 34], original.revision);
    assert.equal(saved.name, 'mill');
    assert.notEqual(saved.revision, original.revision);

    await abortAfterRequest(a, 'add');
    await verifyAbort(a, create(a, 'crossing', [55, 89], 'The crossing'));
    assert.equal(await read(b, 'crossing'), null);
    assert.deepEqual((await list(b)).map(row => row.name), ['mill']);
    assert.equal(await create(a, 'crossing', [55, 89], 'The crossing'), true);

    // Two restores have both chosen the same unused name. Only one can win.
    const copies = [[1, 1, 2, 3, 5], [8, 13, 21, 34]];
    const competing = await Promise.all(copies.map((bytes, i) =>
        create([a, b][i], 'valley', bytes, `Valley ${i + 1}`)));
    assert.equal(competing.filter(Boolean).length, 1);
    const winner = competing.indexOf(true);
    const other = 1 - winner;
    const first = await read(a, 'valley');
    assert.deepEqual(first.bytes, copies[winner]);
    assert.equal(first.card.display_name, `Valley ${winner + 1}`);
    // The importer can reserve a fresh candidate after the collision. An
    // attempted repeat against either existing candidate changes nothing.
    assert.equal(await create([a, b][other], 'valley (imported)', copies[other], `Valley ${other + 1} (imported)`), true);
    const second = await read(b, 'valley (imported)');
    assert.deepEqual(second.bytes, copies[other]);
    assert.notEqual(second.revision, first.revision);
    assert.equal(second.card.display_name, `Valley ${other + 1} (imported)`);
    assert.equal(await create(b, 'valley', [99], 'Replacement'), false);
    assert.equal(await create(a, 'valley (imported)', [99], 'Replacement'), false);
    await a.close();
    await b.close();

    // Reopen after closing both original pages. A restore remains independent
    // of the first world, even when it is the only copy subsequently saved.
    const reopened = await visit(context);
    assert.deepEqual(await read(reopened, 'mill'), {
        bytes: [21, 34], revision: saved.revision, card: old.card,
    });
    assert.deepEqual((await read(reopened, 'crossing')).bytes, [55, 89]);
    assert.deepEqual(await read(reopened, 'valley'), first);
    assert.deepEqual(await read(reopened, 'valley (imported)'), second);
    const advanced = await save(reopened, 'valley (imported)', [144, 233], second.revision);
    assert.equal(advanced.name, 'valley (imported)');
    assert.deepEqual(await read(reopened, 'valley'), first);
    assert.deepEqual(await read(reopened, 'valley (imported)'), {
        bytes: [144, 233], revision: advanced.revision, card: second.card,
    });
    assert.deepEqual((await list(reopened)).map(row => row.name).sort(), [
        'crossing', 'mill', 'valley', 'valley (imported)',
    ]);
    await context.close();
    console.log(`Chromium ${browser.version()} passed rollback after request success, retry, duplicate restore and separate copy reopening.`);
} finally {
    await browser.close();
}
