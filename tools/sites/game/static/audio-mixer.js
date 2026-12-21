// AudioContext and gesture handling belong to the engine. Keep one graph for
// the optional pack, with levels that also affect voices already under way.
(() => {
    'use strict';
    const music = new Set(['lobby', 'woodland', 'trials', 'cave_music']);
    const menu = new Set(['ui', 'confirm', 'lobby']);
    const wildlife = new Set(['bird1', 'bird2', 'cow', 'pig', 'sheep', 'chicken', 'wolf', 'cat']);
    const isWildlife = name => wildlife.has(name) || name.startsWith('creature_');
    const clamp = n => Number.isFinite(n) ? Math.max(0, Math.min(1, n)) : 0;
    const pcmBytes = b => b.length * b.numberOfChannels * 4;
    const buffers = new Map();
    const pending = new Set();
    const voices = new Set();
    const beds = new Map();
    const finished = new Set();
    let warmList, warmTimer, reflections;
    let ctx, buses, paused = false, quality = 0, used = 0;
    let pack = new window.AxenstaxAudioPack(0);

    function release(voice) {
        if (!voices.delete(voice)) return;
        voice.source.onended = null;
        voice.source.disconnect();
        voice.gain.disconnect();
        voice.pan?.disconnect();
        if (beds.get(voice.name) === voice) {
            beds.delete(voice.name);
            if (!voice.source.loop) finished.add(voice.name);
        }
    }

    function stop(voice) {
        beds.delete(voice.name);
        release(voice);
        voice.source.stop();
    }

    // Two damped early reflections, with no feedback. Disconnect both ends
    // on mute or focus loss so no stored delay can escape on resuming.
    function cave(level) {
        if (!level || !audible('effects') || !audible('ambience')) {
            if (reflections) {
                buses.effects.disconnect(reflections.filter);
                reflections.filter.disconnect();
                reflections.wet.disconnect();
                reflections = null;
            }
            return;
        }
        if (!reflections) {
            const filter = ctx.createBiquadFilter();
            filter.type = 'lowpass';
            filter.frequency.value = 2500;
            filter.Q.value = -3;
            buses.effects.connect(filter);
            const wet = ctx.createGain();
            wet.gain.value = 0;
            wet.connect(buses.master);
            for (const [time, weight] of [[0.053, 0.64], [0.091, 0.36]]) {
                const delay = ctx.createDelay(0.1);
                delay.delayTime.value = time;
                const tap = ctx.createGain();
                tap.gain.value = weight;
                filter.connect(delay).connect(tap).connect(wet);
            }
            reflections = { filter, wet };
        }
        if (reflections.level !== level) {
            reflections.wet.gain.setTargetAtTime(level * 0.13, ctx.currentTime, 0.06);
            reflections.level = level;
        }
    }

    function silence() {
        clearTimeout(warmTimer);
        warmTimer = undefined;
        cave(0);
        for (const voice of voices) stop(voice);
    }

    document.addEventListener('visibilitychange', () => {
        if (document.hidden) silence();
    });
    window.addEventListener('pagehide', silence);

    window.axenstax_audio_attach = context => {
        if (context === ctx) return;
        silence();
        ctx = context;
        buses = { master: ctx.createGain() };
        // Tame coincident peaks without reducing quiet layers or giving
        // every voice its own processor. Synthesis has a separate output.
        const compressor = ctx.createDynamicsCompressor();
        compressor.threshold.value = -5;
        compressor.knee.value = 4;
        compressor.ratio.value = 16;
        compressor.attack.value = 0.003;
        compressor.release.value = 0.16;
        // Allow for the compressor's automatic make-up gain and leave
        // headroom for procedural sources sharing the destination.
        const trim = ctx.createGain();
        trim.gain.value = 0.78;
        buses.master.connect(compressor).connect(trim).connect(ctx.destination);
        for (const group of ['music', 'ambience', 'effects']) {
            buses[group] = ctx.createGain();
            buses[group].connect(buses.master);
        }
        ctx.addEventListener('statechange', () => {
            if (ctx === context && ctx.state !== 'running') silence();
        });
    };

    window.axenstax_audio_configure = (next, master, music, effects, ambience) => {
        if (quality !== next) {
            silence();
            pack.dispose();
            buffers.clear();
            warmList = undefined;
            finished.clear();
            used = 0;
            quality = next;
            pack = new window.AxenstaxAudioPack(quality);
        }
        if (!buses) return;
        for (const [group, value] of Object.entries({ master, music, effects, ambience })) {
            const target = clamp(value);
            if (buses[group].gain.value === target) continue;
            buses[group].gain.value = target;
            if (!target) {
                if (group !== 'music') cave(0);
                for (const voice of voices) {
                    if (group === 'master' || voice.group === group) stop(voice);
                }
            }
        }
    };

    // LRU in actual decoded bytes (including stereo and device resampling).
    // A playing or fading voice pins its buffer. Two concurrent decodes at
    // most; excess requests remain procedural without a playback queue.
    function retain(name, buffer) {
        const limit = quality * 64 * 1024 * 1024;
        const bytes = pcmBytes(buffer);
        if (!bytes || bytes > limit) return false;
        if (used + bytes > limit) {
            const active = new Set([...voices].map(v => pack.files.get(v.name).id));
            for (const [key, sample] of buffers) {
                if (active.has(key)) continue;
                used -= pcmBytes(sample);
                buffers.delete(key);
                if (used + bytes <= limit) break;
            }
        }
        if (used + bytes > limit) return false;
        buffers.set(name, buffer);
        used += bytes;
        return true;
    }

    function sample(cue) {
        const name = pack.files?.get(cue)?.id;
        if (!name) return;
        const buffer = buffers.get(name);
        if (buffer) {
            buffers.delete(name);
            buffers.set(name, buffer);
            return buffer;
        }
        if (pending.size >= 2 || pending.has(name) || pack.failed.get(name) > performance.now()) return;
        const owner = pack;
        pending.add(name);
        owner.decode(ctx, name).then(buffer => {
            if (owner === pack && !retain(name, buffer)) owner.failed.set(name, performance.now() + 5000);
        }).catch(error => {
            // Avoid a per-frame request storm when offline or the codec is missing.
            if (owner !== pack) return;
            const unsupported = error.name === 'EncodingError' || error.name === 'NotSupportedError';
            owner.failed.set(name, unsupported ? Infinity : performance.now() + 60000);
            if (!owner.job) owner.status = unsupported
                ? 'Cannot decode audio · using synthesised sound'
                : 'Some audio unavailable · retry when online';
        }).finally(() => {
            pending.delete(name);
            if (warmList?.length) scheduleWarm();
        });
    }

    // Give rare one-shots a chance to be ready on their first occurrence.
    // Start only on entering play. Leave capacity for foreground requests and
    // avoid competing with explicit downloads, hidden tabs or data saving.
    function warmEffects(name) {
        if (menu.has(name) || !pack.files || !audible('effects') || navigator.connection?.saveData) return;
        if (!warmList) {
            warmList = [];
            let budget = 640000;
            for (const [key, file] of pack.files) {
                if (key !== file.id || music.has(key) || file.bytes > 48000 || file.bytes > budget) continue;
                warmList.push(key);
                budget -= file.bytes;
            }
        }
        if (warmList.length) scheduleWarm();
    }

    function scheduleWarm() {
        if (warmTimer || pending.size || pack.job || !audible('effects')) return;
        warmTimer = setTimeout(() => {
            warmTimer = undefined;
            if (pending.size || pack.job || !audible('effects') || navigator.connection?.saveData) return;
            while (warmList.length) {
                const name = warmList.shift();
                if (buffers.has(name) || (isWildlife(name) && !audible('ambience'))) continue;
                sample(name);
                if (pending.size) break;
            }
        }, 50);
    }

    function audible(group) {
        return quality && !paused && !document.hidden && ctx?.state === 'running' &&
            buses.master.gain.value > 0 && buses[group].gain.value > 0;
    }

    function start(name, group, buffer, level, loop, pan, rate) {
        const source = ctx.createBufferSource();
        const gain = ctx.createGain();
        source.buffer = buffer;
        source.loop = loop;
        source.playbackRate.value = rate;
        gain.gain.value = level;
        source.connect(gain);
        if (pan) {
            gain.connect(pan);
            pan.connect(buses[group]);
        } else {
            gain.connect(buses[group]);
        }
        const voice = { name, group, source, gain, pan, level };
        source.onended = () => release(voice);
        source.start();
        voices.add(voice);
        return voice;
    }

    window.axenstax_audio_play = (name, gain, pan, rate) => {
        const group = isWildlife(name) ? 'ambience' : 'effects';
        const level = clamp(gain);
        if (!level || !audible(group)) return false;
        const buffer = sample(name);
        warmEffects(name);
        if (!buffer) return false;
        const shots = [...voices].filter(v => v.pan);
        if (shots.length >= 24) stop(shots[0]);
        const panner = ctx.createStereoPanner();
        panner.pan.value = Number.isFinite(pan) ? Math.max(-1, Math.min(1, pan)) : 0;
        const pitch = Number.isFinite(rate) ? Math.max(0.5, Math.min(2, rate)) : 1;
        start(name, group, buffer, level, false, panner, pitch);
        return true;
    };

    window.axenstax_audio_bed = (name, gain) => {
        const score = music.has(name);
        const group = score ? 'music' : 'ambience';
        const target = clamp(gain);
        if (name === 'cave') cave(target);
        let voice = beds.get(name);
        if (!target) {
            finished.delete(name);
            if (voice) {
                beds.delete(name);
                const fade = score ? 1.8 : 0.45;
                voice.gain.gain.setTargetAtTime(0, ctx.currentTime, fade / 7);
                voice.source.stop(ctx.currentTime + fade);
            }
            return buffers.has(pack.files?.get(name)?.id);
        }
        if (!audible(group)) return false;
        warmEffects(name);
        if (finished.has(name)) return true;
        if (!voice) {
            const buffer = sample(name);
            if (!buffer || [...voices].filter(v => !v.pan).length >= 10) return false;
            voice = start(name, group, buffer, 0, !score || name === 'lobby', null, 1);
            beds.set(name, voice);
        }
        if (voice.level !== target) {
            voice.gain.gain.setTargetAtTime(target, ctx.currentTime, score ? 0.35 : 0.07);
            voice.level = target;
        }
        return true;
    };

    window.axenstax_audio_suspend = value => {
        paused = value;
        if (paused) silence();
    };
    window.axenstax_audio_offline_status = () => pack.status;
    window.axenstax_audio_offline_action = action => pack.action(action);
})();
