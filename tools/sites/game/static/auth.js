// Axe'n'Stax — PWA boot (web local-sandbox tier).
//
// Web login was RETIRED 2026-06-27: the web build is a login-free local sandbox
// (a taster). Identity, cloud saves (Stash) and multiplayer live in the native
// download. This module's whole job is now: (1) gate on WebGPU, then (2) boot the
// WASM engine as an anonymous guest. No Signet, no /auth round-trip, no cookie,
// no signer. The engine reads no WASM_PUBKEY, so every world is namespaced
// "local" (see save::wasm_storage_key).
// Spec: docs/superpowers/specs/2026-06-27-web-local-sandbox-design.md
//
// Globals the WASM side registers (during #[wasm_bindgen(start)]):
//   window.__axenstax_start()        — spawns the winit event loop (called below)
// Globals this module publishes (consumed by the engine):
//   window.axenstax_exit_to_lobby()  — engine lobby "Exit" → the marketing home

(function () {
    'use strict';

    const loadingEl = document.getElementById('loading');
    const statusEl = document.getElementById('status');
    const webgpuGate = document.getElementById('webgpu-gate');
    function setStatus(msg) { if (statusEl) statusEl.textContent = msg; }
    function showLoading() { if (loadingEl) loadingEl.classList.remove('hidden'); }

    function escapeHtml(s) {
        return String(s)
            .replace(/&/g, '&amp;')
            .replace(/</g, '&lt;')
            .replace(/>/g, '&gt;')
            .replace(/"/g, '&quot;');
    }
    function reportError(msg) {
        console.error(msg);
        const el = document.getElementById('errors');
        if (el && !el.textContent.includes(msg)) { el.style.display = 'block'; el.innerHTML += escapeHtml(msg) + '<br>'; }
    }

    // Engine lobby "Exit" → leave the game for the marketing home (axenstax.com).
    // Since the restructure, play.axenstax.com/ IS the game, so navigating to '/'
    // would just reload back into the lobby. The real "home" is now the marketing
    // site, injected by app.py as <meta name="marketing-url">.
    // (`wasm_auth::exit_to_lobby` calls this.)
    window.axenstax_exit_to_lobby = function () {
        const m = document.querySelector('meta[name="marketing-url"]');
        location.href = (m && m.content) ? m.content : 'https://axenstax.com';
    };

    function startWhenReady() {
        if (window.axenstax_script_failed) return;
        const dialog = document.getElementById('world-upgrade');
        if (!dialog || !window.__axenstax_start || window.axenstax_store_version !== 2 ||
            !window.axenstax_prepare_worlds || !window.axenstax_plan_store_ready ||
            !window.wasmBindings?.backup_before_upgrade) {
            reportError('The game files do not match. Close game tabs after saving, reconnect and reopen the game.');
            return;
        }
        const result = document.getElementById('upgrade-result');
        const buttons = dialog.querySelectorAll('button');
        let busy = false;

        async function run(action) {
            if (busy) return;
            busy = true;
            buttons.forEach(button => button.disabled = true);
            try {
                if (action === 'backup') {
                    result.textContent = 'Preparing your file…';
                    result.textContent = await window.axenstax_backup_previous();
                } else if (await window.axenstax_prepare_worlds(action === 'update')) {
                    if (dialog.open) dialog.close();
                    window.__axenstax_start();
                    return;
                } else {
                    dialog.showModal();
                    return;
                }
            } catch (error) {
                const message = action === 'backup'
                    ? 'Backup failed. ' + String(error)
                    : 'Cannot open saved worlds. Save and close other game tabs, check browser storage access and try again. Keep this site’s data.';
                if (!dialog.open) {
                    reportError(message + ' Reload to retry.');
                    return;
                }
                result.textContent = message;
            } finally {
                busy = false;
                buttons.forEach(button => button.disabled = false);
            }
            result.focus();
        }

        document.getElementById('upgrade-backup').onclick = () => run('backup');
        document.getElementById('upgrade-accept').onclick = () => run('update');
        document.getElementById('upgrade-later').onclick = () => dialog.close('later');
        dialog.oncancel = event => {
            event.preventDefault();
            if (!busy) dialog.close('later');
        };
        dialog.onclose = () => {
            if (dialog.returnValue === 'later') setStatus('You can close this tab. Reload to review the update.');
        };
        run('check');
    }

    // Trunk publishes its bindings after WASM initialisation. On a slow
    // connection keep waiting for the real event even after the 15 s hint.
    async function bootGuest() {
        setStatus('Loading engine — playing as guest…');
        showLoading();
        if (!window.wasmBindings) {
            const hint = setTimeout(() => setStatus('Still loading. If this continues, save in other tabs, close all game windows and reopen online.'), 15000);
            await new Promise(resolve => window.addEventListener('TrunkApplicationStarted', resolve, { once: true }));
            clearTimeout(hint);
        }
        await window.axenstax_plan_store_ready;
        startWhenReady();
    }

    // WebGPU gate — on success boot the engine; on failure show the FRIENDLY
    // browser-specific #webgpu-gate panel (ported from the retired entrance) so the
    // visitor gets clear "update Chrome / fix drivers / Re-test" guidance instead of
    // a raw red error bar. The probe + copy live in webgpu-check.js (window.AxeWebGpu),
    // loaded just before this file; this module owns the boot decision.
    async function runGate() {
        // Defensive fallback if webgpu-check.js failed to load — fail safe with the
        // old raw probe + red-bar message rather than silently doing nothing.
        if (!window.AxeWebGpu) {
            if (!navigator.gpu) {
                reportError('WebGPU is not available on this browser/device. The game requires Chromium with WebGPU enabled.');
                setStatus('WebGPU not available');
                return;
            }
            try {
                const adapter = await navigator.gpu.requestAdapter();
                if (!adapter) {
                    reportError('No WebGPU adapter found. Your GPU may not be supported.');
                    setStatus('No GPU adapter');
                    return;
                }
                // Defence in depth: mirrors the maxTextureArrayLayers floor in
                // webgpu-check.js (this branch only runs if that script failed to
                // load). Without it a low-layer-budget adapter would sail through
                // this fallback and hit the renderer's block-texture-atlas panic.
                // NOTE: this 640 is one of THREE hardcoded copies of the floor —
                // keep in sync with webgpu-check.js's REQUIRED_TEXTURE_ARRAY_LAYERS,
                // and webgpu-probe.js. The Rust drift-guard
                // (texture_gen::texture_count_stays_under_webgpu_check_floor) names
                // all three and fails if texture_count() grows past 640.
                const layers = adapter.limits && adapter.limits.maxTextureArrayLayers;
                if (typeof layers === 'number' && layers < 640) {
                    reportError('Your graphics device only exposes ' + layers + ' texture array layers (need 640+). Try updating your GPU drivers.');
                    setStatus('GPU texture-layer limit too low');
                    return;
                }
            } catch (e) {
                reportError('GPU adapter error: ' + (e && e.message ? e.message : e));
                return;
            }
            if (webgpuGate) webgpuGate.hidden = true;
            showLoading();
            bootGuest();
            return;
        }

        const result = await window.AxeWebGpu.probe();
        if (result.ok) {
            if (webgpuGate) webgpuGate.hidden = true;
            showLoading();
            bootGuest();
            return;
        }
        // Blocked: hide the loader, reveal the friendly gate with per-browser copy.
        // Deliberately NOT reportError here — the raw red #errors bar is the unfriendly
        // path we're replacing.
        if (loadingEl) loadingEl.classList.add('hidden');
        if (webgpuGate) webgpuGate.hidden = false;
        window.AxeWebGpu.showBlockFor(document.getElementById('webgpu-block'), result.hasGpuApi, result.reason);
    }

    // Re-test button: re-probe in place so a user can flip a flag / update their
    // browser and validate without hunting for a refresh.
    const retestBtn = document.getElementById('webgpu-retest');
    if (retestBtn) {
        retestBtn.addEventListener('click', function () {
            retestBtn.disabled = true;
            const original = retestBtn.textContent;
            retestBtn.textContent = 'Testing…';
            Promise.resolve(runGate()).finally(function () {
                retestBtn.disabled = false;
                retestBtn.textContent = original;
            });
        });
    }

    runGate();
})();
