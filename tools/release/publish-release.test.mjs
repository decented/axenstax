// The publisher's --dry-run never loads or uses the real release key (the
// 2026-12 security review): it signs with a throwaway key, so a dry-run event
// can never be taken for a release.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { verifyEvent } from 'nostr-tools/pure';
import { RELEASE_PUBKEY_HEX } from './release-helpers.mjs';

const here = fileURLToPath(new URL('.', import.meta.url));

test('--dry-run signs with a throwaway key and never reads the release key file', () => {
	const toml = readFileSync(join(here, '..', '..', 'game', 'engine', 'Cargo.toml'), 'utf8');
	const version = /^version\s*=\s*"([^"]+)"/m.exec(toml)[1];
	const dir = mkdtempSync(join(tmpdir(), 'axe-dry-run-'));
	try {
		const artifact = join(dir, `axenstax-engine_${version}_x86_64.AppImage`);
		writeFileSync(artifact, 'not really an AppImage');
		const out = execFileSync(process.execPath, [join(here, 'publish-release.mjs'), '--artifact', artifact, '--dry-run'], {
			encoding: 'utf8',
			// A key file that does not exist: a dry run that tried to load it fails.
			env: { ...process.env, AXENSTAX_RELEASE_KEY_FILE: join(dir, 'no-such-key.hex') }
		});
		const event = JSON.parse(out.slice(out.indexOf('\n{') + 1));
		assert.notEqual(event.pubkey, RELEASE_PUBKEY_HEX, 'signed with the release key');
		assert.ok(verifyEvent(event), 'still a well-formed signed event');
		const urls = event.tags.filter((t) => t[0] === 'url').map((t) => t[1]);
		assert.ok(urls.length > 0 && urls.every((u) => u.endsWith('.AppImage')), urls.join(', '));
	} finally {
		rmSync(dir, { recursive: true, force: true });
	}
});
