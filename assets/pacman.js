(() => {
    const TILE = 24;
    const COLS = 27;
    const BASE_MAZE = [
        [1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1],
        [1,3,0,0,0,0,0,0,1,0,0,0,0,0,0,0,0,0,1,0,0,0,0,0,0,3,1],
        [1,0,1,1,1,0,1,0,1,0,1,1,1,1,1,1,1,0,1,0,1,0,1,1,1,0,1],
        [1,0,0,0,0,0,1,0,0,0,0,0,0,1,0,0,0,0,0,0,1,0,0,0,0,0,1],
        [1,0,1,1,1,0,1,1,1,0,1,1,0,1,0,1,1,0,1,1,1,0,1,1,1,0,1],
        [1,0,0,0,1,0,0,0,0,0,2,2,2,2,2,2,2,0,0,0,0,0,1,0,0,0,1],
        [1,1,1,0,1,0,1,0,1,0,1,1,1,5,1,1,1,0,1,0,1,0,1,0,1,1,1],
        [2,2,2,0,0,0,1,0,1,0,1,4,4,4,4,4,1,0,1,0,1,0,0,0,2,2,2],
        [1,1,1,0,1,0,1,0,1,0,1,4,4,4,4,4,1,0,1,0,1,0,1,0,1,1,1],
        [1,0,0,0,1,0,0,0,0,0,1,1,1,1,1,1,1,0,0,0,0,0,1,0,0,0,1],
        [1,0,1,1,1,0,1,1,1,0,2,2,2,2,2,2,2,0,1,1,1,0,1,1,1,0,1],
        [1,0,0,0,0,0,0,0,1,0,1,1,1,1,1,1,1,0,1,0,0,0,0,0,0,0,1],
        [1,0,1,1,1,0,1,0,1,0,0,0,0,2,0,0,0,0,1,0,1,0,1,1,1,0,1],
        [1,0,1,0,0,0,1,0,0,0,1,1,0,1,0,1,1,0,0,0,1,0,0,0,1,0,1],
        [1,0,1,0,1,1,1,0,1,0,0,0,0,1,0,0,0,0,1,0,1,1,1,0,1,0,1],
        [1,3,0,0,0,0,0,0,0,0,1,1,0,0,0,1,1,0,0,0,0,0,0,0,0,3,1],
        [1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1],
    ];
    const MAZE_ROWS = BASE_MAZE.length;
    const LOGICAL_W = COLS * TILE;
    const LOGICAL_H = MAZE_ROWS * TILE;

    const DIRS = {
        LEFT:  { x: -1, y: 0, angle: Math.PI },
        RIGHT: { x: 1,  y: 0, angle: 0 },
        UP:    { x: 0,  y: -1, angle: -Math.PI / 2 },
        DOWN:  { x: 0,  y: 1, angle: Math.PI / 2 },
        NONE:  { x: 0,  y: 0, angle: 0 },
    };
    const ALL_DIRS = [DIRS.UP, DIRS.LEFT, DIRS.DOWN, DIRS.RIGHT];

    // Level Themes: 5 distinct animated ASCII + PCB circuit worlds
    const LEVEL_THEMES = [
        {
            name: 'NEON CIRCUIT',
            fx: 'circuit',
            wall: '#38bdf8',
            wallGlow: 'rgba(56, 189, 248, 0.28)',
            inner: '#0c2a5e',
            innerLine: 'rgba(56, 189, 248, 0.42)',
            fill: 'rgba(5, 16, 44, 0.74)',
            trace: 'rgba(56, 189, 248, 0.52)',
            traceAlt: 'rgba(255, 215, 0, 0.46)',
            pulse: '#7dd3fc',
            pulseAlt: '#ffd700',
            dot: '#fde68a',
            dotGlow: 'rgba(255, 215, 0, 0.28)',
            bg1: '#020714',
            bg2: '#071636',
            grid: 'rgba(56, 189, 248, 0.08)',
            ascii: '#38bdf8',
            asciiAlt: '#fbbf24',
            gate: '#38bdf8',
        },
        {
            name: 'CYBER SYNTHWAVE',
            fx: 'synth',
            wall: '#f472b6',
            wallGlow: 'rgba(244, 114, 182, 0.28)',
            inner: '#4a0b52',
            innerLine: 'rgba(34, 211, 238, 0.48)',
            fill: 'rgba(26, 5, 48, 0.76)',
            trace: 'rgba(34, 211, 238, 0.50)',
            traceAlt: 'rgba(244, 114, 182, 0.50)',
            pulse: '#67e8f9',
            pulseAlt: '#f472b6',
            dot: '#67e8f9',
            dotGlow: 'rgba(34, 211, 238, 0.30)',
            bg1: '#0b021a',
            bg2: '#23063d',
            grid: 'rgba(244, 114, 182, 0.09)',
            ascii: '#f472b6',
            asciiAlt: '#22d3ee',
            gate: '#22d3ee',
        },
        {
            name: 'EMERALD MATRIX',
            fx: 'matrix',
            wall: '#34d399',
            wallGlow: 'rgba(52, 211, 153, 0.26)',
            inner: '#054433',
            innerLine: 'rgba(163, 230, 53, 0.42)',
            fill: 'rgba(2, 26, 19, 0.78)',
            trace: 'rgba(52, 211, 153, 0.52)',
            traceAlt: 'rgba(163, 230, 53, 0.45)',
            pulse: '#a7f3d0',
            pulseAlt: '#bef264',
            dot: '#bbf7d0',
            dotGlow: 'rgba(52, 211, 153, 0.28)',
            bg1: '#010a06',
            bg2: '#042116',
            grid: 'rgba(52, 211, 153, 0.08)',
            ascii: '#34d399',
            asciiAlt: '#bef264',
            gate: '#a3e635',
        },
        {
            name: 'SOLAR FORGE',
            fx: 'forge',
            wall: '#fb923c',
            wallGlow: 'rgba(251, 146, 60, 0.28)',
            inner: '#69220a',
            innerLine: 'rgba(253, 224, 71, 0.42)',
            fill: 'rgba(38, 11, 4, 0.78)',
            trace: 'rgba(251, 146, 60, 0.52)',
            traceAlt: 'rgba(253, 224, 71, 0.45)',
            pulse: '#fed7aa',
            pulseAlt: '#fde047',
            dot: '#fef08a',
            dotGlow: 'rgba(251, 146, 60, 0.30)',
            bg1: '#120402',
            bg2: '#2e0c03',
            grid: 'rgba(251, 146, 60, 0.09)',
            ascii: '#fb923c',
            asciiAlt: '#fde047',
            gate: '#fbbf24',
        },
        {
            name: 'FROSTBITE CORE',
            fx: 'frost',
            wall: '#bae6fd',
            wallGlow: 'rgba(186, 230, 253, 0.32)',
            inner: '#163b5c',
            innerLine: 'rgba(255, 255, 255, 0.52)',
            fill: 'rgba(6, 24, 44, 0.72)',
            trace: 'rgba(186, 230, 253, 0.54)',
            traceAlt: 'rgba(165, 180, 252, 0.52)',
            pulse: '#ffffff',
            pulseAlt: '#a5b4fc',
            dot: '#f0f9ff',
            dotGlow: 'rgba(186, 230, 253, 0.36)',
            bg1: '#030918',
            bg2: '#0b2242',
            grid: 'rgba(186, 230, 253, 0.09)',
            ascii: '#bae6fd',
            asciiAlt: '#c7d2fe',
            gate: '#e0f2fe',
        },
    ];
    function getTheme() {
        return LEVEL_THEMES[(level - 1) % LEVEL_THEMES.length];
    }

    // Deterministic pseudo-random helper for crisp procedural PCB & ASCII textures
    function hash2d(x, y, seed = 1) {
        const n = Math.sin(x * 127.1 + y * 311.7 + seed * 74.7) * 43758.5453123;
        return n - Math.floor(n);
    }

    // Ambient backdrop particles / rain columns / constellation nodes
    const matrixCols = Array.from({ length: COLS * 2 }, (_, i) => ({
        x: i * (TILE / 2) + 6,
        y: ((i * 59) % LOGICAL_H),
        speed: 0.75 + (i % 5) * 0.28,
        len: 5 + (i % 6),
        seed: i * 17 + 3,
    }));
    const emberMotes = Array.from({ length: 56 }, (_, i) => ({
        x: (i * 97) % LOGICAL_W,
        y: (i * 53) % LOGICAL_H,
        s: 0.9 + (i % 3) * 0.45,
        v: 0.35 + (i % 5) * 0.18,
        phase: i * 0.7,
    }));
    const constellationNodes = Array.from({ length: 24 }, (_, i) => ({
        bx: ((i * 139 + 29) % (LOGICAL_W - 24)) + 12,
        by: ((i * 89 + 19) % (LOGICAL_H - 24)) + 12,
        phase: i * 0.63,
        amp: 4 + (i % 4) * 2.5,
    }));

    // Offscreen 2x static PCB wall & floor cache (rebuilt only when level theme changes)
    const CACHE_SCALE = 2;
    let wallCacheCanvas = null;
    let wallCacheThemeIdx = -1;
    let circuitPulses = [];
    let wallViaDots = [];

    // Authentic 1980 Arcade Pac-Man Audio Engine (Web Audio API + real WAV assets)
    const SFX_FILES = [
        'credit', 'start', 'eat_dot_0', 'eat_dot_1', 'eat_fruit', 'eat_ghost',
        'death_0', 'death_1', 'extend', 'intermission',
        'siren0', 'siren0_firstloop', 'siren1', 'siren1_firstloop',
        'siren2', 'siren2_firstloop', 'siren3', 'siren3_firstloop',
        'siren4', 'siren4_firstloop', 'fright', 'fright_firstloop',
        'eyes', 'eyes_firstloop',
    ];

    const MIXER_STORAGE_KEY = 'pacbrowse_pacman_mixer';
    const DEFAULT_MIXER = {
        muted: false,
        master: 0.85,
        sfx: 0.90,
        sirens: 0.65,
        jingles: 0.85,
        chMuted: { sfx: false, sirens: false, jingles: false },
    };

    function loadMixerSettings() {
        try {
            const raw = localStorage.getItem(MIXER_STORAGE_KEY);
            if (!raw) return { ...DEFAULT_MIXER, chMuted: { ...DEFAULT_MIXER.chMuted } };
            const p = JSON.parse(raw);
            const clamp01 = (v, fb) => (typeof v === 'number' && isFinite(v)) ? Math.max(0, Math.min(1, v)) : fb;
            return {
                muted: !!p.muted,
                master: clamp01(p.master, DEFAULT_MIXER.master),
                sfx: clamp01(p.sfx, DEFAULT_MIXER.sfx),
                sirens: clamp01(p.sirens, DEFAULT_MIXER.sirens),
                jingles: clamp01(p.jingles, DEFAULT_MIXER.jingles),
                chMuted: {
                    sfx: !!(p.chMuted && p.chMuted.sfx),
                    sirens: !!(p.chMuted && p.chMuted.sirens),
                    jingles: !!(p.chMuted && p.chMuted.jingles),
                },
            };
        } catch (_) {
            return { ...DEFAULT_MIXER, chMuted: { ...DEFAULT_MIXER.chMuted } };
        }
    }

    const sfxIpcWaiters = Object.create(null);
    window.__onPacSfxData = (name, b64) => {
        const waiters = sfxIpcWaiters[name];
        if (!waiters) return;
        delete sfxIpcWaiters[name];
        let ab = null;
        if (typeof b64 === 'string' && b64.length > 0) {
            try {
                const bin = atob(b64);
                const bytes = new Uint8Array(bin.length);
                for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
                ab = bytes.buffer;
            } catch (_) {
                ab = null;
            }
        }
        waiters.forEach(fn => fn(ab));
    };

    function fetchSfxBytesViaIpc(name) {
        if (!window.ipc || typeof window.ipc.postMessage !== 'function') {
            return Promise.reject(new Error('no_ipc'));
        }
        return new Promise((resolve, reject) => {
            if (!sfxIpcWaiters[name]) {
                sfxIpcWaiters[name] = [];
                try {
                    window.ipc.postMessage(JSON.stringify({ type: 'load_sfx', name }));
                } catch (err) {
                    delete sfxIpcWaiters[name];
                    reject(err);
                    return;
                }
            }
            const timer = setTimeout(() => {
                const arr = sfxIpcWaiters[name];
                if (arr) {
                    const idx = arr.indexOf(done);
                    if (idx >= 0) arr.splice(idx, 1);
                    if (arr.length === 0) delete sfxIpcWaiters[name];
                }
                reject(new Error('ipc_sfx_timeout'));
            }, 4000);
            function done(ab) {
                clearTimeout(timer);
                if (ab) resolve(ab);
                else reject(new Error('empty_sfx'));
            }
            sfxIpcWaiters[name].push(done);
        });
    }

    function fetchSfxBytesViaXhr(name) {
        return new Promise((resolve, reject) => {
            try {
                const xhr = new XMLHttpRequest();
                xhr.open('GET', `/sfx/${name}.wav`, true);
                xhr.responseType = 'arraybuffer';
                xhr.onload = () => {
                    if (xhr.status >= 200 && xhr.status < 300 && xhr.response) resolve(xhr.response);
                    else reject(new Error('XHR ' + xhr.status));
                };
                xhr.onerror = () => reject(new Error('XHR error'));
                xhr.send();
            } catch (e) {
                reject(e);
            }
        });
    }

    function decodeWavPcmFallback(ctx, arrayBuffer) {
        if (!ctx || !arrayBuffer || arrayBuffer.byteLength < 44) return null;
        const dv = new DataView(arrayBuffer);
        if (dv.getUint32(0, false) !== 0x52494646 || dv.getUint32(8, false) !== 0x57415645) {
            return null;
        }
        let channels = 1, sampleRate = 22050, bitsPerSample = 16;
        let dataOffset = -1, dataSize = 0;
        let pos = 12;
        while (pos + 8 <= dv.byteLength) {
            const id = dv.getUint32(pos, false);
            const sz = dv.getUint32(pos + 4, true);
            const body = pos + 8;
            if (id === 0x666d7420 && body + 16 <= dv.byteLength) {
                channels = Math.max(1, dv.getUint16(body + 2, true));
                sampleRate = Math.max(8000, dv.getUint32(body + 4, true));
                bitsPerSample = dv.getUint16(body + 14, true);
            } else if (id === 0x64617461) {
                dataOffset = body;
                dataSize = Math.min(sz, dv.byteLength - body);
                break;
            }
            pos = body + sz + (sz & 1);
        }
        if (dataOffset < 0 || dataSize <= 0) return null;
        const bytesPerSample = Math.max(1, Math.floor(bitsPerSample / 8));
        const totalFrames = Math.floor(dataSize / (bytesPerSample * channels));
        if (totalFrames <= 0) return null;
        const audioBuf = ctx.createBuffer(channels, totalFrames, sampleRate);
        for (let ch = 0; ch < channels; ch++) {
            const out = audioBuf.getChannelData(ch);
            for (let i = 0; i < totalFrames; i++) {
                const off = dataOffset + (i * channels + ch) * bytesPerSample;
                if (bitsPerSample === 16) {
                    out[i] = dv.getInt16(off, true) / 32768;
                } else if (bitsPerSample === 8) {
                    out[i] = (dv.getUint8(off) - 128) / 128;
                } else {
                    out[i] = 0;
                }
            }
        }
        return audioBuf;
    }

    function loadSfxArrayBuffer(name) {
        const isHttp = window.location.protocol === 'http:' || window.location.protocol === 'https:';
        if (!isHttp && window.ipc && typeof window.ipc.postMessage === 'function') {
            return fetchSfxBytesViaIpc(name).catch(() => fetchSfxBytesViaXhr(name));
        }
        return fetch(`/sfx/${name}.wav`)
            .then(r => {
                if (!r.ok) throw new Error('HTTP ' + r.status);
                return r.arrayBuffer();
            })
            .catch(() => fetchSfxBytesViaXhr(name))
            .catch(() => fetchSfxBytesViaIpc(name));
    }

    class ArcadeAudio {
        constructor() {
            this.ctx = null;
            this.buses = null;
            this.mixer = loadMixerSettings();
            this.muted = this.mixer.muted;
            this.chompFlip = false;
            this.buffers = Object.create(null);
            this.loading = Object.create(null);
            this.preloaded = false;
            this.loopKey = null;
            this.loopNodes = [];
            this.jingleNodes = [];
            this.loopUnlockTime = 0;
        }
        saveMixer() {
            this.mixer.muted = this.muted;
            try { localStorage.setItem(MIXER_STORAGE_KEY, JSON.stringify(this.mixer)); } catch (_) {}
        }
        ensureBuses() {
            if (!this.ctx || this.buses) return;
            const master = this.ctx.createGain();
            const sfx = this.ctx.createGain();
            const sirens = this.ctx.createGain();
            const jingles = this.ctx.createGain();
            sfx.connect(master);
            sirens.connect(master);
            jingles.connect(master);
            master.connect(this.ctx.destination);
            this.buses = { master, sfx, sirens, jingles };
            this.applyMixerGains();
        }
        applyMixerGains() {
            if (!this.ctx || !this.buses) return;
            const now = this.ctx.currentTime;
            const m = this.muted ? 0 : this.mixer.master;
            this.buses.master.gain.setTargetAtTime(m, now, 0.012);
            ['sfx', 'sirens', 'jingles'].forEach(ch => {
                const v = this.mixer.chMuted[ch] ? 0 : this.mixer[ch];
                this.buses[ch].gain.setTargetAtTime(v, now, 0.012);
            });
        }
        getBus(channel = 'sfx') {
            this.ensureBuses();
            if (!this.buses) return this.ctx ? this.ctx.destination : null;
            return this.buses[channel] || this.buses.master;
        }
        ensure(create = true) {
            if (this.muted) return null;
            if (!this.ctx && create) {
                const AC = window.AudioContext || window.webkitAudioContext;
                if (AC) this.ctx = new AC();
            }
            if (this.ctx) {
                this.ensureBuses();
                if (this.ctx.state === 'suspended') {
                    this.ctx.resume().catch(() => {});
                }
            }
            return this.ctx;
        }
        loadBuffer(name) {
            if (this.buffers[name]) return Promise.resolve(this.buffers[name]);
            if (this.loading[name]) return this.loading[name];
            const ctx = this.ensure(true);
            if (!ctx) return Promise.resolve(null);
            const p = loadSfxArrayBuffer(name)
                .then(ab => ctx.decodeAudioData(ab.slice(0)).catch(() => decodeWavPcmFallback(ctx, ab)))
                .then(decoded => {
                    if (!decoded) throw new Error('decode_failed');
                    this.buffers[name] = decoded;
                    delete this.loading[name];
                    return decoded;
                })
                .catch(() => {
                    delete this.loading[name];
                    return null;
                });
            this.loading[name] = p;
            return p;
        }
        preload() {
            if (this.preloaded || this.muted) return;
            if (hasLanding && window.__pacbrowseWorkMode) return;
            this.preloaded = true;
            SFX_FILES.forEach(name => { this.loadBuffer(name); });
        }
        playBuffer(buf, gainVal = 0.72, delay = 0, trackJingle = false, channel = 'sfx') {
            const ctx = this.ensure(true);
            if (!ctx || !buf || this.muted) return null;
            const startPlay = () => {
                if (this.muted) return;
                const when = ctx.currentTime + Math.max(0, delay);
                const src = ctx.createBufferSource();
                src.buffer = buf;
                const gain = ctx.createGain();
                gain.gain.setValueAtTime(gainVal, when);
                src.connect(gain);
                gain.connect(this.getBus(channel));
                src.start(when);
                if (trackJingle) {
                    this.jingleNodes.push(src);
                    src.onended = () => {
                        const i = this.jingleNodes.indexOf(src);
                        if (i >= 0) this.jingleNodes.splice(i, 1);
                    };
                }
            };
            if (ctx.state === 'suspended') {
                ctx.resume().then(startPlay).catch(() => {});
            } else {
                startPlay();
            }
            return buf.duration;
        }
        playSfx(name, { gain = 0.72, delay = 0, trackJingle = false, waitDecode = false, channel = 'sfx' } = {}) {
            const ctx = this.ensure(true);
            if (!ctx || this.muted) return;
            const cached = this.buffers[name];
            if (cached) {
                this.playBuffer(cached, gain, delay, trackJingle, channel);
            } else if (waitDecode) {
                this.loadBuffer(name).then(buf => {
                    if (buf && !this.muted) this.playBuffer(buf, gain, delay, trackJingle, channel);
                });
            } else {
                this.loadBuffer(name);
            }
        }
        stopLoop() {
            this.loopKey = null;
            while (this.loopNodes.length) {
                const node = this.loopNodes.pop();
                try { node.stop(); } catch (_) {}
                try { node.disconnect(); } catch (_) {}
            }
        }
        stopJingles() {
            while (this.jingleNodes.length) {
                const node = this.jingleNodes.pop();
                try { node.stop(); } catch (_) {}
                try { node.disconnect(); } catch (_) {}
            }
        }
        stopAll() {
            this.stopLoop();
            this.stopJingles();
            this.loopUnlockTime = 0;
        }
        updateLoop(desiredKey) {
            if (!desiredKey || this.muted || document.hidden) {
                if (this.loopKey !== null) this.stopLoop();
                return;
            }
            const ctx = this.ensure(false);
            if (!ctx || ctx.state === 'suspended') return;
            if (ctx.currentTime < this.loopUnlockTime) {
                if (this.loopKey !== null) this.stopLoop();
                return;
            }
            if (this.loopKey === desiredKey) return;

            this.stopLoop();
            const firstKey = `${desiredKey}_firstloop`;
            const firstBuf = this.buffers[firstKey];
            const mainBuf = this.buffers[desiredKey];
            if (!mainBuf) {
                this.loadBuffer(firstKey);
                this.loadBuffer(desiredKey);
                return;
            }

            this.loopKey = desiredKey;
            const gainVal = desiredKey === 'fright' || desiredKey === 'eyes' ? 0.65 : 0.72;
            const bus = this.getBus('sirens');
            const t0 = ctx.currentTime;
            if (firstBuf) {
                const s1 = ctx.createBufferSource();
                s1.buffer = firstBuf;
                const g1 = ctx.createGain();
                g1.gain.setValueAtTime(gainVal, t0);
                s1.connect(g1);
                g1.connect(bus);
                s1.start(t0);
                s1.stop(t0 + firstBuf.duration);
                this.loopNodes.push(s1);

                const s2 = ctx.createBufferSource();
                s2.buffer = mainBuf;
                s2.loop = true;
                const g2 = ctx.createGain();
                g2.gain.setValueAtTime(gainVal, t0 + firstBuf.duration);
                s2.connect(g2);
                g2.connect(bus);
                s2.start(t0 + firstBuf.duration);
                this.loopNodes.push(s2);
            } else {
                this.loadBuffer(firstKey);
                const s2 = ctx.createBufferSource();
                s2.buffer = mainBuf;
                s2.loop = true;
                const g2 = ctx.createGain();
                g2.gain.setValueAtTime(gainVal, t0);
                s2.connect(g2);
                g2.connect(bus);
                s2.start(t0);
                this.loopNodes.push(s2);
            }
        }
        credit() {
            this.preload();
            this.playSfx('credit', { gain: 0.72, waitDecode: true, channel: 'sfx' });
        }
        chomp() {
            this.chompFlip = !this.chompFlip;
            this.playSfx(this.chompFlip ? 'eat_dot_0' : 'eat_dot_1', { gain: 0.72, channel: 'sfx' });
        }
        power() {
            this.loadBuffer('fright_firstloop');
            this.loadBuffer('fright');
        }
        eatGhost() {
            this.playSfx('eat_ghost', { gain: 0.80, waitDecode: true, channel: 'sfx' });
        }
        fruit() {
            this.playSfx('eat_fruit', { gain: 0.80, waitDecode: true, channel: 'sfx' });
        }
        extend() {
            this.playSfx('extend', { gain: 0.78, waitDecode: true, channel: 'jingles' });
        }
        intermission() {
            this.stopLoop();
            this.stopJingles();
            this.preload();
            const ctx = this.ensure(true);
            if (!ctx || this.muted) return;
            this.loadBuffer('intermission').then(buf => {
                if (!buf || this.muted) return;
                this.loopUnlockTime = ctx.currentTime + buf.duration;
                this.playBuffer(buf, 0.74, 0, true, 'jingles');
            });
        }
        death() {
            this.stopLoop();
            this.stopJingles();
            const ctx = this.ensure(true);
            if (!ctx || this.muted) return;
            Promise.all([this.loadBuffer('death_0'), this.loadBuffer('death_1')]).then(([d0, d1]) => {
                if (this.muted) return;
                const d0Dur = d0 ? d0.duration : 0;
                this.loopUnlockTime = ctx.currentTime + d0Dur + (d1 ? d1.duration * 2 + 0.05 : 0);
                if (d0) this.playBuffer(d0, 0.80, 0, true, 'jingles');
                if (d1) {
                    this.playBuffer(d1, 0.80, d0Dur, true, 'jingles');
                    this.playBuffer(d1, 0.80, d0Dur + d1.duration + 0.03, true, 'jingles');
                }
            });
        }
        start(delay = 0) {
            this.stopAll();
            this.preload();
            const ctx = this.ensure(true);
            if (!ctx || this.muted) return;
            this.loopUnlockTime = ctx.currentTime + delay + 4.22;
            this.loadBuffer('start').then(buf => {
                if (!buf || this.muted) return;
                this.loopUnlockTime = ctx.currentTime + delay + buf.duration;
                this.playBuffer(buf, 0.74, delay, true, 'jingles');
            });
        }
    }

    const audio = new ArcadeAudio();

    const canvas = document.getElementById('pacman-canvas');
    if (!canvas) return;
    const ctx = canvas.getContext('2d');

    const stageWrap = document.getElementById('pacman-stage');
    const canvasFrame = document.getElementById('pacman-frame');
    const overlay = document.getElementById('pacman-overlay');
    const overlayTitle = document.getElementById('pacman-overlay-title');
    const overlaySub = document.getElementById('pacman-overlay-sub');
    const overlayBtn = document.getElementById('pacman-start-btn');
    const scoreEl = document.getElementById('pac-score');
    const highEl = document.getElementById('pac-high');
    const levelEl = document.getElementById('pac-level');
    const livesEl = document.getElementById('pac-lives');
    const btnPause = document.getElementById('pac-btn-pause');
    const btnRestart = document.getElementById('pac-btn-restart');
    const btnMute = document.getElementById('pac-btn-mute');
    const btnCrt = document.getElementById('pac-btn-crt');
    const btnTurbo = document.getElementById('pac-btn-turbo');
    const btnDpadToggle = document.getElementById('pac-btn-dpad');
    const btnExit = document.getElementById('pac-btn-exit');
    const btnOverlayCustomize = document.getElementById('pac-overlay-customize');
    const pauseSearchForm = document.getElementById('pause-search-form');
    const launchPlayBtn = document.getElementById('launch-pacman-btn');

    const hasLanding = document.body.classList.contains('has-landing');
    const isArcadeOnly = () => document.body.classList.contains('arcade-only');
    const isMyGame = () => !hasLanding || (window.__PACBROWSE_ACTIVE_GAME || 'pacman') === 'pacman';

    let highScore = Number(window.__PACBROWSE_HIGH_SCORE || localStorage.getItem('pacbrowse_pacman_high') || 0);
    if (highEl) highEl.textContent = highScore;

    // Responsive DPI-aware scaling
    let renderScale = 1;
    let dpr = window.devicePixelRatio || 1;

    function resizeCanvas() {
        if (!stageWrap || !isMyGame()) return;
        const rect = stageWrap.getBoundingClientRect();
        const arcadeOnly = isArcadeOnly();
        const padX = arcadeOnly ? 10 : (hasLanding && !document.body.classList.contains('game-active') ? 24 : 28);
        const padY = arcadeOnly ? 6 : 20;
        const availW = Math.max(160, rect.width - padX);
        const availH = Math.max(140, rect.height - padY);
        renderScale = Math.min(availW / LOGICAL_W, availH / LOGICAL_H);
        const cssW = Math.floor(LOGICAL_W * renderScale);
        const cssH = Math.floor(LOGICAL_H * renderScale);
        dpr = window.devicePixelRatio || 1;
        canvas.width = Math.max(1, Math.round(cssW * dpr));
        canvas.height = Math.max(1, Math.round(cssH * dpr));
        canvas.style.width = `${cssW}px`;
        canvas.style.height = `${cssH}px`;
        if (canvasFrame) {
            canvasFrame.style.width = `${cssW}px`;
            canvasFrame.style.height = `${cssH}px`;
        }
    }
    window.__pacResizeCanvas = resizeCanvas;

    if (typeof ResizeObserver !== 'undefined' && stageWrap) {
        new ResizeObserver(resizeCanvas).observe(stageWrap);
    }
    window.addEventListener('resize', resizeCanvas);

    // Classic Arcade Speeds (60Hz fixed step)
    const CLASSIC_PAC_SPEED = 1.65;
    const TURBO_PAC_SPEED = 2.25;
    const CLASSIC_GHOST_BASE = 1.40;
    const TURBO_GHOST_BASE = 1.88;
    const FIXED_STEP_MS = 1000 / 60;

    let state = hasLanding ? 'attract' : 'idle'; // attract | idle | ready | playing | paused | gameover
    let readyTimer = 0;
    let scoreSubmitted = false;
    let maze = [];
    let totalDots = 0;
    let dotsLeft = 0;
    let score = 0;
    let level = 1;
    let lives = 3;
    let bonusLifeAwarded = false;
    let frightTimer = 0;
    let ghostCombo = 0;
    let modeTimer = 0;
    let scatterMode = true;
    const CRT_STRENGTH_KEY = 'pacbrowse_crt_strength';
    const TURBO_STRENGTH_KEY = 'pacbrowse_turbo_strength';
    let turboStrength = Math.max(0, Math.min(100, Number(localStorage.getItem(TURBO_STRENGTH_KEY) ?? 0) || 0));
    let crtStrength = (() => {
        const stored = Number(localStorage.getItem(CRT_STRENGTH_KEY));
        if (!document.documentElement.classList.contains('no-crt')) {
            return Number.isFinite(stored) && stored > 0 ? Math.min(100, stored) : 100;
        }
        return 0;
    })();
    function getPacSpeed() {
        const t = turboStrength / 100;
        return CLASSIC_PAC_SPEED + (TURBO_PAC_SPEED - CLASSIC_PAC_SPEED) * t;
    }
    function getGhostBaseSpeed() {
        const t = turboStrength / 100;
        return CLASSIC_GHOST_BASE + (TURBO_GHOST_BASE - CLASSIC_GHOST_BASE) * t;
    }
    let fruit = null;
    let popups = [];
    let particles = [];
    let trail = [];
    let tickCount = 0;

    const pacman = {
        x: 13 * TILE + TILE / 2,
        y: 12 * TILE + TILE / 2,
        dir: DIRS.LEFT,
        nextDir: DIRS.LEFT,
        moving: true,
        speed: CLASSIC_PAC_SPEED,
        mouth: 0.25,
        mouthDir: 1,
        facingX: -1,
    };

    const GHOST_DEFS = [
        { name: 'blinky', color: '#FF2A4B', tx: 13, ty: 5, scatterX: 25, scatterY: 1,  releaseDelay: 0 },
        { name: 'pinky',  color: '#FF9CE3', tx: 13, ty: 7, scatterX: 1,  scatterY: 1,  releaseDelay: 80 },
        { name: 'inky',   color: '#00E5FF', tx: 12, ty: 7, scatterX: 25, scatterY: 15, releaseDelay: 170 },
        { name: 'clyde',  color: '#FFA938', tx: 14, ty: 7, scatterX: 1,  scatterY: 15, releaseDelay: 270 },
    ];

    let ghosts = [];

    function spawnParticles(x, y, color, count = 12) {
        if (state === 'attract') return;
        for (let i = 0; i < count; i++) {
            const ang = Math.random() * Math.PI * 2;
            const spd = 1 + Math.random() * 2.8;
            particles.push({
                x, y,
                vx: Math.cos(ang) * spd,
                vy: Math.sin(ang) * spd,
                life: 22 + Math.floor(Math.random() * 14),
                maxLife: 36,
                color,
                size: 2 + Math.random() * 2.2,
            });
        }
    }

    function resetMaze() {
        maze = BASE_MAZE.map(row => row.slice());
        dotsLeft = 0;
        for (let r = 0; r < MAZE_ROWS; r++) {
            for (let c = 0; c < COLS; c++) {
                if (maze[r][c] === 0 || maze[r][c] === 3) dotsLeft++;
            }
        }
        totalDots = Math.max(1, dotsLeft);
    }

    function resetPositions() {
        pacman.x = 13 * TILE + TILE / 2;
        pacman.y = 12 * TILE + TILE / 2;
        pacman.dir = DIRS.LEFT;
        pacman.nextDir = DIRS.LEFT;
        pacman.facingX = -1;
        pacman.moving = true;
        pacman.mouth = 0.25;
        pacman.speed = getPacSpeed();
        trail = [];

        const base = getGhostBaseSpeed();
        const baseSpeed = Math.min(base + 0.45, base + (level - 1) * 0.06);
        ghosts = GHOST_DEFS.map(def => ({
            ...def,
            x: def.tx * TILE + TILE / 2,
            y: def.ty * TILE + TILE / 2,
            dir: def.name === 'blinky' ? DIRS.LEFT : DIRS.UP,
            speed: baseSpeed,
            inHouse: def.name !== 'blinky',
            releaseTimer: def.releaseDelay,
            eaten: false,
        }));
        frightTimer = 0;
        ghostCombo = 0;
        modeTimer = 0;
        scatterMode = true;
    }

    function addScore(pts) {
        score += pts;
        if (!bonusLifeAwarded && score >= 10000) {
            bonusLifeAwarded = true;
            lives++;
            popups.push({ x: pacman.x, y: pacman.y - 10, text: '1UP!', timer: 75 });
            audio.extend();
        }
    }

    function reportHighScore() {
        if (state === 'attract') return;
        if (score > highScore) {
            highScore = score;
            localStorage.setItem('pacbrowse_pacman_high', String(highScore));
            if (highEl) highEl.textContent = highScore;
        }
    }

    function submitFinalScore() {
        if (state === 'attract' || score < 2000 || scoreSubmitted) return;
        scoreSubmitted = true;
        if (window.ipc && typeof window.ipc.postMessage === 'function') {
            window.ipc.postMessage(JSON.stringify({
                type: 'pacman_score',
                score: score,
                level: level,
            }));
        }
        const ep = window.__PACBROWSE_LB_ENDPOINT;
        const pl = window.__PACBROWSE_PLAYER;
        if (ep && pl && pl.username && pl.player_id) {
            fetch(`${ep}/score`, {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({
                    game: 'pacman',
                    player_id: pl.player_id,
                    username: pl.username,
                    score: score,
                    level: level,
                }),
            })
                .then(r => r.ok ? r.json() : null)
                .then(d => {
                    if (d && Array.isArray(d.leaderboard) && window.__onGlobalLeaderboardUpdated) {
                        window.__onGlobalLeaderboardUpdated(d.leaderboard, 'pacman');
                    }
                })
                .catch(() => {});
        }
    }

    function updateHUD() {
        if (scoreEl) scoreEl.textContent = score;
        if (highEl) highEl.textContent = highScore;
        if (levelEl) levelEl.textContent = level;
        if (livesEl) {
            livesEl.innerHTML = '';
            for (let i = 0; i < lives; i++) {
                const dot = document.createElement('span');
                dot.style.cssText = 'display:inline-block;width:12px;height:12px;border-radius:50%;background:conic-gradient(from 35deg, transparent 0 55deg, #ffd700 55deg 360deg);filter:drop-shadow(0 0 4px rgba(255,215,0,0.5));';
                livesEl.appendChild(dot);
            }
        }
    }

    let pauseMenuIdx = 0;

    function getVisiblePauseButtons() {
        const list = [];
        if (overlayBtn) list.push(overlayBtn);
        if (btnOverlayCustomize && btnOverlayCustomize.classList.contains('visible')) {
            list.push(btnOverlayCustomize);
        }
        if (btnExit && btnExit.classList.contains('visible')) {
            list.push(btnExit);
        }
        return list;
    }

    function updatePauseMenuSelection() {
        const btns = getVisiblePauseButtons();
        if (pauseMenuIdx >= btns.length) pauseMenuIdx = 0;
        btns.forEach((btn, idx) => {
            btn.classList.toggle('kbd-selected', state === 'paused' && idx === pauseMenuIdx);
        });
    }

    function showOverlay(title, sub, btnText, isPaused = false) {
        if (!overlay) return;
        const arcadeOnly = isArcadeOnly();
        overlayTitle.textContent = title;
        overlaySub.textContent = sub;
        overlayBtn.textContent = btnText;
        if (pauseSearchForm) pauseSearchForm.classList.toggle('visible', isPaused && !arcadeOnly);
        if (btnExit) {
            btnExit.textContent = arcadeOnly ? '💼 Work Mode' : 'Exit Game';
            btnExit.classList.toggle('visible', isPaused);
        }
        if (btnOverlayCustomize) {
            btnOverlayCustomize.classList.toggle('visible', arcadeOnly);
        }
        const overlayTagWrap = document.getElementById('pac-overlay-tag');
        if (overlayTagWrap) {
            overlayTagWrap.classList.toggle('visible', arcadeOnly);
        }
        document.body.classList.add('overlay-open');
        pauseMenuIdx = 0;
        updatePauseMenuSelection();
        overlay.classList.remove('hidden');
        if (isPaused && !arcadeOnly) {
            setTimeout(() => {
                const inp = document.getElementById('pause-search-input');
                if (inp) {
                    inp.focus();
                    inp.select();
                }
            }, 30);
        }
    }

    function hideOverlay() {
        document.body.classList.remove('overlay-open');
        if (overlay) overlay.classList.add('hidden');
    }

    function enterActiveUi() {
        document.body.classList.add('game-active');
        setTimeout(resizeCanvas, 20);
    }

    function exitToLanding() {
        if (isArcadeOnly()) {
            closeMixerPop();
            audio.stopAll();
            if (state === 'playing' || state === 'ready' || state === 'paused') {
                submitFinalScore();
            }
            if (window.ipc && typeof window.ipc.postMessage === 'function') {
                window.ipc.postMessage(JSON.stringify({ type: 'toggle_work_mode' }));
            }
            return;
        }
        if (!hasLanding) return;
        closeMixerPop();
        audio.stopAll();
        if (state === 'playing' || state === 'ready' || state === 'paused') {
            submitFinalScore();
        }
        document.body.classList.remove('game-active');
        hideOverlay();
        state = 'attract';
        score = 0;
        level = 1;
        lives = 3;
        fruit = null;
        popups = [];
        particles = [];
        resetMaze();
        resetPositions();
        updateHUD();
        setTimeout(resizeCanvas, 20);
    }

    function startNewGame() {
        if (hasLanding && !isArcadeOnly() && window.__pacbrowseWorkMode) return;
        if ((state === 'playing' || state === 'ready' || state === 'paused') && score > 0) {
            submitFinalScore();
        }
        scoreSubmitted = false;
        enterActiveUi();
        score = 0;
        level = 1;
        lives = 3;
        bonusLifeAwarded = false;
        fruit = null;
        popups = [];
        particles = [];
        resetMaze();
        resetPositions();
        updateHUD();
        state = 'ready';
        readyTimer = 50;
        hideOverlay();
        stageWrap.focus();
        if (btnPause) btnPause.textContent = '⏸ Pause';
        audio.credit();
        audio.start(0.20);
    }

    function togglePause() {
        if (state === 'playing' || state === 'ready') {
            state = 'paused';
            audio.stopLoop();
            const sub = isArcadeOnly()
                ? 'Tap Resume to keep playing or switch back to Browse Mode'
                : 'Press Esc, Space, or Resume — or search below to open a new tab';
            showOverlay('PAUSED', sub, 'Resume', true);
            if (btnPause) btnPause.textContent = '▶ Resume';
        } else if (state === 'paused') {
            state = 'playing';
            hideOverlay();
            stageWrap.focus();
            if (btnPause) btnPause.textContent = '⏸ Pause';
        } else if (state === 'idle' || state === 'attract' || state === 'gameover') {
            startNewGame();
        }
    }

    function tileAt(col, row) {
        if (row < 0 || row >= MAZE_ROWS) return 1;
        if (col < 0 || col >= COLS) {
            // Only the horizontal tunnel row(s) are open outside the maze; above/below are solid walls
            const edgeLeft = maze[row][0];
            const edgeRight = maze[row][COLS - 1];
            return (edgeLeft === 2 || edgeRight === 2) ? 2 : 1;
        }
        return maze[row][col];
    }

    function isSolid(col, row, allowGate = false) {
        const t = tileAt(col, row);
        if (t === 1) return true;
        if (t === 4 && !allowGate) return true;
        if (t === 5 && !allowGate) return true;
        return false;
    }

    function wrapTunnel(entity) {
        const margin = TILE * 0.35;
        if (entity.x < -margin) entity.x = COLS * TILE + margin;
        if (entity.x > COLS * TILE + margin) entity.x = -margin;
    }

    function pickAttractDir(col, row) {
        let candidates = ALL_DIRS.filter(d => {
            if (d.x === -pacman.dir.x && d.y === -pacman.dir.y) return false;
            return !isSolid(col + d.x, row + d.y, false);
        });
        if (candidates.length === 0) {
            candidates = ALL_DIRS.filter(d => !isSolid(col + d.x, row + d.y, false));
        }
        if (candidates.length === 0) return pacman.dir;

        // Score each candidate: avoid nearby non-frightened ghosts, prefer dots
        let best = candidates[0];
        let bestScore = -Infinity;
        for (const d of candidates) {
            const nc = (col + d.x + COLS) % COLS;
            const nr = row + d.y;
            let s = Math.random() * 0.4;
            const cell = tileAt(nc, nr);
            if (cell === 0) s += 2.5;
            if (cell === 3) s += 4.0;
            for (const g of ghosts) {
                if (g.inHouse || g.eaten) continue;
                const gc = Math.floor(g.x / TILE);
                const gr = Math.floor(g.y / TILE);
                const dist = Math.hypot(nc - gc, nr - gr);
                if (frightTimer > 0) {
                    s += Math.max(0, 6 - dist) * 1.4;
                } else if (dist < 4.5) {
                    s -= (5 - dist) * 6;
                }
            }
            if (s > bestScore) {
                bestScore = s;
                best = d;
            }
        }
        return best;
    }

    function updatePacman() {
        const isAttract = state === 'attract';
        const spd = pacman.speed;
        const col = Math.floor(pacman.x / TILE);
        const row = Math.floor(pacman.y / TILE);
        const cx = col * TILE + TILE / 2;
        const cy = row * TILE + TILE / 2;

        if (!isAttract) {
            if (
                pacman.nextDir !== DIRS.NONE &&
                pacman.nextDir.x === -pacman.dir.x &&
                pacman.nextDir.y === -pacman.dir.y
            ) {
                pacman.dir = pacman.nextDir;
                pacman.moving = true;
            }

            if (!pacman.moving) {
                if (!isSolid(col + pacman.nextDir.x, row + pacman.nextDir.y, false)) {
                    pacman.dir = pacman.nextDir;
                    pacman.moving = true;
                }
            }
        }

        if (pacman.moving) {
            const distToCenter = pacman.dir.x !== 0
                ? (cx - pacman.x) * pacman.dir.x
                : (cy - pacman.y) * pacman.dir.y;

            if (distToCenter >= 0 && distToCenter <= spd) {
                if (isAttract) {
                    pacman.nextDir = pickAttractDir(col, row);
                }
                const canTurn = !isSolid(col + pacman.nextDir.x, row + pacman.nextDir.y, false);
                if (canTurn && (pacman.nextDir.x !== pacman.dir.x || pacman.nextDir.y !== pacman.dir.y)) {
                    pacman.x = cx;
                    pacman.y = cy;
                    pacman.dir = pacman.nextDir;
                    const rem = spd - distToCenter;
                    pacman.x += pacman.dir.x * rem;
                    pacman.y += pacman.dir.y * rem;
                } else if (isSolid(col + pacman.dir.x, row + pacman.dir.y, false)) {
                    pacman.x = cx;
                    pacman.y = cy;
                    pacman.moving = false;
                } else {
                    pacman.x += pacman.dir.x * spd;
                    pacman.y += pacman.dir.y * spd;
                }
            } else {
                pacman.x += pacman.dir.x * spd;
                pacman.y += pacman.dir.y * spd;
            }
        }

        wrapTunnel(pacman);

        if (frightTimer > 0 && tickCount % 2 === 0) {
            trail.push({ x: pacman.x, y: pacman.y, life: 24 });
        }

        if (pacman.moving) {
            pacman.mouth += 0.1 * pacman.mouthDir;
            if (pacman.mouth >= 0.78 || pacman.mouth <= 0.04) pacman.mouthDir *= -1;
        }

        const curCol = Math.floor(pacman.x / TILE);
        const curRow = Math.floor(pacman.y / TILE);
        if (curCol >= 0 && curCol < COLS && curRow >= 0 && curRow < MAZE_ROWS) {
            const cell = maze[curRow][curCol];
            if (cell === 0) {
                maze[curRow][curCol] = 2;
                dotsLeft--;
                if (!isAttract) {
                    addScore(10);
                    audio.chomp();
                    reportHighScore();
                    updateHUD();
                }
            } else if (cell === 3) {
                maze[curRow][curCol] = 2;
                dotsLeft--;
                frightTimer = Math.max(240, 440 - (level - 1) * 30);
                ghostCombo = 0;
                spawnParticles(curCol * TILE + TILE / 2, curRow * TILE + TILE / 2, '#ffd700', 18);
                ghosts.forEach(g => {
                    if (!g.inHouse && !g.eaten) {
                        g.dir = { x: -g.dir.x, y: -g.dir.y, angle: 0 };
                    }
                });
                if (!isAttract) {
                    addScore(50);
                    audio.power();
                    reportHighScore();
                    updateHUD();
                }
            }
        }

        if (!isAttract && !fruit && (dotsLeft === 130 || dotsLeft === 60)) {
            const fruits = [
                { icon: '🍒', pts: 100 },
                { icon: '🍓', pts: 300 },
                { icon: '🍊', pts: 500 },
                { icon: '🍎', pts: 700 },
                { icon: '🍈', pts: 1000 },
            ];
            const f = fruits[Math.min(level - 1, fruits.length - 1)];
            fruit = { x: 13 * TILE + TILE / 2, y: 10 * TILE + TILE / 2, timer: 540, ...f };
        }

        if (fruit) {
            fruit.timer--;
            if (Math.hypot(pacman.x - fruit.x, pacman.y - fruit.y) < TILE * 0.78) {
                addScore(fruit.pts);
                popups.push({ x: fruit.x, y: fruit.y, text: `+${fruit.pts}`, timer: 55 });
                spawnParticles(fruit.x, fruit.y, '#38bdf8', 16);
                fruit = null;
                audio.fruit();
                reportHighScore();
                updateHUD();
            } else if (fruit.timer <= 0) {
                fruit = null;
            }
        }

        if (dotsLeft <= 0) {
            if (isAttract) {
                resetMaze();
            } else {
                level++;
                fruit = null;
                spawnParticles(pacman.x, pacman.y, '#ffd700', 28);
                resetMaze();
                resetPositions();
                updateHUD();
                state = 'ready';
                if ((level - 1) % 2 === 0) {
                    readyTimer = 95;
                    audio.intermission();
                } else {
                    readyTimer = 50;
                    audio.start();
                }
            }
        }
    }

    function getGhostTarget(g) {
        if (g.eaten) return { x: 13, y: 7 };
        if (g.inHouse) return { x: 13, y: 5 };
        if (scatterMode) return { x: g.scatterX, y: g.scatterY };

        const pacCol = Math.floor(pacman.x / TILE);
        const pacRow = Math.floor(pacman.y / TILE);

        if (g.name === 'blinky') return { x: pacCol, y: pacRow };
        if (g.name === 'pinky') {
            return { x: pacCol + pacman.dir.x * 4, y: pacRow + pacman.dir.y * 4 };
        }
        if (g.name === 'inky') {
            const blinky = ghosts[0];
            const bx = Math.floor(blinky.x / TILE);
            const by = Math.floor(blinky.y / TILE);
            const ax = pacCol + pacman.dir.x * 2;
            const ay = pacRow + pacman.dir.y * 2;
            return { x: ax + (ax - bx), y: ay + (ay - by) };
        }
        const dist = Math.hypot(pacCol - Math.floor(g.x / TILE), pacRow - Math.floor(g.y / TILE));
        return dist > 7 ? { x: pacCol, y: pacRow } : { x: g.scatterX, y: g.scatterY };
    }

    function chooseGhostDir(g, col, row) {
        const target = getGhostTarget(g);
        let candidates = ALL_DIRS.filter(d => {
            if (d.x === -g.dir.x && d.y === -g.dir.y) return false;
            return !isSolid(col + d.x, row + d.y, g.eaten);
        });
        if (candidates.length === 0) {
            candidates = ALL_DIRS.filter(d => !isSolid(col + d.x, row + d.y, g.eaten));
        }
        if (candidates.length === 0) return g.dir;

        if (frightTimer > 0 && !g.eaten) {
            return candidates[Math.floor(Math.random() * candidates.length)];
        }
        let best = candidates[0];
        let bestDist = Infinity;
        for (const d of candidates) {
            const dist = Math.hypot((col + d.x) - target.x, (row + d.y) - target.y);
            if (dist < bestDist) {
                bestDist = dist;
                best = d;
            }
        }
        return best;
    }

    function updateGhosts() {
        const isAttract = state === 'attract';
        if (frightTimer > 0) frightTimer--;
        modeTimer++;
        if (scatterMode && modeTimer > 360) {
            scatterMode = false;
            modeTimer = 0;
        } else if (!scatterMode && modeTimer > 900) {
            scatterMode = true;
            modeTimer = 0;
        }

        for (const g of ghosts) {
            if (g.inHouse) {
                if (g.releaseTimer > 0) {
                    g.releaseTimer--;
                    continue;
                }
                const gateX = 13 * TILE + TILE / 2;
                const gateY = 5 * TILE + TILE / 2;
                if (Math.abs(g.x - gateX) > 1.5) {
                    g.x += Math.sign(gateX - g.x) * 1.5;
                } else {
                    g.x = gateX;
                    g.y -= 1.6;
                    if (g.y <= gateY) {
                        g.y = gateY;
                        g.inHouse = false;
                        g.dir = DIRS.LEFT;
                    }
                }
                continue;
            }

            if (g.eaten) {
                const homeX = 13 * TILE + TILE / 2;
                const homeY = 7 * TILE + TILE / 2;
                if (Math.hypot(g.x - homeX, g.y - homeY) < TILE * 0.65) {
                    g.eaten = false;
                    g.inHouse = true;
                    g.releaseTimer = 20;
                    continue;
                }
            }

            const spd = g.eaten ? 2.6 : (frightTimer > 0 ? g.speed * 0.62 : g.speed);
            const col = Math.floor(g.x / TILE);
            const row = Math.floor(g.y / TILE);
            const cx = col * TILE + TILE / 2;
            const cy = row * TILE + TILE / 2;

            const distToCenter = g.dir.x !== 0
                ? (cx - g.x) * g.dir.x
                : (cy - g.y) * g.dir.y;

            if (distToCenter >= 0 && distToCenter <= spd) {
                const next = chooseGhostDir(g, col, row);
                if (next.x !== g.dir.x || next.y !== g.dir.y) {
                    g.x = cx;
                    g.y = cy;
                    g.dir = next;
                    const rem = spd - distToCenter;
                    g.x += g.dir.x * rem;
                    g.y += g.dir.y * rem;
                } else {
                    g.x += g.dir.x * spd;
                    g.y += g.dir.y * spd;
                }
            } else {
                g.x += g.dir.x * spd;
                g.y += g.dir.y * spd;
            }

            wrapTunnel(g);

            if (Math.hypot(pacman.x - g.x, pacman.y - g.y) < TILE * 0.72) {
                if (frightTimer > 0 && !g.eaten) {
                    g.eaten = true;
                    if (!isAttract) {
                        ghostCombo++;
                        const pts = 200 * Math.pow(2, ghostCombo - 1);
                        addScore(pts);
                        popups.push({ x: g.x, y: g.y, text: `+${pts}`, timer: 50 });
                        spawnParticles(g.x, g.y, g.color, 20);
                        audio.eatGhost();
                        reportHighScore();
                        updateHUD();
                    }
                } else if (!g.eaten) {
                    if (isAttract) {
                        resetPositions();
                        return;
                    }
                    audio.death();
                    spawnParticles(pacman.x, pacman.y, '#ffd700', 26);
                    lives--;
                    updateHUD();
                    if (lives <= 0) {
                        state = 'gameover';
                        reportHighScore();
                        submitFinalScore();
                        showOverlay('GAME OVER', `Final Score: ${score}  •  High Score: ${highScore}`, 'Play Again');
                    } else {
                        resetPositions();
                        state = 'ready';
                        readyTimer = 45;
                    }
                    return;
                }
            }
        }
    }

    function isWall(c, r) {
        if (r < 0 || r >= MAZE_ROWS || c < 0 || c >= COLS) return false;
        return BASE_MAZE[r][c] === 1;
    }

    function buildLevelCache(themeIdx) {
        const theme = LEVEL_THEMES[themeIdx];
        if (!wallCacheCanvas) {
            wallCacheCanvas = document.createElement('canvas');
            wallCacheCanvas.width = LOGICAL_W * CACHE_SCALE;
            wallCacheCanvas.height = LOGICAL_H * CACHE_SCALE;
        }
        const oc = wallCacheCanvas.getContext('2d');
        oc.setTransform(CACHE_SCALE, 0, 0, CACHE_SCALE, 0, 0);
        oc.clearRect(0, 0, LOGICAL_W, LOGICAL_H);

        // 1. Sub-tile Blueprint PCB Grid + Intersection Crosses
        oc.strokeStyle = theme.grid;
        oc.lineWidth = 0.75;
        oc.beginPath();
        for (let x = 0; x <= LOGICAL_W; x += TILE / 2) {
            oc.moveTo(x, 0);
            oc.lineTo(x, LOGICAL_H);
        }
        for (let y = 0; y <= LOGICAL_H; y += TILE / 2) {
            oc.moveTo(0, y);
            oc.lineTo(LOGICAL_W, y);
        }
        oc.stroke();

        // Major tile intersection '+' ticks
        oc.strokeStyle = theme.innerLine;
        oc.globalAlpha = 0.28;
        oc.lineWidth = 0.8;
        oc.beginPath();
        for (let r = 1; r < MAZE_ROWS; r++) {
            for (let c = 1; c < COLS; c++) {
                if (BASE_MAZE[r][c] !== 1) {
                    const ix = c * TILE;
                    const iy = r * TILE;
                    oc.moveTo(ix - 2.5, iy);
                    oc.lineTo(ix + 2.5, iy);
                    oc.moveTo(ix, iy - 2.5);
                    oc.lineTo(ix, iy + 2.5);
                }
            }
        }
        oc.stroke();
        oc.globalAlpha = 1;

        // 2. Subtle Corridor Circuit Bus Lines (connecting open corridors like Ref Image 1)
        const pulsePaths = [];
        oc.strokeStyle = theme.traceAlt;
        oc.lineWidth = 1.0;
        oc.globalAlpha = 0.35;
        oc.beginPath();
        for (let r = 1; r < MAZE_ROWS - 1; r++) {
            for (let c = 1; c < COLS - 1; c++) {
                const cell = BASE_MAZE[r][c];
                if (cell !== 0 && cell !== 2 && cell !== 3) continue;
                const cx = c * TILE + TILE / 2;
                const cy = r * TILE + TILE / 2;
                const rightOpen = BASE_MAZE[r][c + 1] === 0 || BASE_MAZE[r][c + 1] === 3;
                const downOpen = BASE_MAZE[r + 1][c] === 0 || BASE_MAZE[r + 1][c] === 3;
                if (rightOpen && (r % 3 === 0 || hash2d(c, r, themeIdx + 1) > 0.72)) {
                    oc.moveTo(cx, cy);
                    oc.lineTo(cx + TILE, cy);
                }
                if (downOpen && (c % 4 === 1 || hash2d(c, r, themeIdx + 7) > 0.76)) {
                    oc.moveTo(cx, cy);
                    oc.lineTo(cx, cy + TILE);
                }
            }
        }
        oc.stroke();
        oc.globalAlpha = 1;

        // 3. Wall Translucent Silicon-Glass Fills + Recessed Inner Plates
        for (let r = 0; r < MAZE_ROWS; r++) {
            for (let c = 0; c < COLS; c++) {
                if (!isWall(c, r)) continue;
                const x = c * TILE;
                const y = r * TILE;
                const u = isWall(c, r - 1);
                const d = isWall(c, r + 1);
                const l = isWall(c - 1, r);
                const ri = isWall(c + 1, r);
                const padT = u ? 0 : 1.5;
                const padB = d ? 0 : 1.5;
                const padL = l ? 0 : 1.5;
                const padR = ri ? 0 : 1.5;

                oc.fillStyle = theme.fill;
                oc.fillRect(x + padL, y + padT, TILE - padL - padR, TILE - padT - padB);

                // Recessed inner plate
                const inT = u ? 0 : 5;
                const inB = d ? 0 : 5;
                const inL = l ? 0 : 5;
                const inR = ri ? 0 : 5;
                oc.fillStyle = theme.inner;
                oc.globalAlpha = 0.42;
                oc.fillRect(x + inL, y + inT, TILE - inL - inR, TILE - inT - inB);
                oc.globalAlpha = 1;
            }
        }

        // 4. Internal PCB Circuit Traces, 45° Bends, Solder Vias, and Micro-ASCII inside Walls
        const chipTags = ['0x4F', '::', '┼', '01', '═╪', '░▒', '◈', 'A7'];
        const nextVias = [];
        oc.strokeStyle = theme.trace;
        oc.lineWidth = 1.05;
        oc.font = '600 6.5px "Cascadia Mono", Consolas, monospace';
        oc.textAlign = 'center';
        oc.textBaseline = 'middle';

        for (let r = 0; r < MAZE_ROWS; r++) {
            for (let c = 0; c < COLS; c++) {
                if (!isWall(c, r)) continue;
                const x = c * TILE;
                const y = r * TILE;
                const cx = x + TILE / 2;
                const cy = y + TILE / 2;
                const u = isWall(c, r - 1);
                const d = isWall(c, r + 1);
                const l = isWall(c - 1, r);
                const ri = isWall(c + 1, r);
                const deg = (u ? 1 : 0) + (d ? 1 : 0) + (l ? 1 : 0) + (ri ? 1 : 0);

                // Parallel twin PCB traces along connected wall axes
                oc.beginPath();
                if (l && ri && !u && !d) {
                    oc.moveTo(x, cy - 3); oc.lineTo(x + TILE, cy - 3);
                    oc.moveTo(x, cy + 3); oc.lineTo(x + TILE, cy + 3);
                } else if (u && d && !l && !ri) {
                    oc.moveTo(cx - 3, y); oc.lineTo(cx - 3, y + TILE);
                    oc.moveTo(cx + 3, y); oc.lineTo(cx + 3, y + TILE);
                } else {
                    // 45° chamfered PCB traces around corners and junctions
                    if (l) { oc.moveTo(x, cy); oc.lineTo(cx - 3, cy); }
                    if (ri) { oc.moveTo(x + TILE, cy); oc.lineTo(cx + 3, cy); }
                    if (u) { oc.moveTo(cx, y); oc.lineTo(cx, cy - 3); }
                    if (d) { oc.moveTo(cx, y + TILE); oc.lineTo(cx, cy + 3); }
                    if (l && u) { oc.moveTo(cx - 3, cy); oc.lineTo(cx, cy - 3); }
                    if (ri && u) { oc.moveTo(cx + 3, cy); oc.lineTo(cx, cy - 3); }
                    if (l && d) { oc.moveTo(cx - 3, cy); oc.lineTo(cx, cy + 3); }
                    if (ri && d) { oc.moveTo(cx + 3, cy); oc.lineTo(cx, cy + 3); }
                }
                oc.stroke();

                // Secondary parallel fine trace + IC pin ticks on straight segments
                if ((l || ri) && !u && !d && (c + r) % 2 === 0) {
                    oc.strokeStyle = theme.traceAlt;
                    oc.globalAlpha = 0.55;
                    oc.beginPath();
                    oc.moveTo(x + 4, cy);
                    oc.lineTo(x + TILE - 4, cy);
                    oc.moveTo(cx - 4, cy - 3); oc.lineTo(cx - 4, cy - 6);
                    oc.moveTo(cx + 4, cy + 3); oc.lineTo(cx + 4, cy + 6);
                    oc.stroke();
                    oc.globalAlpha = 1;
                    oc.strokeStyle = theme.trace;
                }

                // Solder vias at caps, corners, and junctions
                const isCorner = (u || d) && (l || ri) && !(u && d && l && ri);
                if (deg <= 1 || isCorner || ((c * 5 + r * 3) % 7 === 0)) {
                    oc.fillStyle = theme.bg1;
                    oc.beginPath();
                    oc.arc(cx, cy, 2.3, 0, Math.PI * 2);
                    oc.fill();
                    oc.strokeStyle = deg <= 1 ? theme.pulseAlt : theme.wall;
                    oc.lineWidth = 1.0;
                    oc.stroke();
                    oc.strokeStyle = theme.trace;

                    if (deg <= 1 || (c + r) % 4 === 0) {
                        nextVias.push({
                            x: cx,
                            y: cy,
                            alt: deg <= 1 || hash2d(c, r, 11) > 0.5,
                            phase: c * 0.45 + r * 0.7,
                        });
                    }
                }

                // Micro-ASCII telemetry etched subtly inside select blocks
                if (deg >= 2 && hash2d(c, r, themeIdx + 31) > 0.78) {
                    const tag = chipTags[(c * 3 + r * 5 + themeIdx) % chipTags.length];
                    oc.fillStyle = theme.innerLine;
                    oc.globalAlpha = 0.55;
                    oc.fillText(tag, cx, cy - (u && d ? 0 : 0.5));
                    oc.globalAlpha = 1;
                }
            }
        }

        // 5. Double-Bevel Glowing Neon Wall Borders (Wide Glow Pass + Crisp Core + Inner Hairline)
        const strokeWallEdges = (inset, color, width, alpha) => {
            oc.save();
            oc.strokeStyle = color;
            oc.lineWidth = width;
            oc.lineCap = 'round';
            oc.globalAlpha = alpha;
            oc.beginPath();
            for (let r = 0; r < MAZE_ROWS; r++) {
                for (let c = 0; c < COLS; c++) {
                    if (!isWall(c, r)) continue;
                    const x = c * TILE;
                    const y = r * TILE;
                    const u = isWall(c, r - 1);
                    const d = isWall(c, r + 1);
                    const l = isWall(c - 1, r);
                    const ri = isWall(c + 1, r);
                    const x0 = l ? x : x + inset;
                    const x1 = ri ? x + TILE : x + TILE - inset;
                    const y0 = u ? y : y + inset;
                    const y1 = d ? y + TILE : y + TILE - inset;
                    if (!u) { oc.moveTo(x0, y + inset); oc.lineTo(x1, y + inset); }
                    if (!d) { oc.moveTo(x0, y + TILE - inset); oc.lineTo(x1, y + TILE - inset); }
                    if (!l) { oc.moveTo(x + inset, y0); oc.lineTo(x + inset, y1); }
                    if (!ri) { oc.moveTo(x + TILE - inset, y0); oc.lineTo(x + TILE - inset, y1); }
                }
            }
            oc.stroke();
            oc.restore();
        };

        strokeWallEdges(1.5, theme.wallGlow, 5.2, 0.65);
        strokeWallEdges(1.5, theme.wall, 1.8, 0.96);
        strokeWallEdges(4.2, theme.innerLine, 0.9, 0.72);

        // Build contiguous horizontal & vertical trace segments for animated energy pulses
        for (let r = 0; r < MAZE_ROWS; r++) {
            let runStart = -1;
            for (let c = 0; c <= COLS; c++) {
                if (c < COLS && isWall(c, r)) {
                    if (runStart < 0) runStart = c;
                } else {
                    if (runStart >= 0 && c - runStart >= 3) {
                        pulsePaths.push({
                            x1: runStart * TILE + TILE / 2,
                            y1: r * TILE + TILE / 2,
                            x2: (c - 1) * TILE + TILE / 2,
                            y2: r * TILE + TILE / 2,
                            speed: 0.008 + ((r + runStart) % 4) * 0.003,
                            offset: ((r * 37 + runStart * 19) % 100) / 100,
                            alt: (r + runStart) % 3 === 0,
                        });
                    }
                    runStart = -1;
                }
            }
        }
        for (let c = 0; c < COLS; c++) {
            let runStart = -1;
            for (let r = 0; r <= MAZE_ROWS; r++) {
                if (r < MAZE_ROWS && isWall(c, r)) {
                    if (runStart < 0) runStart = r;
                } else {
                    if (runStart >= 0 && r - runStart >= 3) {
                        pulsePaths.push({
                            x1: c * TILE + TILE / 2,
                            y1: runStart * TILE + TILE / 2,
                            x2: c * TILE + TILE / 2,
                            y2: (r - 1) * TILE + TILE / 2,
                            speed: 0.009 + ((c + runStart) % 4) * 0.003,
                            offset: ((c * 29 + runStart * 41) % 100) / 100,
                            alt: (c + runStart) % 2 === 0,
                        });
                    }
                    runStart = -1;
                }
            }
        }
        // Add a few glowing corridor bus pulse routes
        [3, 9, 15].forEach((r, idx) => {
            pulsePaths.push({
                x1: 1.5 * TILE,
                y1: r * TILE + TILE / 2,
                x2: (COLS - 1.5) * TILE,
                y2: r * TILE + TILE / 2,
                speed: 0.0055 + idx * 0.0015,
                offset: idx * 0.31,
                alt: true,
            });
        });

        circuitPulses = pulsePaths.slice(0, 34);
        wallViaDots = nextVias;
        wallCacheThemeIdx = themeIdx;
    }

    function drawAnimatedBackdrop(theme) {
        const grad = ctx.createRadialGradient(
            LOGICAL_W * 0.5, LOGICAL_H * 0.48, 30,
            LOGICAL_W * 0.5, LOGICAL_H * 0.5, LOGICAL_W * 0.72
        );
        grad.addColorStop(0, theme.bg2);
        grad.addColorStop(1, theme.bg1);
        ctx.fillStyle = grad;
        ctx.fillRect(0, 0, LOGICAL_W, LOGICAL_H);

        const t = tickCount * 0.03;

        if (theme.fx === 'circuit') {
            // Level 1: Blueprint ASCII telemetry wave + glowing constellation links + golden bus nodes
            ctx.save();
            ctx.font = '600 10px "Cascadia Mono", Consolas, monospace';
            ctx.textAlign = 'center';
            ctx.textBaseline = 'middle';
            const glyphs = '┌┐└┘┼═║·01:+░';
            for (let r = 0; r < MAZE_ROWS; r++) {
                for (let c = 0; c < COLS; c++) {
                    if (BASE_MAZE[r][c] === 1) continue;
                    const wave = 0.5 + 0.5 * Math.sin(c * 0.38 - t * 1.4 + r * 0.25);
                    if (wave < 0.36) continue;
                    const gi = Math.floor(wave * glyphs.length + c + r + t * 0.4) % glyphs.length;
                    ctx.globalAlpha = (wave - 0.30) * 0.30;
                    ctx.fillStyle = (c + r) % 6 === 0 ? theme.asciiAlt : theme.ascii;
                    ctx.fillText(glyphs[gi], c * TILE + TILE / 2, r * TILE + TILE / 2);
                }
            }
            // Subtle micro-ASCII telemetry labels inside the ghost house & corner zones
            ctx.globalAlpha = 0.24 + 0.08 * Math.sin(t * 2);
            ctx.fillStyle = theme.ascii;
            ctx.font = '700 8px "Cascadia Mono", Consolas, monospace';
            ctx.fillText('SYS::OK', 13.5 * TILE, 7.2 * TILE);
            ctx.fillStyle = theme.asciiAlt;
            ctx.fillText('0xFF', 13.5 * TILE, 8.1 * TILE);

            // Faint pulsing constellation links in background
            ctx.strokeStyle = theme.ascii;
            ctx.lineWidth = 0.85;
            for (let i = 0; i < constellationNodes.length; i++) {
                const a = constellationNodes[i];
                const ax = a.bx + Math.sin(t * 0.5 + a.phase) * a.amp;
                const ay = a.by + Math.cos(t * 0.45 + a.phase) * a.amp;
                const b = constellationNodes[(i + 5) % constellationNodes.length];
                const bx = b.bx + Math.sin(t * 0.5 + b.phase) * b.amp;
                const by = b.by + Math.cos(t * 0.45 + b.phase) * b.amp;
                if (Math.hypot(ax - bx, ay - by) < 175) {
                    ctx.globalAlpha = 0.14 + 0.08 * Math.sin(t + i);
                    ctx.beginPath();
                    ctx.moveTo(ax, ay);
                    ctx.lineTo(bx, by);
                    ctx.stroke();
                }
                ctx.globalAlpha = 0.32 + 0.20 * Math.sin(t * 1.6 + a.phase);
                ctx.fillStyle = i % 3 === 0 ? theme.asciiAlt : theme.ascii;
                ctx.beginPath();
                ctx.arc(ax, ay, 1.6, 0, Math.PI * 2);
                ctx.fill();
            }
            ctx.restore();
        } else if (theme.fx === 'synth') {
            // Level 2: Synthwave ASCII equalizer skyline + sweeping neon wave bands
            ctx.save();
            ctx.font = '700 10.5px "Cascadia Mono", Consolas, monospace';
            ctx.textAlign = 'center';
            ctx.textBaseline = 'middle';
            const eqChars = '▁▂▃▄▅▆▇█░▒◈';
            for (let c = 0; c < COLS * 2; c++) {
                const colH = 4 + Math.floor((0.5 + 0.5 * Math.sin(c * 0.34 + t * 1.8) * Math.cos(c * 0.17 - t * 0.9)) * 10);
                const x = c * (TILE / 2) + 6;
                for (let k = 0; k < colH; k++) {
                    const y = LOGICAL_H - 8 - k * 14;
                    const ch = eqChars[(k + c + Math.floor(t * 2)) % eqChars.length];
                    ctx.globalAlpha = 0.14 + (k / 13) * 0.24;
                    ctx.fillStyle = k > colH - 3 ? theme.asciiAlt : theme.ascii;
                    ctx.fillText(ch, x, y);
                }
            }
            // Sweeping horizontal synth scan bar
            const scanY = ((tickCount * 1.4) % (LOGICAL_H + 60)) - 30;
            const scanGrad = ctx.createLinearGradient(0, scanY - 26, 0, scanY + 26);
            scanGrad.addColorStop(0, 'transparent');
            scanGrad.addColorStop(0.5, 'rgba(34, 211, 238, 0.20)');
            scanGrad.addColorStop(1, 'transparent');
            ctx.globalAlpha = 1;
            ctx.fillStyle = scanGrad;
            ctx.fillRect(0, scanY - 26, LOGICAL_W, 52);
            ctx.restore();
        } else if (theme.fx === 'matrix') {
            // Level 3: Cascading ASCII/Katakana Matrix digital rain behind glass walls
            ctx.save();
            ctx.font = '700 10.5px "Cascadia Mono", Consolas, monospace';
            ctx.textAlign = 'center';
            ctx.textBaseline = 'middle';
            const mChars = '01ｱｲｳｴｶｷｻｼ┼:*·';
            matrixCols.forEach(col => {
                col.y = (col.y + col.speed) % (LOGICAL_H + col.len * 13);
                for (let k = 0; k < col.len; k++) {
                    const cy = col.y - k * 13;
                    if (cy < -12 || cy > LOGICAL_H + 12) continue;
                    const ch = mChars[(col.seed + k + Math.floor(tickCount * 0.14)) % mChars.length];
                    ctx.globalAlpha = k === 0 ? 0.56 : Math.max(0.06, (1 - k / col.len) * 0.30);
                    ctx.fillStyle = k === 0 ? theme.asciiAlt : theme.ascii;
                    ctx.fillText(ch, col.x, cy);
                }
            });
            ctx.restore();
        } else if (theme.fx === 'forge') {
            // Level 4: Concentric ASCII reactor waves + rising thermal embers
            ctx.save();
            const cx = 13.5 * TILE;
            const cy = 7.5 * TILE;
            for (let ring = 0; ring < 4; ring++) {
                const rad = ((tickCount * 1.1 + ring * 85) % 340) + 18;
                ctx.globalAlpha = Math.max(0, (1 - rad / 360) * 0.28);
                ctx.strokeStyle = ring % 2 === 0 ? theme.ascii : theme.asciiAlt;
                ctx.lineWidth = 1.6;
                ctx.beginPath();
                ctx.arc(cx, cy, rad, 0, Math.PI * 2);
                ctx.stroke();
            }
            ctx.font = '700 11px "Cascadia Mono", Consolas, monospace';
            ctx.textAlign = 'center';
            ctx.textBaseline = 'middle';
            const fChars = '~≈^*✦+·°';
            emberMotes.forEach((m, i) => {
                m.y = (m.y - m.v + LOGICAL_H) % LOGICAL_H;
                const drift = Math.sin(t + m.phase) * 5;
                ctx.globalAlpha = 0.20 + 0.22 * (0.5 + 0.5 * Math.sin(t * 2 + m.phase));
                ctx.fillStyle = i % 3 === 0 ? theme.asciiAlt : theme.ascii;
                ctx.fillText(fChars[i % fChars.length], m.x + drift, m.y);
            });
            ctx.restore();
        } else {
            // Level 5: Cryo-aurora ribbon + geometric ice constellation + drifting ASCII frost crystals
            ctx.save();
            const aurY = LOGICAL_H * 0.45 + Math.sin(t * 0.7) * 35;
            const aurGrad = ctx.createLinearGradient(0, aurY - 75, LOGICAL_W, aurY + 75);
            aurGrad.addColorStop(0, 'rgba(165, 180, 252, 0.04)');
            aurGrad.addColorStop(0.5, 'rgba(224, 242, 254, 0.16)');
            aurGrad.addColorStop(1, 'rgba(186, 230, 253, 0.04)');
            ctx.fillStyle = aurGrad;
            ctx.fillRect(0, aurY - 75, LOGICAL_W, 150);

            ctx.strokeStyle = theme.asciiAlt;
            ctx.lineWidth = 0.8;
            for (let i = 0; i < constellationNodes.length; i++) {
                const a = constellationNodes[i];
                const b = constellationNodes[(i + 3) % constellationNodes.length];
                if (Math.hypot(a.bx - b.bx, a.by - b.by) < 170) {
                    ctx.globalAlpha = 0.13 + 0.06 * Math.cos(t + i);
                    ctx.beginPath();
                    ctx.moveTo(a.bx, a.by);
                    ctx.lineTo(b.bx, b.by);
                    ctx.stroke();
                }
            }

            ctx.font = '600 10.5px "Cascadia Mono", Consolas, monospace';
            ctx.textAlign = 'center';
            ctx.textBaseline = 'middle';
            const cChars = '*❄✦·◦◇┼';
            emberMotes.forEach((m, i) => {
                m.y = (m.y + m.v * 0.75) % LOGICAL_H;
                const drift = Math.sin(t * 0.9 + m.phase) * 7;
                ctx.globalAlpha = 0.22 + 0.22 * (0.5 + 0.5 * Math.cos(t * 1.4 + m.phase));
                ctx.fillStyle = i % 3 === 0 ? theme.asciiAlt : theme.ascii;
                ctx.fillText(cChars[i % cChars.length], (m.x + drift + LOGICAL_W) % LOGICAL_W, m.y);
            });
            ctx.restore();
        }
    }

    function drawMaze() {
        const themeIdx = (level - 1) % LEVEL_THEMES.length;
        const theme = LEVEL_THEMES[themeIdx];
        if (wallCacheThemeIdx !== themeIdx || !wallCacheCanvas) {
            buildLevelCache(themeIdx);
        }

        // 1. Unique Animated ASCII Backdrop Layer
        drawAnimatedBackdrop(theme);

        // 2. Cached 2x Crisp PCB Walls, Blueprint Grid, and Double-Bevel Neon Rails
        ctx.drawImage(wallCacheCanvas, 0, 0, LOGICAL_W, LOGICAL_H);

        // 3. Animated Circuit Pulses & Breathing Solder Vias
        ctx.save();
        const t = tickCount;
        for (let i = 0; i < wallViaDots.length; i++) {
            const v = wallViaDots[i];
            const glow = 0.25 + 0.55 * (0.5 + 0.5 * Math.sin(t * 0.09 + v.phase));
            ctx.globalAlpha = glow;
            ctx.fillStyle = v.alt ? theme.pulseAlt : theme.pulse;
            ctx.beginPath();
            ctx.arc(v.x, v.y, 1.3, 0, Math.PI * 2);
            ctx.fill();
        }

        ctx.lineCap = 'round';
        for (let i = 0; i < circuitPulses.length; i++) {
            const p = circuitPulses[i];
            const prog = (t * p.speed + p.offset) % 1;
            const px = p.x1 + (p.x2 - p.x1) * prog;
            const py = p.y1 + (p.y2 - p.y1) * prog;
            const tail = 0.08;
            const tProg = Math.max(0, prog - tail);
            const tx = p.x1 + (p.x2 - p.x1) * tProg;
            const ty = p.y1 + (p.y2 - p.y1) * tProg;

            ctx.globalAlpha = 0.65;
            ctx.strokeStyle = p.alt ? theme.pulseAlt : theme.pulse;
            ctx.lineWidth = 1.6;
            ctx.beginPath();
            ctx.moveTo(tx, ty);
            ctx.lineTo(px, py);
            ctx.stroke();

            ctx.globalAlpha = 0.95;
            ctx.fillStyle = '#ffffff';
            ctx.beginPath();
            ctx.arc(px, py, 1.5, 0, Math.PI * 2);
            ctx.fill();
        }
        ctx.restore();

        // 4. Ghost Gate, Glowing Pellets, and Pulsing Energy Orbs
        const orbWave = 0.5 + 0.5 * Math.sin(t * 0.14);
        for (let r = 0; r < MAZE_ROWS; r++) {
            for (let c = 0; c < COLS; c++) {
                const cell = maze[r][c];
                const x = c * TILE;
                const y = r * TILE;
                if (cell === 5) {
                    ctx.fillStyle = theme.gate;
                    ctx.globalAlpha = 0.28 + orbWave * 0.18;
                    ctx.fillRect(x, y + TILE / 2 - 4, TILE, 8);
                    ctx.globalAlpha = 0.95;
                    ctx.fillRect(x, y + TILE / 2 - 1.5, TILE, 3);
                    ctx.globalAlpha = 1;
                } else if (cell === 0) {
                    const cx = x + TILE / 2;
                    const cy = y + TILE / 2;
                    ctx.fillStyle = theme.dotGlow;
                    ctx.beginPath();
                    ctx.arc(cx, cy, 5.2, 0, Math.PI * 2);
                    ctx.fill();
                    ctx.fillStyle = theme.dot;
                    ctx.beginPath();
                    ctx.arc(cx, cy, 2.3, 0, Math.PI * 2);
                    ctx.fill();
                } else if (cell === 3) {
                    const cx = x + TILE / 2;
                    const cy = y + TILE / 2;
                    const pulse = 5.0 + orbWave * 1.8;
                    ctx.fillStyle = 'rgba(255, 215, 0, 0.22)';
                    ctx.beginPath();
                    ctx.arc(cx, cy, pulse + 4.5, 0, Math.PI * 2);
                    ctx.fill();
                    ctx.strokeStyle = 'rgba(255, 215, 0, 0.55)';
                    ctx.lineWidth = 1.1;
                    ctx.beginPath();
                    ctx.arc(cx, cy, pulse + 2.2, 0, Math.PI * 2);
                    ctx.stroke();
                    ctx.fillStyle = '#ffd700';
                    ctx.beginPath();
                    ctx.arc(cx, cy, pulse, 0, Math.PI * 2);
                    ctx.fill();
                    ctx.fillStyle = '#fffbeb';
                    ctx.beginPath();
                    ctx.arc(cx - 1.4, cy - 1.4, pulse * 0.36, 0, Math.PI * 2);
                    ctx.fill();
                }
            }
        }
    }

    function getPacStyle() {
        const s = (window.__PACBROWSE_PLAYER && window.__PACBROWSE_PLAYER.pac_style) || {};
        return {
            color: /^#[0-9a-fA-F]{3,8}$/.test(s.color || '') ? s.color : '#ffd700',
            hat: s.hat || 'none',
            trail: s.trail || 'classic',
        };
    }

    function hexToRgba(hex, alpha) {
        let h = hex.replace('#', '');
        if (h.length === 3) h = h.split('').map(c => c + c).join('');
        const n = parseInt(h, 16);
        if (Number.isNaN(n)) return `rgba(255, 215, 0, ${alpha})`;
        const r = (n >> 16) & 255;
        const g = (n >> 8) & 255;
        const b = n & 255;
        return `rgba(${r}, ${g}, ${b}, ${alpha})`;
    }

    function drawPacAccessory(ctxRef, hat, radius, dir, facingX) {
        if (hat === 'none') return;
        ctxRef.save();
        if (dir.x < 0) {
            ctxRef.scale(-1, 1);
        } else if (dir.y !== 0) {
            ctxRef.rotate(dir.angle);
            if (facingX < 0) {
                ctxRef.scale(1, -1);
            }
        }

        if (hat === 'crown') {
            ctxRef.save();
            ctxRef.fillStyle = '#fbbf24';
            ctxRef.strokeStyle = '#92400e';
            ctxRef.lineWidth = 1;
            ctxRef.beginPath();
            ctxRef.moveTo(-radius * 0.55, -radius * 0.85);
            ctxRef.lineTo(-radius * 0.35, -radius * 1.45);
            ctxRef.lineTo(0, -radius * 1.05);
            ctxRef.lineTo(radius * 0.35, -radius * 1.45);
            ctxRef.lineTo(radius * 0.55, -radius * 0.85);
            ctxRef.closePath();
            ctxRef.fill();
            ctxRef.stroke();
            ctxRef.restore();
        } else if (hat === 'shades') {
            ctxRef.save();
            // Temple arm
            ctxRef.strokeStyle = '#0f172a';
            ctxRef.lineWidth = 2;
            ctxRef.beginPath();
            ctxRef.moveTo(-radius * 0.62, -radius * 0.45);
            ctxRef.lineTo(-radius * 0.05, -radius * 0.45);
            ctxRef.stroke();
            // Sleek angular lens
            ctxRef.fillStyle = '#090d16';
            ctxRef.strokeStyle = '#38bdf8';
            ctxRef.lineWidth = 1.2;
            ctxRef.beginPath();
            ctxRef.moveTo(-radius * 0.08, -radius * 0.62);
            ctxRef.lineTo(radius * 0.88, -radius * 0.62);
            ctxRef.lineTo(radius * 0.78, -radius * 0.2);
            ctxRef.lineTo(radius * 0.02, -radius * 0.2);
            ctxRef.closePath();
            ctxRef.fill();
            ctxRef.stroke();
            // Diagonal lens glare
            ctxRef.strokeStyle = 'rgba(255, 255, 255, 0.75)';
            ctxRef.lineWidth = 1.3;
            ctxRef.beginPath();
            ctxRef.moveTo(radius * 0.16, -radius * 0.56);
            ctxRef.lineTo(radius * 0.04, -radius * 0.26);
            ctxRef.moveTo(radius * 0.36, -radius * 0.56);
            ctxRef.lineTo(radius * 0.24, -radius * 0.26);
            ctxRef.stroke();
            ctxRef.restore();
        } else if (hat === 'bow') {
            ctxRef.save();
            ctxRef.fillStyle = '#f43f5e';
            ctxRef.beginPath();
            ctxRef.moveTo(-radius * 0.1, -radius * 0.95);
            ctxRef.lineTo(-radius * 0.55, -radius * 1.3);
            ctxRef.lineTo(-radius * 0.48, -radius * 0.72);
            ctxRef.closePath();
            ctxRef.moveTo(-radius * 0.1, -radius * 0.95);
            ctxRef.lineTo(radius * 0.35, -radius * 1.3);
            ctxRef.lineTo(radius * 0.28, -radius * 0.72);
            ctxRef.closePath();
            ctxRef.fill();
            ctxRef.fillStyle = '#fda4af';
            ctxRef.beginPath();
            ctxRef.arc(-radius * 0.1, -radius * 0.95, radius * 0.16, 0, Math.PI * 2);
            ctxRef.fill();
            ctxRef.restore();
        } else if (hat === 'halo') {
            ctxRef.save();
            ctxRef.strokeStyle = '#fef08a';
            ctxRef.lineWidth = 2;
            ctxRef.shadowColor = '#fef08a';
            ctxRef.shadowBlur = 6;
            ctxRef.beginPath();
            ctxRef.ellipse(0, -radius * 1.25, radius * 0.65, radius * 0.22, 0, 0, Math.PI * 2);
            ctxRef.stroke();
            ctxRef.restore();
        } else if (hat === 'headphones') {
            ctxRef.save();
            const ex = -radius * 0.22;
            const ey = -radius * 0.05;
            // Vertical-curving headband connected directly into the top of the earcup
            ctxRef.lineCap = 'round';
            ctxRef.strokeStyle = '#0f172a';
            ctxRef.lineWidth = 3.2;
            ctxRef.beginPath();
            ctxRef.moveTo(ex, ey - radius * 0.28);
            ctxRef.quadraticCurveTo(ex - radius * 0.02, -radius * 1.08, radius * 0.14, -radius * 1.06);
            ctxRef.stroke();
            ctxRef.strokeStyle = '#38bdf8';
            ctxRef.lineWidth = 1.5;
            ctxRef.beginPath();
            ctxRef.moveTo(ex, ey - radius * 0.28);
            ctxRef.quadraticCurveTo(ex - radius * 0.02, -radius * 1.08, radius * 0.14, -radius * 1.06);
            ctxRef.stroke();
            // Rounded DJ earcup
            ctxRef.fillStyle = '#0f172a';
            ctxRef.strokeStyle = '#22d3ee';
            ctxRef.lineWidth = 1.4;
            ctxRef.beginPath();
            ctxRef.ellipse(ex, ey, radius * 0.27, radius * 0.36, 0, 0, Math.PI * 2);
            ctxRef.fill();
            ctxRef.stroke();
            ctxRef.fillStyle = '#38bdf8';
            ctxRef.beginPath();
            ctxRef.ellipse(ex, ey, radius * 0.12, radius * 0.18, 0, 0, Math.PI * 2);
            ctxRef.fill();
            ctxRef.restore();
        }
        ctxRef.restore();
    }

    // Pre-rendered glow halos: ctx.shadowBlur is one of the most expensive canvas
    // operations on WebView GPUs, so each (color, radius, blur) combination is
    // rendered once into an offscreen sprite and blitted afterwards instead.
    const glowSprites = new Map();
    function getGlowSprite(color, radius, blur) {
        const key = `${color}|${radius}|${blur}`;
        let sprite = glowSprites.get(key);
        if (sprite) return sprite;
        const pad = blur * 2;
        const size = Math.max(2, Math.ceil((radius + pad) * 2));
        const cv = document.createElement('canvas');
        cv.width = size;
        cv.height = size;
        const g = cv.getContext('2d');
        g.translate(size / 2, size / 2);
        g.fillStyle = color;
        g.shadowColor = color;
        g.shadowBlur = blur;
        g.beginPath();
        g.arc(0, 0, radius, 0, Math.PI * 2);
        g.fill();
        glowSprites.set(key, cv);
        return cv;
    }
    function drawGlow(x, y, color, radius, blur, alpha = 1) {
        const sprite = getGlowSprite(color, radius, blur);
        const half = sprite.width / 2;
        if (alpha < 1) {
            const prev = ctx.globalAlpha;
            ctx.globalAlpha = prev * Math.max(0, alpha);
            ctx.drawImage(sprite, x - half, y - half);
            ctx.globalAlpha = prev;
        } else {
            ctx.drawImage(sprite, x - half, y - half);
        }
    }

    // Pac-Man is baked into one sprite (glow + body) so the mouth wedge stays
    // transparent and the board shows through, instead of the glow disc filling
    // it. Cached per color, radius, mouth-angle bucket and device pixel ratio.
    const pacSprites = new Map();
    function getPacSprite(bodyColor, glowColor, radius, mouth) {
        const step = Math.PI / 48;
        const bucket = Math.round(mouth / step);
        const key = `${bodyColor}|${glowColor}|${radius}|${bucket}|${dpr}`;
        let sprite = pacSprites.get(key);
        if (sprite) return sprite;
        const blur = 14;
        const pad = blur * 2;
        const size = Math.max(2, Math.ceil((radius + pad) * 2));
        const cv = document.createElement('canvas');
        cv.width = Math.ceil(size * dpr);
        cv.height = Math.ceil(size * dpr);
        const g = cv.getContext('2d');
        g.scale(dpr, dpr);
        g.translate(size / 2, size / 2);
        const m = bucket * step;
        g.fillStyle = bodyColor;
        g.shadowColor = glowColor;
        g.shadowBlur = blur;
        g.beginPath();
        g.moveTo(0, 0);
        g.arc(0, 0, radius, m, Math.PI * 2 - m);
        g.closePath();
        g.fill();
        sprite = { cv, size };
        pacSprites.set(key, sprite);
        return sprite;
    }

    function drawPacman() {
        const pacStyle = getPacStyle();
        trail = trail.filter(t => t.life > 0);
        if (pacStyle.trail !== 'none') {
            trail.forEach((t, idx) => {
                const lifeRatio = t.life / 24;
                const alpha = lifeRatio * 0.55;
                if (pacStyle.trail === 'sparkle') {
                    const twinkle = 0.68 + 0.32 * Math.sin(tickCount * 0.35 + idx * 1.7);
                    const sr = TILE * 0.34 * twinkle * (lifeRatio + 0.4);
                    const syOff = Math.sin(idx * 2.3) * 4.2;
                    drawGlow(t.x, t.y + syOff, '#fef08a', sr * 0.55, 10, Math.min(1, alpha * 1.9));
                    ctx.save();
                    ctx.translate(t.x, t.y + syOff);
                    ctx.rotate(tickCount * 0.08 + idx);
                    ctx.fillStyle = idx % 2 === 0
                        ? `rgba(254, 240, 138, ${Math.min(1, alpha * 1.9)})`
                        : `rgba(125, 211, 252, ${Math.min(1, alpha * 1.9)})`;
                    ctx.beginPath();
                    for (let p = 0; p < 4; p++) {
                        const ang = (p * Math.PI) / 2;
                        ctx.lineTo(Math.cos(ang) * sr, Math.sin(ang) * sr);
                        ctx.lineTo(Math.cos(ang + Math.PI / 4) * (sr * 0.28), Math.sin(ang + Math.PI / 4) * (sr * 0.28));
                    }
                    ctx.closePath();
                    ctx.fill();
                    ctx.restore();
                } else {
                    const hue = Math.round(((tickCount * 12 + idx * 24) % 360) / 15) * 15;
                    const glowCol = pacStyle.trail === 'rainbow' ? `hsl(${hue}, 95%, 62%)` : pacStyle.color;
                    const fill = pacStyle.trail === 'rainbow'
                        ? `hsla(${hue}, 95%, 62%, ${alpha})`
                        : hexToRgba(pacStyle.color, alpha);
                    const trailR = TILE * (0.22 + lifeRatio * 0.2);
                    drawGlow(t.x, t.y, glowCol, trailR, 10, alpha);
                    ctx.save();
                    ctx.fillStyle = fill;
                    ctx.beginPath();
                    ctx.arc(t.x, t.y, trailR, 0, Math.PI * 2);
                    ctx.fill();
                    ctx.restore();
                }
            });
        }

        const radius = TILE * 0.44;
        const pacSprite = getPacSprite(pacStyle.color, hexToRgba(pacStyle.color, 0.7), radius, pacman.mouth);
        ctx.save();
        ctx.translate(pacman.x, pacman.y);
        ctx.rotate(pacman.dir.angle);
        ctx.drawImage(pacSprite.cv, -pacSprite.size / 2, -pacSprite.size / 2, pacSprite.size, pacSprite.size);
        ctx.restore();

        if (pacman.dir.x !== 0) {
            pacman.facingX = pacman.dir.x > 0 ? 1 : -1;
        }
        // Draw accessory rotating with Pac (mirrored horizontally when facing left, never upside down)
        ctx.save();
        ctx.translate(pacman.x, pacman.y);
        drawPacAccessory(ctx, pacStyle.hat, radius, pacman.dir, pacman.facingX);
        ctx.restore();
    }

    function drawGhost(g) {
        const r = TILE * 0.42;
        const x = g.x;
        const y = g.y;
        const isFright = frightTimer > 0 && !g.eaten;
        const flashWhite = isFright && frightTimer < 90 && Math.floor(tickCount / 8) % 2 === 0;

        if (!g.eaten) {
            drawGlow(x, y - 2, isFright ? '#3b82f6' : g.color, r, 9);
            ctx.fillStyle = isFright ? (flashWhite ? '#f8fafc' : '#2563eb') : g.color;
            ctx.beginPath();
            ctx.arc(x, y - 2, r, Math.PI, 0, false);
            ctx.lineTo(x + r, y + r - 1);
            const wave = Math.sin(tickCount * 0.28 + x * 0.1) * 2.2;
            ctx.lineTo(x + r * 0.5, y + r - 4 + wave);
            ctx.lineTo(x, y + r - 1);
            ctx.lineTo(x - r * 0.5, y + r - 4 - wave);
            ctx.lineTo(x - r, y + r - 1);
            ctx.closePath();
            ctx.fill();
        }

        const ex = g.dir.x * 2.1;
        const ey = g.dir.y * 2.1;
        [-3.8, 3.8].forEach(ox => {
            ctx.fillStyle = '#fff';
            ctx.beginPath();
            ctx.arc(x + ox, y - 3, 3.3, 0, Math.PI * 2);
            ctx.fill();
            ctx.fillStyle = isFright && !g.eaten ? '#ef4444' : '#0f172a';
            ctx.beginPath();
            ctx.arc(x + ox + ex * 0.6, y - 3 + ey * 0.6, 1.6, 0, Math.PI * 2);
            ctx.fill();
        });
    }

    function draw() {
        ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
        ctx.clearRect(0, 0, canvas.width, canvas.height);
        ctx.setTransform(renderScale * dpr, 0, 0, renderScale * dpr, 0, 0);

        drawMaze();

        if (fruit) {
            ctx.font = '18px sans-serif';
            ctx.textAlign = 'center';
            ctx.textBaseline = 'middle';
            ctx.fillText(fruit.icon, fruit.x, fruit.y);
        }

        drawPacman();
        ghosts.forEach(drawGhost);

        particles = particles.filter(p => p.life > 0);
        particles.forEach(p => {
            ctx.globalAlpha = p.life / p.maxLife;
            ctx.fillStyle = p.color;
            ctx.beginPath();
            ctx.arc(p.x, p.y, p.size, 0, Math.PI * 2);
            ctx.fill();
        });
        ctx.globalAlpha = 1;

        popups = popups.filter(p => p.timer > 0);
        popups.forEach(p => {
            ctx.fillStyle = '#38bdf8';
            ctx.font = 'bold 13px monospace';
            ctx.textAlign = 'center';
            ctx.fillText(p.text, p.x, p.y);
        });

        if (state === 'ready') {
            ctx.fillStyle = '#ffd700';
            ctx.font = 'bold 18px monospace';
            ctx.textAlign = 'center';
            ctx.shadowColor = '#ffd700';
            ctx.shadowBlur = 12;
            ctx.fillText(`LEVEL ${level} • ${getTheme().name}`, LOGICAL_W / 2, 10 * TILE + 4);
            ctx.font = 'bold 14px monospace';
            ctx.fillText('READY!', LOGICAL_W / 2, 10 * TILE + 24);
            ctx.shadowBlur = 0;
        }
    }

    function stepEffects() {
        trail.forEach(t => t.life--);
        particles.forEach(p => {
            p.x += p.vx;
            p.y += p.vy;
            p.life--;
        });
        popups.forEach(p => {
            p.y -= 0.45;
            p.timer--;
        });
    }

    let lastTime = 0;
    let accumulator = 0;
    let pacRafId = null;
    let androidPaused = false;

    function syncBackgroundAudio() {
        if (state !== 'playing' || audio.muted || document.hidden || androidPaused || (hasLanding && !isArcadeOnly() && window.__pacbrowseWorkMode)) {
            audio.updateLoop(null);
            return;
        }
        if (ghosts.some(g => g.eaten)) {
            audio.updateLoop('eyes');
        } else if (frightTimer > 0) {
            audio.updateLoop('fright');
        } else {
            const frac = dotsLeft / totalDots;
            const siren = frac > 0.78 ? 'siren0'
                : frac > 0.56 ? 'siren1'
                : frac > 0.36 ? 'siren2'
                : frac > 0.16 ? 'siren3'
                : 'siren4';
            audio.updateLoop(siren);
        }
    }

    function loop(now) {
        if ((hasLanding && !isArcadeOnly() && window.__pacbrowseWorkMode) || androidPaused || document.hidden || !isMyGame()) {
            audio.stopLoop();
            pacRafId = null;
            return;
        }
        if (!lastTime) lastTime = now;
        const delta = Math.min(100, now - lastTime);
        lastTime = now;
        accumulator += delta;

        while (accumulator >= FIXED_STEP_MS) {
            tickCount++;
            if (state === 'ready') {
                readyTimer--;
                if (readyTimer <= 0) state = 'playing';
            } else if (state === 'playing' || state === 'attract') {
                updatePacman();
                if (state === 'playing' || state === 'attract') updateGhosts();
            }
            stepEffects();
            accumulator -= FIXED_STEP_MS;
        }
        syncBackgroundAudio();
        draw();
        pacRafId = requestAnimationFrame(loop);
    }

    window.__pauseForBrowse = function() {
        androidPaused = true;
        closeMixerPop();
        audio.stopAll();
        if (state === 'playing' || state === 'ready') {
            state = 'paused';
            showOverlay('PAUSED', 'Tap Resume to keep playing or switch back to Browse Mode', 'Resume', true);
            if (btnPause) btnPause.textContent = '▶ Resume';
        }
        if (pacRafId !== null) {
            cancelAnimationFrame(pacRafId);
            pacRafId = null;
        }
    };

    window.__enterAndroidArcade = function() {
        androidPaused = false;
        resizeCanvas();
        if (state === 'attract' && overlay && overlay.classList.contains('hidden')) {
            showOverlay('PAC-MAN', 'Swipe anywhere or tap Play to start!', '▶ Play', false);
        }
        if (pacRafId === null && !document.hidden) {
            lastTime = 0;
            pacRafId = requestAnimationFrame(loop);
        }
    };

    window.__setPacWorkMode = function(on) {
        if (!hasLanding || isArcadeOnly() || !isMyGame()) return;
        if (on) {
            audio.stopAll();
            if (document.body.classList.contains('game-active')) {
                exitToLanding();
            }
            if (pacRafId !== null) {
                cancelAnimationFrame(pacRafId);
                pacRafId = null;
            }
        } else {
            resizeCanvas();
            audio.preload();
            if (pacRafId === null) {
                lastTime = 0;
                pacRafId = requestAnimationFrame(loop);
            }
        }
    };

    function setDir(d) {
        if (hasLanding && !isArcadeOnly() && window.__pacbrowseWorkMode) return;
        if (state === 'idle' || state === 'attract') startNewGame();
        if (state === 'playing' || state === 'ready') pacman.nextDir = d;
    }

    window.addEventListener('keydown', (e) => {
        if (!isMyGame()) return;
        if (hasLanding && !isArcadeOnly() && window.__pacbrowseWorkMode) return;
        const activeTag = document.activeElement && document.activeElement.tagName;
        if (activeTag === 'INPUT' || activeTag === 'TEXTAREA') {
            if ((state === 'paused' || state === 'playing' || state === 'ready') && (e.key === 'Escape' || (state === 'paused' && e.key === 'ArrowDown'))) {
                e.preventDefault();
                document.activeElement.blur();
                stageWrap.focus();
                updatePauseMenuSelection();
            }
            return;
        }

        if (state === 'paused') {
            if (e.key === 'ArrowUp') {
                e.preventDefault();
                const inp = document.getElementById('pause-search-input');
                if (inp) {
                    inp.focus();
                    inp.select();
                }
                return;
            }
            if (e.key === 'ArrowLeft' || e.key === 'ArrowRight' || e.key === 'ArrowDown') {
                e.preventDefault();
                const btns = getVisiblePauseButtons();
                if (btns.length > 1) {
                    const delta = e.key === 'ArrowLeft' ? -1 : 1;
                    pauseMenuIdx = (pauseMenuIdx + delta + btns.length) % btns.length;
                    updatePauseMenuSelection();
                }
                return;
            }
            if (e.key === 'Enter') {
                e.preventDefault();
                const btns = getVisiblePauseButtons();
                const activeBtn = btns[pauseMenuIdx] || overlayBtn;
                if (activeBtn === btnExit) {
                    exitToLanding();
                } else if (activeBtn === btnOverlayCustomize && window.__openPacModal) {
                    window.__openPacModal();
                } else {
                    togglePause();
                }
                return;
            }
        }

        if (state === 'gameover' && e.key === 'Enter') {
            e.preventDefault();
            startNewGame();
            return;
        }

        switch (e.key) {
            case 'ArrowLeft':  case 'a': case 'A': e.preventDefault(); setDir(DIRS.LEFT); break;
            case 'ArrowRight': case 'd': case 'D': e.preventDefault(); setDir(DIRS.RIGHT); break;
            case 'ArrowUp':    case 'w': case 'W': e.preventDefault(); setDir(DIRS.UP); break;
            case 'ArrowDown':  case 's': case 'S': e.preventDefault(); setDir(DIRS.DOWN); break;
            case ' ':
                e.preventDefault();
                if (state === 'attract' || state === 'idle') startNewGame();
                else togglePause();
                break;
            case 'p': case 'P': e.preventDefault(); togglePause(); break;
            case 'r': case 'R': e.preventDefault(); startNewGame(); break;
            case 'm': case 'M': e.preventDefault(); toggleMute(); break;
            case 'Escape':
                if (mixerPop && mixerPop.classList.contains('visible')) {
                    e.preventDefault();
                    closeMixerPop();
                    stageWrap.focus();
                } else if (state === 'playing' || state === 'ready' || state === 'paused') {
                    e.preventDefault();
                    togglePause();
                }
                break;
        }
    }, true);

    const soundWrap = document.getElementById('pac-sound-wrap');
    const mixerPop = document.getElementById('pac-mixer-pop');
    const crtWrap = document.getElementById('pac-crt-wrap');
    const crtPop = document.getElementById('pac-crt-pop');
    const turboWrap = document.getElementById('pac-turbo-wrap');
    const turboPop = document.getElementById('pac-turbo-pop');
    const mixerResetBtn = document.getElementById('pac-mixer-reset');
    const mixerMuteAllBtn = document.getElementById('pac-mixer-mute-all');
    const mixerSliders = {
        master: document.getElementById('pac-vol-master'),
        sfx: document.getElementById('pac-vol-sfx'),
        sirens: document.getElementById('pac-vol-sirens'),
        jingles: document.getElementById('pac-vol-jingles'),
    };
    const mixerVals = {
        master: document.getElementById('pac-val-master'),
        sfx: document.getElementById('pac-val-sfx'),
        sirens: document.getElementById('pac-val-sirens'),
        jingles: document.getElementById('pac-val-jingles'),
    };

    function closeMixerPop(exceptPop = null) {
        [mixerPop, crtPop, turboPop].forEach((p) => {
            if (p && p !== exceptPop) p.classList.remove('visible');
        });
    }

    function syncMixerUI() {
        const masterPct = Math.round(audio.mixer.master * 100);
        const isMuted = audio.muted || masterPct === 0;
        if (btnMute) {
            btnMute.textContent = audio.muted ? '🔇 Muted ▾' : (masterPct === 0 ? '🔇 0% ▾' : `🔊 ${masterPct}% ▾`);
            btnMute.classList.toggle('active', !isMuted);
        }
        if (mixerMuteAllBtn) {
            mixerMuteAllBtn.textContent = audio.muted ? 'Unmute' : 'Mute';
            mixerMuteAllBtn.classList.toggle('is-muted', audio.muted);
        }
        ['master', 'sfx', 'sirens', 'jingles'].forEach(ch => {
            const pct = Math.round(audio.mixer[ch] * 100);
            if (mixerSliders[ch]) mixerSliders[ch].value = String(pct);
            if (mixerVals[ch]) mixerVals[ch].textContent = `${pct}%`;
            const row = document.querySelector(`[data-ch-row="${ch}"]`);
            if (row) {
                const chMuted = ch === 'master' ? audio.muted : (audio.muted || audio.mixer.chMuted[ch]);
                row.classList.toggle('is-muted', chMuted);
            }
        });
    }

    function toggleMute() {
        audio.muted = !audio.muted;
        if (audio.muted) {
            audio.stopAll();
        } else {
            audio.preload();
        }
        audio.applyMixerGains();
        audio.saveMixer();
        syncMixerUI();
    }

    [mixerPop, crtPop, turboPop].forEach((p) => {
        if (p) p.addEventListener('click', (e) => e.stopPropagation());
    });
    if (mixerMuteAllBtn) {
        mixerMuteAllBtn.addEventListener('click', () => {
            toggleMute();
        });
    }
    if (mixerResetBtn) {
        mixerResetBtn.addEventListener('click', () => {
            audio.muted = false;
            audio.mixer = { ...DEFAULT_MIXER, chMuted: { ...DEFAULT_MIXER.chMuted } };
            audio.preload();
            audio.applyMixerGains();
            audio.saveMixer();
            syncMixerUI();
        });
    }
    ['master', 'sfx', 'sirens', 'jingles'].forEach(ch => {
        const sl = mixerSliders[ch];
        if (!sl) return;
        sl.addEventListener('input', () => {
            const val = Math.max(0, Math.min(1, Number(sl.value) / 100));
            audio.mixer[ch] = val;
            if (ch === 'master' && val > 0 && audio.muted) {
                audio.muted = false;
                audio.preload();
            } else if (ch !== 'master' && val > 0 && audio.mixer.chMuted[ch]) {
                audio.mixer.chMuted[ch] = false;
            }
            audio.applyMixerGains();
            audio.saveMixer();
            syncMixerUI();
        });
    });
    document.querySelectorAll('[data-ch-mute]').forEach(btn => {
        btn.addEventListener('click', () => {
            const ch = btn.getAttribute('data-ch-mute');
            if (ch === 'master') {
                toggleMute();
                return;
            }
            audio.mixer.chMuted[ch] = !audio.mixer.chMuted[ch];
            audio.applyMixerGains();
            audio.saveMixer();
            syncMixerUI();
        });
    });
    document.addEventListener('click', (e) => {
        const insideAny = [soundWrap, crtWrap, turboWrap].some(w => w && w.contains(e.target));
        if (!insideAny) closeMixerPop();
    });
    syncMixerUI();

    if (stageWrap) {
        stageWrap.addEventListener('mouseenter', () => audio.preload(), { once: true });
        stageWrap.addEventListener('click', (e) => {
            if (!isMyGame()) return;
            closeMixerPop();
            stageWrap.focus();
            if (isArcadeOnly() && e.target && e.target.closest && e.target.closest('.pacman-overlay')) return;
            if (isArcadeOnly() && state === 'gameover') return;
            if (state === 'idle' || state === 'attract' || state === 'gameover') {
                startNewGame();
            }
        });
        let swipeStart = null;
        let swipeFired = false;
        const SWIPE_EXCLUDE = '.center-card, #dpad, .floating-dpad, .arcade-joystick, .hud, .active-topbar, .modal, .pac-modal-backdrop, .mixer-pop, .pac-mixer-pop, .pacman-overlay, .arcade-btn, button, input, a';
        stageWrap.addEventListener('touchstart', (e) => {
            if (!isMyGame()) return;
            audio.preload();
            if (e.touches.length !== 1) return;
            const target = e.target;
            if (target && target.closest && target.closest(SWIPE_EXCLUDE)) {
                swipeStart = null;
                swipeFired = false;
                return;
            }
            const t = e.touches[0];
            swipeStart = { x: t.clientX, y: t.clientY };
            swipeFired = false;
        }, { passive: true });
        stageWrap.addEventListener('touchmove', (e) => {
            if (!swipeStart || e.touches.length !== 1) return;
            const t = e.touches[0];
            const dx = t.clientX - swipeStart.x;
            const dy = t.clientY - swipeStart.y;
            if (Math.hypot(dx, dy) < 18) return;
            if (state === 'gameover' || state === 'paused') return;
            if (state === 'idle' || state === 'attract') {
                startNewGame();
            }
            if (Math.abs(dx) > Math.abs(dy)) {
                setDir(dx > 0 ? DIRS.RIGHT : DIRS.LEFT);
            } else {
                setDir(dy > 0 ? DIRS.DOWN : DIRS.UP);
            }
            swipeStart = { x: t.clientX, y: t.clientY };
            swipeFired = true;
        }, { passive: true });
        stageWrap.addEventListener('touchend', (e) => {
            if (!swipeStart || !e.changedTouches.length) return;
            const t = e.changedTouches[0];
            const dx = t.clientX - swipeStart.x;
            const dy = t.clientY - swipeStart.y;
            const alreadyFired = swipeFired;
            swipeStart = null;
            swipeFired = false;
            if (alreadyFired || Math.hypot(dx, dy) < 18) return;
            if (state === 'gameover' || state === 'paused') return;
            if (state === 'idle' || state === 'attract') {
                startNewGame();
            }
            if (Math.abs(dx) > Math.abs(dy)) {
                setDir(dx > 0 ? DIRS.RIGHT : DIRS.LEFT);
            } else {
                setDir(dy > 0 ? DIRS.DOWN : DIRS.UP);
            }
        }, { passive: true });
        stageWrap.addEventListener('touchcancel', () => {
            swipeStart = null;
            swipeFired = false;
        }, { passive: true });
    }
    if (launchPlayBtn) {
        launchPlayBtn.addEventListener('mouseenter', () => audio.preload(), { once: true });
        launchPlayBtn.addEventListener('click', (e) => {
            if (!isMyGame()) return;
            e.stopPropagation();
            startNewGame();
        });
    }
    if (overlayBtn) {
        overlayBtn.addEventListener('click', (e) => {
            if (!isMyGame()) return;
            e.stopPropagation();
            if (state === 'paused') togglePause();
            else startNewGame();
        });
    }
    if (btnPause) btnPause.addEventListener('click', () => { if (isMyGame()) togglePause(); });
    if (btnRestart) btnRestart.addEventListener('click', () => { if (isMyGame()) startNewGame(); });
    if (btnMute) btnMute.addEventListener('click', (e) => {
        e.stopPropagation();
        if (mixerPop) {
            closeMixerPop(mixerPop);
            const open = mixerPop.classList.toggle('visible');
            if (open) syncMixerUI();
        } else {
            toggleMute();
        }
    });

    function bindStrengthControl({
        sliders,
        vals,
        button,
        icon,
        presetAttr,
        getVal,
        onApply,
    }) {
        const sync = () => {
            const pct = Math.round(getVal());
            sliders.forEach(s => { if (s) s.value = String(pct); });
            vals.forEach(v => { if (v) v.textContent = `${pct}%`; });
            if (button) {
                button.textContent = `${icon} ${pct}% ▾`;
                button.classList.toggle('active', pct > 0);
            }
            document.querySelectorAll(`[${presetAttr}]`).forEach(btn => {
                btn.classList.toggle('active', Number(btn.getAttribute(presetAttr)) === pct);
            });
        };
        sliders.forEach(s => {
            if (!s) return;
            s.addEventListener('click', (e) => e.stopPropagation());
            s.addEventListener('input', () => {
                onApply(Number(s.value), true);
                sync();
            });
        });
        document.querySelectorAll(`[${presetAttr}]`).forEach(btn => {
            btn.addEventListener('click', (e) => {
                e.stopPropagation();
                onApply(Number(btn.getAttribute(presetAttr)), true);
                sync();
            });
        });
        sync();
        return sync;
    }

    const applyCrtStrength = (pct, persistIpc = false) => {
        const clamped = Math.max(0, Math.min(100, Math.round(Number(pct) || 0)));
        crtStrength = clamped;
        const on = clamped > 0;
        document.documentElement.style.setProperty('--crt-strength', String(clamped / 100));
        if (stageWrap) stageWrap.classList.toggle('crt', on);
        document.documentElement.classList.toggle('no-crt', !on);
        if (on) {
            try { localStorage.setItem(CRT_STRENGTH_KEY, String(clamped)); } catch (_) {}
        }
        if (persistIpc && hasLanding && window.ipc && window.ipc.postMessage) {
            window.ipc.postMessage(JSON.stringify({ type: 'set_crt', enabled: on }));
        }
    };

    const crtSyncUi = bindStrengthControl({
        sliders: [document.getElementById('pac-crt-slider'), document.getElementById('pac-ov-crt-slider')],
        vals: [document.getElementById('pac-val-crt'), document.getElementById('pac-ov-val-crt')],
        button: btnCrt,
        icon: '📺',
        presetAttr: 'data-crt-preset',
        getVal: () => crtStrength,
        onApply: (v, persist) => applyCrtStrength(v, persist),
    });
    applyCrtStrength(crtStrength, false);

    const syncCrtUi = (enabled) => {
        const on = enabled !== false;
        let next = 0;
        if (on) {
            const stored = Number(localStorage.getItem(CRT_STRENGTH_KEY));
            next = crtStrength > 0 ? crtStrength : (Number.isFinite(stored) && stored > 0 ? Math.min(100, stored) : 100);
        }
        applyCrtStrength(next, false);
        crtSyncUi();
    };
    window.__syncPacCrt = syncCrtUi;
    window.__cyclePacCrt = () => {
        const next = crtStrength >= 100 ? 50 : (crtStrength > 0 ? 0 : 100);
        applyCrtStrength(next, true);
        crtSyncUi();
    };
    if (btnCrt) btnCrt.addEventListener('click', (e) => {
        e.stopPropagation();
        if (crtPop) {
            closeMixerPop(crtPop);
            crtPop.classList.toggle('visible');
        } else {
            window.__cyclePacCrt();
        }
    });

    const applyTurboStrength = (pct) => {
        const clamped = Math.max(0, Math.min(100, Math.round(Number(pct) || 0)));
        turboStrength = clamped;
        try { localStorage.setItem(TURBO_STRENGTH_KEY, String(clamped)); } catch (_) {}
        pacman.speed = getPacSpeed();
        const base = getGhostBaseSpeed();
        ghosts.forEach(g => {
            g.speed = Math.min(base + 0.45, base + (level - 1) * 0.06);
        });
    };

    const turboSyncUi = bindStrengthControl({
        sliders: [document.getElementById('pac-turbo-slider'), document.getElementById('pac-ov-turbo-slider')],
        vals: [document.getElementById('pac-val-turbo'), document.getElementById('pac-ov-val-turbo')],
        button: btnTurbo,
        icon: '⚡',
        presetAttr: 'data-turbo-preset',
        getVal: () => turboStrength,
        onApply: (v) => applyTurboStrength(v),
    });
    window.__cyclePacTurbo = () => {
        const next = turboStrength === 0 ? 50 : (turboStrength < 100 ? 100 : 0);
        applyTurboStrength(next);
        turboSyncUi();
    };
    if (btnTurbo) btnTurbo.addEventListener('click', (e) => {
        e.stopPropagation();
        if (turboPop) {
            closeMixerPop(turboPop);
            turboPop.classList.toggle('visible');
        } else {
            window.__cyclePacTurbo();
        }
    });
    if (pauseSearchForm) {
        pauseSearchForm.addEventListener('click', (e) => e.stopPropagation());
    }
    if (btnExit) {
        btnExit.addEventListener('click', (e) => {
            if (!isMyGame()) return;
            e.stopPropagation();
            exitToLanding();
        });
    }
    if (btnOverlayCustomize) {
        btnOverlayCustomize.addEventListener('click', (e) => {
            e.stopPropagation();
            if (window.__openPacModal) window.__openPacModal();
        });
    }
    if (btnDpadToggle) {
        const DPAD_KEY = 'pacbrowse_android_dpad';
        const syncDpadPref = (visible) => {
            document.body.classList.toggle('dpad-hidden', !visible);
            btnDpadToggle.classList.toggle('active', visible);
            requestAnimationFrame(resizeCanvas);
        };
        let dpadVisible = true;
        try {
            dpadVisible = localStorage.getItem(DPAD_KEY) !== '0';
        } catch (_) {}
        syncDpadPref(dpadVisible);
        btnDpadToggle.addEventListener('click', (e) => {
            e.stopPropagation();
            dpadVisible = document.body.classList.contains('dpad-hidden');
            syncDpadPref(dpadVisible);
            try { localStorage.setItem(DPAD_KEY, dpadVisible ? '1' : '0'); } catch (_) {}
        });
    }

    const searchInput = document.getElementById('google-search-input');
    if (searchInput) {
        searchInput.addEventListener('focus', () => {
            if (state === 'playing') togglePause();
        });
    }

    document.querySelectorAll('[data-dir]').forEach(btn => {
        let lastPointerTrigger = 0;
        const triggerDir = (e) => {
            if (!isMyGame()) return;
            e.stopPropagation();
            const d = btn.getAttribute('data-dir');
            if (d === 'left') setDir(DIRS.LEFT);
            if (d === 'right') setDir(DIRS.RIGHT);
            if (d === 'up') setDir(DIRS.UP);
            if (d === 'down') setDir(DIRS.DOWN);
            stageWrap.focus();
        };
        btn.addEventListener('pointerdown', (e) => {
            e.preventDefault();
            lastPointerTrigger = Date.now();
            btn.classList.add('pressed');
            triggerDir(e);
        });
        const releaseBtn = () => btn.classList.remove('pressed');
        btn.addEventListener('pointerup', releaseBtn);
        btn.addEventListener('pointercancel', releaseBtn);
        btn.addEventListener('pointerleave', releaseBtn);
        btn.addEventListener('click', (e) => {
            if (Date.now() - lastPointerTrigger < 450) {
                e.stopPropagation();
                return;
            }
            triggerDir(e);
        });
    });

    const JOY_DIR_CLASSES = ['dir-up', 'dir-down', 'dir-left', 'dir-right'];
    document.querySelectorAll('.arcade-joystick').forEach(joy => {
        const base = joy.querySelector('.joy-base');
        const knob = joy.querySelector('.joy-knob');
        if (!base || !knob) return;

        let activePointerId = null;
        let lastDirName = null;
        let cachedRect = null;

        const clearDirClasses = () => JOY_DIR_CLASSES.forEach(cls => joy.classList.remove(cls));

        const resetStick = () => {
            activePointerId = null;
            lastDirName = null;
            cachedRect = null;
            joy.classList.remove('is-active');
            clearDirClasses();
            knob.style.transform = '';
        };

        const updateFromPointer = (clientX, clientY) => {
            const rect = cachedRect || (cachedRect = base.getBoundingClientRect());
            const radius = rect.width * 0.5;
            if (radius <= 0) return;

            const dx = clientX - (rect.left + radius);
            const dy = clientY - (rect.top + radius);
            const dist = Math.hypot(dx, dy);
            const maxTravel = radius * 0.54;
            const scale = dist > maxTravel && dist > 0 ? maxTravel / dist : 1;
            knob.style.transform = `translate3d(${(dx * scale).toFixed(1)}px, ${(dy * scale).toFixed(1)}px, 0)`;

            const deadzone = Math.max(9, radius * 0.18);
            if (dist < deadzone) {
                if (lastDirName !== null) {
                    lastDirName = null;
                    clearDirClasses();
                }
                return;
            }

            let dirName;
            let dirObj;
            if (Math.abs(dx) >= Math.abs(dy)) {
                dirName = dx > 0 ? 'right' : 'left';
                dirObj = dx > 0 ? DIRS.RIGHT : DIRS.LEFT;
            } else {
                dirName = dy > 0 ? 'down' : 'up';
                dirObj = dy > 0 ? DIRS.DOWN : DIRS.UP;
            }

            if (dirName !== lastDirName) {
                lastDirName = dirName;
                clearDirClasses();
                joy.classList.add(`dir-${dirName}`);
                setDir(dirObj);
            } else if (state === 'idle' || state === 'attract' || pacman.nextDir === DIRS.NONE) {
                setDir(dirObj);
            }
        };

        joy.addEventListener('pointerdown', (e) => {
            if (!isMyGame()) return;
            if (activePointerId !== null) return;
            e.preventDefault();
            e.stopPropagation();
            audio.preload();
            closeMixerPop();
            activePointerId = e.pointerId;
            cachedRect = base.getBoundingClientRect();
            if (joy.setPointerCapture) {
                try { joy.setPointerCapture(e.pointerId); } catch (_) {}
            }
            joy.classList.add('is-active');
            updateFromPointer(e.clientX, e.clientY);
            if (stageWrap) stageWrap.focus();
        });

        joy.addEventListener('pointermove', (e) => {
            if (e.pointerId !== activePointerId) return;
            e.preventDefault();
            e.stopPropagation();
            updateFromPointer(e.clientX, e.clientY);
        });

        const endPointer = (e) => {
            if (e.pointerId !== activePointerId) return;
            e.stopPropagation();
            resetStick();
        };
        joy.addEventListener('pointerup', endPointer);
        joy.addEventListener('pointercancel', endPointer);
        joy.addEventListener('lostpointercapture', endPointer);
    });

    resetMaze();
    resetPositions();
    updateHUD();
    if (!hasLanding) {
        showOverlay('PAC-MAN', 'Click anywhere or press any Arrow Key to start!', 'Click to Play');
    } else if (isArcadeOnly()) {
        showOverlay('PAC-MAN', 'Swipe anywhere or tap Play to start!', '▶ Play', false);
    }
    resizeCanvas();
    document.addEventListener('visibilitychange', () => {
        if (document.hidden) {
            audio.stopLoop();
        } else if (isMyGame() && !(hasLanding && !isArcadeOnly() && window.__pacbrowseWorkMode) && !androidPaused && pacRafId === null) {
            lastTime = 0;
            pacRafId = requestAnimationFrame(loop);
        }
    });
    if (isMyGame() && !(hasLanding && !isArcadeOnly() && window.__pacbrowseWorkMode) && !androidPaused && !document.hidden) {
        pacRafId = requestAnimationFrame(loop);
    }
    window.__pacbrowseGetAudioMixer = () => ({
        muted: audio.muted,
        mixer: audio.mixer,
        turboStrength,
    });
    window.__pacbrowsePacApi = {
        startNewGame,
        togglePause,
        exitToLanding,
        resizeCanvas,
        updateHUD,
        stopForSwitch() {
            closeMixerPop();
            audio.stopAll();
            if (state === 'playing' || state === 'ready' || state === 'paused') {
                submitFinalScore();
            }
            state = 'attract';
            score = 0;
            level = 1;
            lives = 3;
            fruit = null;
            popups = [];
            particles = [];
            resetMaze();
            resetPositions();
            hideOverlay();
            document.body.classList.remove('game-active');
            if (pacRafId !== null) {
                cancelAnimationFrame(pacRafId);
                pacRafId = null;
            }
        },
        activate() {
            resizeCanvas();
            updateHUD();
            if (isArcadeOnly()) {
                showOverlay('PAC-MAN', 'Swipe anywhere or tap Play to start!', '▶ Play', false);
            }
            if (pacRafId === null && !(hasLanding && !isArcadeOnly() && window.__pacbrowseWorkMode) && !androidPaused && !document.hidden) {
                lastTime = 0;
                pacRafId = requestAnimationFrame(loop);
            }
        },
    };
})();
