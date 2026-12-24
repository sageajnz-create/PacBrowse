(() => {
    const canvas = document.getElementById('invaders-canvas');
    if (!canvas) return;
    const ctx = canvas.getContext('2d');

    const W = 720;
    const H = 540;
    const FIXED_STEP_MS = 1000 / 60;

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
    const btnExit = document.getElementById('pac-btn-exit');
    const btnOverlayCustomize = document.getElementById('pac-overlay-customize');
    const pauseSearchForm = document.getElementById('pause-search-form');
    const launchPlayBtn = document.getElementById('launch-pacman-btn');

    const hasLanding = document.body.classList.contains('has-landing');
    const isArcadeOnly = () => document.body.classList.contains('arcade-only');
    const isMyGame = () => (window.__PACBROWSE_ACTIVE_GAME || 'pacman') === 'invaders';
    let pauseMenuIdx = 0;

    function getVisiblePauseButtons() {
        const list = [];
        const pushVisible = (el) => {
            if (!el || !el.isConnected || list.includes(el)) return;
            const cs = getComputedStyle(el);
            if (cs.display === 'none' || cs.visibility === 'hidden' || el.offsetParent === null) return;
            list.push(el);
        };
        pushVisible(overlayBtn);
        pushVisible(btnExit);
        document.querySelectorAll('#pacman-overlay .arcade-game-tab').forEach(pushVisible);
        ['pac-btn-pause', 'pac-btn-restart', 'pac-btn-mute', 'pac-btn-crt', 'pac-btn-turbo'].forEach(id => {
            pushVisible(document.getElementById(id));
        });
        return list;
    }

    function updatePauseMenuSelection() {
        const btns = getVisiblePauseButtons();
        document.querySelectorAll('.menu-selected').forEach(el => el.classList.remove('menu-selected'));
        if (state === 'paused' && btns.length > 0) {
            pauseMenuIdx = ((pauseMenuIdx % btns.length) + btns.length) % btns.length;
            btns[pauseMenuIdx].classList.add('menu-selected');
        }
    }

    let highScore = Number(window.__PACBROWSE_INVADERS_HIGH || localStorage.getItem('pacbrowse_invaders_high') || 0);
    let prevRunHigh = highScore;
    let newBestTriggered = false;
    let newBestTimer = null;
    let lastSecReady = null;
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
        renderScale = Math.min(availW / W, availH / H);
        const cssW = Math.floor(W * renderScale);
        const cssH = Math.floor(H * renderScale);
        dpr = window.devicePixelRatio || 1;
        canvas.width = Math.max(1, Math.round(cssW * dpr));
        canvas.height = Math.max(1, Math.round(cssH * dpr));
        canvas.style.width = `${cssW}px`;
        canvas.style.height = `${cssH}px`;
        if (canvasFrame) {
            canvasFrame.style.width = `${cssW}px`;
            canvasFrame.style.height = `${cssH}px`;
        }
        // Backing store changed: drop art pre-scaled for the old size.
        zoneArtCache.clear();
    }

    if (typeof ResizeObserver !== 'undefined' && stageWrap) {
        new ResizeObserver(resizeCanvas).observe(stageWrap);
    }
    window.addEventListener('resize', resizeCanvas);

    // Lightweight Procedural Web Audio Synth (respects PacBrowse Sound Mixer)
    const sfx = {
        ctx: null,
        outNode: null,
        getGain(channel = 'sfx') {
            const m = window.__pacbrowseGetAudioMixer ? window.__pacbrowseGetAudioMixer() : null;
            if (!m) return 0.24;
            if (m.muted) return 0;
            const chMuted = m.mixer && m.mixer.chMuted && m.mixer.chMuted[channel];
            if (chMuted) return 0;
            const master = m.mixer ? m.mixer.master : 0.85;
            const chVol = m.mixer && typeof m.mixer[channel] === 'number' ? m.mixer[channel] : 0.9;
            return Math.max(0, Math.min(1, master * chVol)) * 0.24;
        },
        ensureCtx() {
            if (!this.ctx) {
                const AC = window.AudioContext || window.webkitAudioContext;
                if (AC) this.ctx = new AC();
            }
            if (this.ctx && this.ctx.state === 'suspended') {
                this.ctx.resume().catch(() => {});
            }
            return this.ctx;
        },
        ensureOut() {
            const c = this.ensureCtx();
            if (!c) return null;
            if (!this.outNode) {
                if (typeof c.createDynamicsCompressor === 'function') {
                    const comp = c.createDynamicsCompressor();
                    comp.threshold.setValueAtTime(-14, c.currentTime);
                    comp.knee.setValueAtTime(12, c.currentTime);
                    comp.ratio.setValueAtTime(6, c.currentTime);
                    comp.attack.setValueAtTime(0.003, c.currentTime);
                    comp.release.setValueAtTime(0.12, c.currentTime);
                    comp.connect(c.destination);
                    this.outNode = comp;
                } else {
                    this.outNode = c.destination;
                }
            }
            return this.outNode;
        },
        tone(freqStart, freqEnd, dur, type = 'square', channel = 'sfx', volMul = 1, delay = 0) {
            const g = this.getGain(channel) * volMul;
            if (g <= 0.002) return;
            const c = this.ensureCtx();
            const out = this.ensureOut();
            if (!c || !out) return;
            const now = c.currentTime + delay;
            const osc = c.createOscillator();
            const gain = c.createGain();
            osc.type = type;
            osc.frequency.setValueAtTime(freqStart, now);
            if (freqEnd !== freqStart) {
                osc.frequency.exponentialRampToValueAtTime(Math.max(25, freqEnd), now + dur);
            }
            gain.gain.setValueAtTime(g, now);
            gain.gain.exponentialRampToValueAtTime(0.001, now + dur);
            osc.connect(gain);
            gain.connect(out);
            osc.start(now);
            osc.stop(now + dur + 0.01);
        },
        shoot(lvl) {
            if (playSample('shoot', { rate: 1 + Math.min(0.15, (lvl - 1) * 0.03), vol: 0.30, maxDur: 0.16, maxVoices: 2 })) return;
            this.tone(720 + lvl * 45, 220, 0.08, 'sawtooth', 'sfx', 0.34);
        },
        cluck() {
            if (playSample('invaderkilled', { vol: 0.30, maxVoices: 3 })) return;
            this.tone(420 + Math.random() * 160, 180, 0.11, 'triangle', 'sfx', 0.45);
        },
        streakChime(streak) {
            const f = Math.min(1320, 440 * Math.pow(1.09, Math.max(0, streak - 2)));
            this.tone(f, f * 1.25, 0.09, 'triangle', 'sfx', 0.28);
        },
        bossBoom() {
            this.tone(110, 32, 0.48, 'sawtooth', 'sfx', 0.38);
            this.tone(68, 26, 0.56, 'sine', 'sfx', 0.42);
        },
        hit() {
            if (playSample('shoot', { rate: 1.25, vol: 0.18, maxDur: 0.1, maxVoices: 2 })) return;
            this.tone(240, 110, 0.06, 'square', 'sfx', 0.32);
        },
        powerup() {
            if (playSample('ufo_highpitch', { channel: 'jingles', vol: 0.34 })) return;
            this.tone(520, 1040, 0.16, 'sine', 'jingles', 0.50);
            setTimeout(() => this.tone(780, 1320, 0.14, 'triangle', 'jingles', 0.42), 65);
        },
        playerHit() {
            if (playSample('explosion', { vol: 0.40, maxVoices: 2 })) return;
            this.tone(180, 42, 0.34, 'sawtooth', 'sfx', 0.50);
        },
        waveClear() {
            if (playSample('invaderkilled', { rate: 1.15, vol: 0.34 })) return;
            this.tone(440, 660, 0.14, 'triangle', 'jingles', 0.48);
            setTimeout(() => this.tone(660, 990, 0.2, 'triangle', 'jingles', 0.50), 110);
        },
        bossWarn() {
            if (playSample('ufo_lowpitch', { channel: 'sirens', vol: 0.36 })) return;
            this.tone(160, 260, 0.24, 'sawtooth', 'sirens', 0.48);
        },
        warp() {
            if (playSample('ufo_highpitch', { rate: 1.25, channel: 'sirens', vol: 0.28 })) return;
            this.tone(140, 880, 0.55, 'sawtooth', 'sirens', 0.34);
        },
        secondary() {
            if (playSample('shoot', { rate: 0.55, vol: 0.34, maxVoices: 1 })) return;
            this.tone(300, 70, 0.22, 'sawtooth', 'sfx', 0.48);
        },
        newBest() {
            this.tone(587.33, 587.33, 0.14, 'triangle', 'jingles', 0.42, 0);
            this.tone(880, 880, 0.14, 'triangle', 'jingles', 0.42, 0.075);
            this.tone(1174.66, 1174.66, 0.22, 'triangle', 'jingles', 0.46, 0.15);
        },
    };

    // --- Arcade samples served from /sfx/invaders/*.wav ---
    const SAMPLE_NAMES = [
        'shoot', 'invaderkilled', 'explosion',
        'fastinvader1', 'fastinvader2', 'fastinvader3', 'fastinvader4',
        'ufo_highpitch', 'ufo_lowpitch',
    ];
    const samples = Object.create(null);
    const sampleLoading = Object.create(null);

    function loadSample(name) {
        if (samples[name] || sampleLoading[name]) return;
        const c = sfx.ensureCtx();
        if (!c) return;
        sampleLoading[name] = true;
        fetch(`/sfx/invaders/${name}.wav`)
            .then(r => {
                if (!r.ok) throw new Error('HTTP ' + r.status);
                return r.arrayBuffer();
            })
            .then(buf => new Promise((resolve, reject) => {
                c.decodeAudioData(buf, resolve, reject);
            }))
            .then(decoded => { samples[name] = decoded; })
            .catch(() => {})
            .finally(() => { sampleLoading[name] = false; });
    }

    function preloadSamples() {
        SAMPLE_NAMES.forEach(loadSample);
    }

    // One active-source list per sample so rapid fire cannot pile up.
    const sampleVoices = Object.create(null);

    // Returns false when the sample is not ready, so callers can fall back to
    // the synth tone instead of going silent.
    function playSample(name, opts = {}) {
        const c = sfx.ensureCtx();
        if (!c) return false;
        const buf = samples[name];
        if (!buf) {
            loadSample(name);
            return false;
        }
        try {
            const rate = opts.rate || 1;
            const src = c.createBufferSource();
            src.buffer = buf;
            src.playbackRate.value = rate;
            const level = sfx.getGain(opts.channel || 'sfx') * (opts.vol == null ? 1 : opts.vol);
            const gain = c.createGain();
            const now = c.currentTime;
            // Optional tail trim keeps long samples from overlapping.
            const dur = Math.min(buf.duration / rate, opts.maxDur || Infinity);
            // Tiny attack/release envelope: removes edge clicks without
            // changing the character of the sample.
            gain.gain.setValueAtTime(0.0001, now);
            gain.gain.linearRampToValueAtTime(level, now + 0.003);
            gain.gain.setValueAtTime(level, now + Math.max(0.01, dur - 0.012));
            gain.gain.linearRampToValueAtTime(0.0001, now + dur);
            src.connect(gain);
            gain.connect(sfx.ensureOut() || c.destination);

            const voices = sampleVoices[name] || (sampleVoices[name] = []);
            const maxVoices = opts.maxVoices || 3;
            while (voices.length >= maxVoices) {
                const old = voices.shift();
                try { old.stop(); } catch (_) {}
            }
            voices.push(src);
            src.onended = () => {
                const idx = voices.indexOf(src);
                if (idx >= 0) voices.splice(idx, 1);
            };

            src.start();
            if (opts.maxDur) {
                try { src.stop(now + dur); } catch (_) {}
            }
        } catch (_) {
            return false;
        }
        return true;
    }

    // Game State
    let state = 'attract'; // 'attract' | 'playing' | 'paused' | 'gameover'
    let score = 0;
    let wave = 1;
    let lives = 3;
    let scoreSubmitted = false;
    let tickCount = 0;
    let waveBannerTimer = 0;
    let waveBannerText = '';
    let screenShake = 0;
    let shockwaves = [];
    let killStreak = 0;
    let streakTimer = 0;
    let muzzleFlash = 0;
    let bossGhostHp = 0;
    let playerTrail = [];
    function spawnShockwave(x, y, color, maxR = 46, lineWidth = 3, speed = 3.6) {
        shockwaves.push({ x, y, r: 5, maxR, color, lineWidth, speed });
    }
    let rafId = null;
    let lastTime = 0;
    let accumulator = 0;
    let marchTick = 0;
    let marchStep = 0;

    // Input state
    const keys = new Set();
    let joyVec = { x: 0, y: 0 };
    let dpadVec = { x: 0, y: 0 };
    let pointerTarget = null;
    let pointerDown = false;
    let pointerSecondary = false;
    let pointerFromMouse = false;

    // Weapon families (Path B): each has its own firing pattern and color.
    const WEAPON_DEFS = {
        blaster: { name: 'ION BLASTER', color: '#38bdf8' },
        laser: { name: 'LASER CANNON', color: '#a78bfa' },
        lightning: { name: 'LIGHTNING FRYER', color: '#fde047' },
    };
    let satelliteAngle = 0;

    // Player
    const player = {
        x: W / 2,
        y: H - 56,
        vx: 0,
        vy: 0,
        w: 34,
        h: 32,
        weaponLevel: 1, // 1..5
        weapon: 'blaster', // 'blaster' | 'laser' | 'lightning'
        plasma: false, // overdrive on top of the current weapon
        satellites: 0, // 0..2 orbiting helpers
        missiles: 0, // remaining homing missiles
        missileCd: 0,
        shield: false,
        heat: 0, // 0..100
        overheated: false,
        fireCd: 0,
        secondaryCd: 0,
        invuln: 0,
        tilt: 0,
    };

    let bullets = [];
    let enemyBullets = [];
    let enemies = [];
    let pickups = [];
    let particles = [];
    let popups = [];
    let boss = null;
    let lastFormationIdx = -1;
    let stars = Array.from({ length: 90 }, (_, i) => {
        const layer = i < 42 ? 0 : (i < 74 ? 1 : 2);
        const a = layer === 0 ? (0.20 + Math.random() * 0.30) : (layer === 1 ? (0.40 + Math.random() * 0.35) : (0.70 + Math.random() * 0.30));
        return {
            x: Math.random() * W,
            y: Math.random() * H,
            layer,
            s: layer === 0 ? (0.7 + Math.random() * 0.7) : (layer === 1 ? (1.1 + Math.random() * 0.9) : (1.6 + Math.random() * 1.1)),
            sp: layer === 0 ? (0.28 + Math.random() * 0.32) : (layer === 1 ? (0.72 + Math.random() * 0.55) : (1.35 + Math.random() * 0.95)),
            a,
            col: `rgba(226, 232, 240, ${a})`,
            tw: Math.random() * Math.PI * 2,
        };
    });
    // Static background gradient, created once instead of every frame.
    let bgGrad = null;

    // --- Environment zones: one theme per boss cycle (every 5 waves) ---
    const ZONES = [
        {
            name: 'CYAN NEBULA',
            art: 'zone-1-cyan-nebula.webp',
            sky: ['#030614', '#091128'],
            grid: 'rgba(56, 189, 248, 0.06)',
            star: '226, 232, 240',
            accent: '#38bdf8',
            nebula: [
                { x: 0.18, y: 0.22, r: 280, c: 'rgba(99, 102, 241, 0.11)' },
                { x: 0.82, y: 0.12, r: 230, c: 'rgba(34, 211, 238, 0.075)' },
                { x: 0.58, y: 0.68, r: 320, c: 'rgba(236, 72, 153, 0.055)' },
                { x: 0.04, y: 0.86, r: 250, c: 'rgba(56, 189, 248, 0.06)' },
            ],
            planetHues: [165, 225],
            mote: { kind: 'dust', color: 'rgba(125, 211, 252, 0.5)', count: 40, speed: 0.35 },
        },
        {
            name: 'SOLAR FORGE',
            art: 'zone-2-solar-forge.webp',
            sky: ['#120402', '#2e0c03'],
            grid: 'rgba(251, 146, 60, 0.08)',
            star: '254, 215, 170',
            accent: '#fb923c',
            nebula: [
                { x: 0.5, y: 0.92, r: 420, c: 'rgba(251, 146, 60, 0.16)' },
                { x: 0.2, y: 0.3, r: 240, c: 'rgba(239, 68, 68, 0.08)' },
                { x: 0.85, y: 0.6, r: 260, c: 'rgba(253, 224, 71, 0.05)' },
            ],
            planetHues: [15, 45],
            mote: { kind: 'ember', color: '#fb923c', count: 46, speed: 0.9 },
        },
        {
            name: 'EMERALD EXPANSE',
            art: 'zone-3-emerald-expanse.webp',
            sky: ['#02120c', '#062018'],
            grid: 'rgba(52, 211, 153, 0.07)',
            star: '209, 250, 229',
            accent: '#34d399',
            nebula: [
                { x: 0.25, y: 0.2, r: 300, c: 'rgba(16, 185, 129, 0.12)' },
                { x: 0.8, y: 0.35, r: 240, c: 'rgba(45, 212, 191, 0.08)' },
                { x: 0.5, y: 0.85, r: 340, c: 'rgba(132, 204, 22, 0.05)' },
            ],
            planetHues: [120, 175],
            mote: { kind: 'spore', color: 'rgba(110, 231, 183, 0.6)', count: 34, speed: 0.28 },
        },
        {
            name: 'CRIMSON VOID',
            art: 'zone-4-crimson-void.webp',
            sky: ['#0d0208', '#22040f'],
            grid: 'rgba(244, 114, 182, 0.07)',
            star: '251, 207, 232',
            accent: '#f472b6',
            nebula: [
                { x: 0.7, y: 0.25, r: 320, c: 'rgba(219, 39, 119, 0.12)' },
                { x: 0.15, y: 0.6, r: 280, c: 'rgba(168, 85, 247, 0.08)' },
                { x: 0.55, y: 0.9, r: 260, c: 'rgba(244, 63, 94, 0.06)' },
            ],
            planetHues: [300, 350],
            mote: { kind: 'dust', color: 'rgba(244, 114, 182, 0.45)', count: 40, speed: 0.4 },
        },
        {
            name: 'FROSTBITE BELT',
            art: 'zone-5-frostbite-belt.webp',
            sky: ['#030918', '#0b2242'],
            grid: 'rgba(186, 230, 253, 0.08)',
            star: '240, 249, 255',
            accent: '#bae6fd',
            nebula: [
                { x: 0.3, y: 0.15, r: 300, c: 'rgba(186, 230, 253, 0.10)' },
                { x: 0.75, y: 0.5, r: 280, c: 'rgba(165, 180, 252, 0.08)' },
                { x: 0.4, y: 0.85, r: 320, c: 'rgba(125, 211, 252, 0.07)' },
            ],
            planetHues: [190, 255],
            mote: { kind: 'snow', color: 'rgba(240, 249, 255, 0.7)', count: 50, speed: 0.55 },
        },
    ];
    let zoneIdx = -1;
    let zoneMotes = [];
    let zoneBannerTimer = 0;
    let zoneBannerText = '';
    function zoneForWave(n) {
        return Math.floor((n - 1) / 5) % ZONES.length;
    }
    function currentZone() {
        return ZONES[Math.max(0, zoneIdx)];
    }

    // Packaged zone paintings. Each is pre-scaled once to the canvas
    // backing-store size so the per-frame cost is a single 1:1 drawImage.
    const zoneArtCache = new Map();
    function getZoneArt(zone) {
        if (!zone.art) return null;
        // Key on the backing size too: a window resize must rebuild it.
        const key = `${zone.art}|${canvas.width}x${canvas.height}`;
        let entry = zoneArtCache.get(key);
        if (!entry) {
            const img = new Image();
            entry = { canvas: null };
            img.onload = () => {
                const cv = document.createElement('canvas');
                cv.width = canvas.width;
                cv.height = canvas.height;
                const g = cv.getContext('2d');
                // One high-quality resample straight to device resolution
                // avoids the moire from downscale-then-upscale.
                g.imageSmoothingEnabled = true;
                g.imageSmoothingQuality = 'high';
                g.drawImage(img, 0, 0, cv.width, cv.height);
                entry.canvas = cv;
            };
            // Root-relative: resolves against the internal page origin on
            // desktop (pacbrowse://newtab or http://pacbrowse.newtab) and on
            // Android (https://pacbrowse.app). A pacbrowse:// subresource URL
            // does not load reliably in the WebView.
            img.src = `/${zone.art}`;
            zoneArtCache.set(key, entry);
        }
        return entry.canvas;
    }

    // --- Path A visual layers ---
    let nebulaCanvas = null;
    let planets = [];
    let comets = [];
    let splats = [];
    let warpPending = false;
    let warpTimer = 0;
    const WARP_LEN = 80;
    const hullGrads = new Map();
    let flameGrad = null;
    let cockpitGrad = null;

    function buildNebula(zone) {
        const z = zone || ZONES[0];
        const cv = document.createElement('canvas');
        cv.width = W;
        cv.height = H;
        const g = cv.getContext('2d');
        for (const b of z.nebula) {
            const bx = W * b.x;
            const by = H * b.y;
            const rg = g.createRadialGradient(bx, by, 0, bx, by, b.r);
            rg.addColorStop(0, b.c);
            rg.addColorStop(1, 'rgba(0, 0, 0, 0)');
            g.fillStyle = rg;
            g.fillRect(bx - b.r, by - b.r, b.r * 2, b.r * 2);
        }
        // Faint dust band across the sky
        const band = g.createLinearGradient(0, H * 0.1, W, H * 0.9);
        band.addColorStop(0, 'rgba(148, 163, 184, 0)');
        band.addColorStop(0.5, 'rgba(148, 163, 184, 0.045)');
        band.addColorStop(1, 'rgba(148, 163, 184, 0)');
        g.fillStyle = band;
        g.fillRect(0, 0, W, H);
        return cv;
    }

    // Applies the zone for a wave, rebuilding cached background layers only
    // when the zone actually changes (once per boss cycle).
    function applyZone(wNum, announce) {
        const idx = zoneForWave(wNum);
        if (idx === zoneIdx) return;
        zoneIdx = idx;
        const z = ZONES[idx];
        bgGrad = null;
        nebulaCanvas = buildNebula(z);
        stars.forEach(s => { s.col = `rgba(${z.star}, ${s.a})`; });
        planets = [];
        spawnPlanet(true);
        zoneMotes = Array.from({ length: z.mote.count }, () => ({
            x: Math.random() * W,
            y: Math.random() * H,
            r: 0.6 + Math.random() * 2.2,
            sp: z.mote.speed * (0.5 + Math.random()),
            phase: Math.random() * Math.PI * 2,
            a: 0.3 + Math.random() * 0.7,
        }));
        if (announce) {
            zoneBannerText = `ZONE ${idx + 1} • ${z.name}`;
            zoneBannerTimer = 180;
        }
    }

    function spawnPlanet(initial) {
        const r = 26 + Math.random() * 54;
        const hues = currentZone().planetHues;
        planets.push({
            x: Math.random() * W,
            y: initial ? Math.random() * H : -r - 20,
            r,
            sp: 0.05 + Math.random() * 0.12,
            hue: hues[0] + Math.random() * (hues[1] - hues[0]),
            ring: Math.random() < 0.4,
            rot: (Math.random() - 0.5) * 0.5,
        });
    }

    function drawPlanet(p) {
        ctx.save();
        ctx.translate(p.x, p.y);
        ctx.rotate(p.rot);
        ctx.globalAlpha = 0.5;
        const g = ctx.createRadialGradient(-p.r * 0.35, -p.r * 0.35, p.r * 0.1, 0, 0, p.r);
        g.addColorStop(0, `hsla(${p.hue}, 70%, 72%, 0.9)`);
        g.addColorStop(0.55, `hsla(${p.hue}, 65%, 45%, 0.75)`);
        g.addColorStop(1, `hsla(${p.hue}, 60%, 16%, 0.85)`);
        ctx.fillStyle = g;
        ctx.beginPath();
        ctx.arc(0, 0, p.r, 0, Math.PI * 2);
        ctx.fill();
        // Night-side shading
        const shade = ctx.createLinearGradient(p.r * 0.2, 0, p.r, 0);
        shade.addColorStop(0, 'rgba(2, 6, 23, 0)');
        shade.addColorStop(1, 'rgba(2, 6, 23, 0.55)');
        ctx.fillStyle = shade;
        ctx.beginPath();
        ctx.arc(0, 0, p.r, 0, Math.PI * 2);
        ctx.fill();
        if (p.ring) {
            ctx.strokeStyle = `hsla(${(p.hue + 40) % 360}, 80%, 70%, 0.5)`;
            ctx.lineWidth = Math.max(1.5, p.r * 0.08);
            ctx.beginPath();
            ctx.ellipse(0, 0, p.r * 1.7, p.r * 0.5, -0.35, 0, Math.PI * 2);
            ctx.stroke();
        }
        ctx.restore();
    }

    function drawComet(c) {
        ctx.save();
        ctx.globalAlpha = Math.min(1, c.life * 1.6) * 0.8;
        const tailX = c.x - c.vx * 10;
        const tailY = c.y - c.vy * 10;
        const g = ctx.createLinearGradient(c.x, c.y, tailX, tailY);
        g.addColorStop(0, 'rgba(224, 242, 254, 0.95)');
        g.addColorStop(1, 'rgba(56, 189, 248, 0)');
        ctx.strokeStyle = g;
        ctx.lineWidth = 2;
        ctx.lineCap = 'round';
        ctx.beginPath();
        ctx.moveTo(tailX, tailY);
        ctx.lineTo(c.x, c.y);
        ctx.stroke();
        ctx.fillStyle = '#e0f2fe';
        ctx.beginPath();
        ctx.arc(c.x, c.y, 1.6, 0, Math.PI * 2);
        ctx.fill();
        ctx.restore();
    }

    nebulaCanvas = buildNebula();
    spawnPlanet(true);

    function getTurboMult() {
        const m = window.__pacbrowseGetAudioMixer ? window.__pacbrowseGetAudioMixer() : null;
        const t = m && typeof m.turboStrength === 'number' ? m.turboStrength : 0;
        return 1 + (t / 100) * 0.55;
    }

    function getPlayerColor() {
        const s = (window.__PACBROWSE_PLAYER && window.__PACBROWSE_PLAYER.pac_style) || {};
        return /^#[0-9a-fA-F]{3,8}$/.test(s.color || '') ? s.color : '#38bdf8';
    }

    function clearNewBestClasses() {
        if (newBestTimer) { clearTimeout(newBestTimer); newBestTimer = null; }
        [highEl, scoreEl].forEach(el => { if (el) el.classList.remove('is-new-best'); });
    }

    function triggerNewBestFeedback() {
        newBestTriggered = true;
        if (newBestTimer) { clearTimeout(newBestTimer); newBestTimer = null; }
        [highEl, scoreEl].forEach(el => {
            if (!el) return;
            el.classList.remove('is-new-best');
            void el.offsetWidth;
            el.classList.add('is-new-best');
        });
        newBestTimer = setTimeout(() => {
            newBestTimer = null;
            [highEl, scoreEl].forEach(el => { if (el) el.classList.remove('is-new-best'); });
        }, 2200);
        sfx.newBest();
    }

    function syncSecondaryReadyClass() {
        const secReadyNow = isMyGame() && state === 'playing' && player.secondaryCd === 0;
        if (secReadyNow === lastSecReady) return;
        lastSecReady = secReadyNow;
        if (stageWrap) stageWrap.classList.toggle('secondary-ready', secReadyNow);
        if (canvasFrame) canvasFrame.classList.toggle('secondary-ready', secReadyNow);
    }

    function addScore(pts) {
        score += pts;
        if (score > highScore) {
            const beatPrev = state === 'playing' && !newBestTriggered && prevRunHigh > 0;
            highScore = score;
            window.__PACBROWSE_INVADERS_HIGH = highScore;
            try { localStorage.setItem('pacbrowse_invaders_high', String(highScore)); } catch (_) {}
            if (beatPrev) triggerNewBestFeedback();
        }
        updateHUD();
    }

    function submitFinalScore() {
        if (state === 'attract' || score < 500 || scoreSubmitted) return;
        scoreSubmitted = true;
        if (window.ipc && typeof window.ipc.postMessage === 'function') {
            window.ipc.postMessage(JSON.stringify({
                type: 'invaders_score',
                score,
                level: wave,
            }));
        }
        const ep = window.__PACBROWSE_LB_ENDPOINT;
        const pl = window.__PACBROWSE_PLAYER;
        if (ep && pl && pl.username && pl.player_id) {
            fetch(`${ep}/score`, {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({
                    game: 'invaders',
                    player_id: pl.player_id,
                    username: pl.username,
                    score,
                    level: wave,
                }),
            })
                .then(r => r.ok ? r.json() : null)
                .then(d => {
                    if (d && d.game === 'invaders' && Array.isArray(d.leaderboard) && window.__onGlobalLeaderboardUpdated) {
                        window.__onGlobalLeaderboardUpdated(d.leaderboard, 'invaders');
                    }
                })
                .catch(() => {});
        }
    }

    function updateHUD() {
        if (!isMyGame()) return;
        if (scoreEl) scoreEl.textContent = score;
        if (highEl) highEl.textContent = highScore;
        if (levelEl) levelEl.textContent = wave;
        if (livesEl) {
            livesEl.innerHTML = '';
            const col = getPlayerColor();
            for (let i = 0; i < lives; i++) {
                const ship = document.createElement('span');
                ship.style.cssText = `display:inline-block;width:0;height:0;border-left:6px solid transparent;border-right:6px solid transparent;border-bottom:12px solid ${col};filter:drop-shadow(0 0 4px ${col});margin-right:2px;`;
                livesEl.appendChild(ship);
            }
        }
    }

    function showOverlay(title, sub, btnText, isPaused = false) {
        if (!overlay || !isMyGame()) return;
        const arcadeOnly = isArcadeOnly();
        if (overlayTitle) overlayTitle.textContent = title;
        if (overlaySub) overlaySub.textContent = sub;
        if (overlayBtn) overlayBtn.textContent = btnText;
        if (pauseSearchForm) pauseSearchForm.classList.toggle('visible', isPaused && !arcadeOnly);
        if (btnExit) {
            btnExit.textContent = arcadeOnly ? '💼 Work Mode' : 'Exit Game';
            btnExit.classList.toggle('visible', isPaused);
        }
        if (btnOverlayCustomize) {
            btnOverlayCustomize.classList.toggle('visible', false);
        }
        const overlayTagWrap = document.getElementById('pac-overlay-tag');
        if (overlayTagWrap) {
            overlayTagWrap.classList.toggle('visible', arcadeOnly);
        }
        document.body.classList.add('overlay-open');
        pauseMenuIdx = 0;
        updatePauseMenuSelection();
        overlay.classList.remove('hidden');
    }

    function hideOverlay() {
        document.body.classList.remove('overlay-open');
        if (overlay) overlay.classList.add('hidden');
    }

    function spawnParticles(x, y, color, count = 12, speed = 3.2) {
        for (let i = 0; i < count; i++) {
            const ang = Math.random() * Math.PI * 2;
            const sp = (0.4 + Math.random() * 0.9) * speed;
            particles.push({
                x, y,
                vx: Math.cos(ang) * sp,
                vy: Math.sin(ang) * sp,
                life: 1,
                decay: 0.025 + Math.random() * 0.03,
                r: 2 + Math.random() * 3,
                color,
            });
        }
    }

    function addPopup(x, y, text, color = '#fde047') {
        popups.push({ x, y, text, color, life: 1 });
    }

    function spawnFeathers(x, y, color, count = 9) {
        for (let i = 0; i < count; i++) {
            const ang = Math.random() * Math.PI * 2;
            const sp = 1 + Math.random() * 2.4;
            particles.push({
                x, y,
                vx: Math.cos(ang) * sp,
                vy: Math.sin(ang) * sp - 0.5,
                life: 1,
                decay: 0.011 + Math.random() * 0.013,
                r: 2.2 + Math.random() * 2.6,
                color,
                kind: 'feather',
                rot: Math.random() * Math.PI * 2,
                vr: (Math.random() - 0.5) * 0.24,
                sway: Math.random() * Math.PI * 2,
            });
        }
    }

    function addSplat(x) {
        splats.push({
            x: Math.max(12, Math.min(W - 12, x)),
            y: H - 4,
            r: 7 + Math.random() * 9,
            life: 1,
            rot: (Math.random() - 0.5) * 0.4,
            drips: Array.from({ length: 3 }, () => ({
                dx: (Math.random() - 0.5) * 18,
                dy: -2 - Math.random() * 5,
                r: 1.4 + Math.random() * 2.2,
            })),
        });
        if (splats.length > 14) splats.shift();
    }

    // Deterministic PRNG so wave N always lays out the same way in a run.
    function mulberry32(seed) {
        let a = seed >>> 0;
        return function () {
            a = (a + 0x6D2B79F5) >>> 0;
            let t = a;
            t = Math.imul(t ^ (t >>> 15), t | 1);
            t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
            return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
        };
    }

    // Procedural formation library: each builder lays out one wave.
    const FORMATIONS = [
        {
            name: 'MARCHING GRID',
            build(rng) {
                const out = [];
                const cols = 8 + Math.floor(rng() * 3);
                const rows = 4;
                const gapX = 58;
                const gapY = 44;
                const startX = (W - (cols - 1) * gapX) / 2;
                for (let r = 0; r < rows; r++) {
                    for (let c = 0; c < cols; c++) {
                        out.push({ x: startX + c * gapX, y: 64 + r * gapY, tier: r === 0 ? 2 : r === 1 ? 1 : 0, mode: 'grid', phase: c + r * 0.25 });
                    }
                }
                return out;
            },
        },
        {
            name: 'SINE SWOOPERS',
            build() {
                const out = [];
                for (let i = 0; i < 24; i++) {
                    const row = Math.floor(i / 8);
                    const col = i % 8;
                    out.push({ x: 96 + col * 72, y: 62 + row * 48, tier: row === 0 ? 2 : row === 1 ? 1 : 0, mode: 'sine', phase: i * 0.45 });
                }
                return out;
            },
        },
        {
            name: 'V SQUADRON',
            build() {
                const out = [];
                for (let i = 0; i < 22; i++) {
                    const side = i % 2 === 0 ? -1 : 1;
                    const idx = Math.floor(i / 2);
                    const x = W / 2 + side * (26 + idx * 26);
                    const y = 58 + idx * 23;
                    if (x > 48 && x < W - 48) {
                        out.push({ x, y, tier: idx < 3 ? 2 : idx < 7 ? 1 : 0, mode: 'vform', phase: idx * 0.3 });
                    }
                }
                return out;
            },
        },
        {
            name: 'TWIN RINGS',
            build() {
                const out = [];
                [10, 14].forEach((n, rIdx) => {
                    const rad = rIdx === 0 ? 70 : 128;
                    for (let i = 0; i < n; i++) {
                        const ang = (i / n) * Math.PI * 2;
                        out.push({
                            x: W / 2 + Math.cos(ang) * rad,
                            y: 150 + Math.sin(ang) * rad * 0.52,
                            tier: rIdx === 0 ? 2 : (i % 2 === 0 ? 1 : 0),
                            mode: 'ring', phase: ang, ringRadius: rad, ringIdx: rIdx,
                        });
                    }
                });
                return out;
            },
        },
        {
            name: 'SPIRAL GALAXY',
            build() {
                const out = [];
                const n = 22;
                for (let i = 0; i < n; i++) {
                    const ang = i * 0.72;
                    const rad = 28 + i * 5.4;
                    out.push({
                        x: W / 2 + Math.cos(ang) * rad,
                        y: 150 + Math.sin(ang) * rad * 0.55,
                        tier: i > n * 0.7 ? 2 : i > n * 0.4 ? 1 : 0,
                        mode: 'ring', phase: ang, ringRadius: rad, ringIdx: i % 2,
                    });
                }
                return out;
            },
        },
        {
            name: 'DOUBLE HELIX',
            build() {
                const out = [];
                for (let i = 0; i < 24; i++) {
                    const strand = i % 2;
                    const row = Math.floor(i / 2);
                    const ang = row * 0.75 + strand * Math.PI;
                    out.push({
                        x: W / 2 + Math.cos(ang) * 120,
                        y: 66 + row * 24,
                        tier: row < 2 ? 2 : row < 5 ? 1 : 0,
                        mode: 'sine', phase: ang,
                    });
                }
                return out;
            },
        },
        {
            name: 'IRON PHALANX',
            build() {
                const out = [];
                const cols = 7;
                const rows = 4;
                const gapX = 54;
                const gapY = 40;
                const startX = (W - (cols - 1) * gapX) / 2;
                for (let r = 0; r < rows; r++) {
                    for (let c = 0; c < cols; c++) {
                        out.push({ x: startX + c * gapX, y: 70 + r * gapY, tier: r < 2 ? 1 : 0, mode: 'grid', phase: c * 0.5 + r });
                    }
                }
                return out;
            },
        },
        {
            name: 'PINCER ATTACK',
            build() {
                const out = [];
                for (let i = 0; i < 7; i++) {
                    const y = 70 + i * 32;
                    out.push({ x: 70, y, tier: i < 2 ? 2 : 1, mode: 'grid', phase: i });
                    out.push({ x: W - 70, y, tier: i < 2 ? 2 : 1, mode: 'grid', phase: i + 3 });
                }
                for (let i = 0; i < 4; i++) {
                    out.push({ x: W / 2 + (i - 1.5) * 40, y: 92, tier: 0, mode: 'grid', phase: i });
                }
                return out;
            },
        },
        {
            name: 'COMET TAIL',
            build(rng) {
                const out = [];
                const headX = W * (0.3 + rng() * 0.4);
                for (let i = 0; i < 14; i++) {
                    const t = i / 13;
                    out.push({
                        x: headX + Math.sin(t * 4) * 64 - t * 26,
                        y: 50 + i * 20,
                        tier: i < 2 ? 2 : i < 5 ? 1 : 0,
                        mode: 'sine', phase: i * 0.4,
                    });
                }
                return out;
            },
        },
        {
            name: 'WAVE CASCADE',
            build() {
                const out = [];
                const cols = 8;
                const rows = 4;
                const startX = (W - (cols - 1) * 60) / 2;
                for (let r = 0; r < rows; r++) {
                    for (let c = 0; c < cols; c++) {
                        out.push({ x: startX + c * 60, y: 60 + r * 44, tier: r === 0 ? 1 : 0, mode: 'sine', phase: c * 0.6 + r * 1.4 });
                    }
                }
                return out;
            },
        },
        {
            name: 'X-CROSS',
            build() {
                const out = [];
                for (let i = 0; i < 9; i++) {
                    out.push({ x: 140 + i * 55, y: 60 + i * 28, tier: i < 2 ? 2 : 0, mode: 'grid', phase: i });
                    out.push({ x: W - 140 - i * 55, y: 60 + i * 28, tier: i < 2 ? 2 : 0, mode: 'grid', phase: i + 2 });
                }
                return out;
            },
        },
    ];

    function spawnWave(wNum) {
        enemies = [];
        boss = null;
        enemyBullets = [];
        // One environment zone per boss cycle (waves 1-5, 6-10, ...).
        applyZone(wNum, wNum > 1 && state === 'playing');
        const pattern = wNum % 5;

        if (pattern === 0) {
            // Boss Wave every 5 waves!
            const hp = 50 + wNum * 16;
            boss = {
                x: W / 2,
                y: -60,
                targetY: 98,
                vx: 1.7 + Math.min(1.5, wNum * 0.08),
                w: 118,
                h: 76,
                hp,
                maxHp: hp,
                flash: 0,
                fireTimer: 55,
                phase: 0,
                enterT: 110,
                accent: currentZone().accent,
            };
            waveBannerText = `⚠ BOSS WAVE ${wNum}: CYBER-HEN DREADNOUGHT!`;
            waveBannerTimer = 140;
            if (state === 'playing') sfx.bossWarn();
            return;
        }

        // Steeper than the old one-level-every-five-waves: enemies gain a
        // level of health every two waves instead of every five.
        const hpBoost = Math.floor((wNum - 1) * 0.5);
        const rng = mulberry32(wNum * 2654435761 + 1013904223);
        let fIdx = Math.floor(rng() * FORMATIONS.length);
        if (fIdx === lastFormationIdx && FORMATIONS.length > 1) {
            fIdx = (fIdx + 1 + Math.floor(rng() * (FORMATIONS.length - 1))) % FORMATIONS.length;
        }
        lastFormationIdx = fIdx;
        const formation = FORMATIONS[fIdx];
        const placements = formation.build(rng, wNum);

        // Elite chance grows with the wave: tougher, faster, gold-crowned birds.
        const eliteChance = Math.min(0.5, 0.08 + wNum * 0.022);
        for (const p of placements) {
            if (p.x < 42 || p.x > W - 42 || p.y < 24 || p.y > H * 0.6) continue;
            const e = makeEnemy(p.x, p.y, p.tier, hpBoost, p.mode, p.phase, wNum);
            if (p.ringRadius !== undefined) {
                e.ringRadius = p.ringRadius;
                e.ringIdx = p.ringIdx;
            }
            if (rng() < eliteChance) {
                e.elite = true;
                e.hp = Math.round(e.hp * 1.8);
                e.maxHp = e.hp;
                e.w = 36;
                e.h = 30;
            }
            enemies.push(e);
        }

        waveBannerText = `WAVE ${wNum} • ${formation.name}`;
        waveBannerTimer = 110;
    }

    // Enemy fire starts gentle and tightens into the original cadence by wave 7:
    // early waves hold their shots longer and drop them less often.
    function enemyFireRelief(w) {
        return Math.max(0, 1 - w / 7);
    }

    function makeEnemy(x, y, tier, hpBoost, mode, phase, wNum) {
        const baseHp = tier === 2 ? 2 : (tier === 1 ? 2 : 1);
        return {
            x, y,
            homeX: x,
            homeY: y,
            tier, // 0: scout, 1: armored, 2: dive-bomber
            hp: baseHp + hpBoost,
            maxHp: baseHp + hpBoost,
            w: 32,
            h: 26,
            mode,
            phase,
            elite: false,
            flash: 0,
            diving: false,
            diveVx: 0,
            diveVy: 0,
            fireCd: Math.round((70 + Math.random() * 190) * (1 + enemyFireRelief(wNum) * 0.9)),
        };
    }

    function resetGame(targetState) {
        state = targetState;
        score = 0;
        wave = 1;
        lives = 3;
        scoreSubmitted = false;
        prevRunHigh = highScore;
        newBestTriggered = false;
        lastSecReady = null;
        clearNewBestClasses();
        bullets = [];
        enemyBullets = [];
        pickups = [];
        particles = [];
        popups = [];
        splats = [];
        warpPending = false;
        warpTimer = 0;
        player.x = W / 2;
        player.y = H - 56;
        player.vx = 0;
        player.vy = 0;
        player.weaponLevel = 1;
        player.weapon = 'blaster';
        player.plasma = false;
        player.satellites = 0;
        player.missiles = 0;
        player.missileCd = 0;
        player.shield = false;
        player.heat = 0;
        player.overheated = false;
        player.fireCd = 0;
        player.secondaryCd = 0;
        player.invuln = 60;
        syncSecondaryReadyClass();
        spawnWave(1);
        updateHUD();
    }

    function startNewGame() {
        if (hasLanding && !isArcadeOnly() && window.__pacbrowseWorkMode) return;
        sfx.ensureCtx();
        preloadSamples();
        document.body.classList.add('game-active');
        hideOverlay();
        resetGame('playing');
        if (btnPause) btnPause.textContent = '⏸ Pause';
        setTimeout(resizeCanvas, 20);
        if (stageWrap) stageWrap.focus();
    }

    function togglePause() {
        if (state === 'playing') {
            state = 'paused';
            if (btnPause) btnPause.textContent = '▶ Resume';
            showOverlay('PAUSED', 'Press Space / P to resume or Switch Game', 'Resume', true);
        } else if (state === 'paused') {
            state = 'playing';
            if (btnPause) btnPause.textContent = '⏸ Pause';
            hideOverlay();
            if (stageWrap) stageWrap.focus();
        }
    }

    function exitToLanding() {
        document.body.classList.remove('invaders-active');
        if (isArcadeOnly()) {
            if (state === 'playing' || state === 'paused') submitFinalScore();
            if (window.ipc && typeof window.ipc.postMessage === 'function') {
                window.ipc.postMessage(JSON.stringify({ type: 'toggle_work_mode' }));
            }
            return;
        }
        if (!hasLanding) return;
        if (state === 'playing' || state === 'paused') submitFinalScore();
        clearNewBestClasses();
        lastSecReady = null;
        if (stageWrap) stageWrap.classList.remove('secondary-ready');
        if (canvasFrame) canvasFrame.classList.remove('secondary-ready');
        document.body.classList.remove('game-active');
        hideOverlay();
        resetGame('attract');
        setTimeout(resizeCanvas, 20);
    }

    function firePlayerWeapon() {
        if (player.overheated || player.fireCd > 0) return;
        const lvl = player.weaponLevel;
        const speed = player.plasma ? -11.5 : -9.5;
        const dmg = player.plasma ? 2 : 1;
        const def = WEAPON_DEFS[player.weapon] || WEAPON_DEFS.blaster;
        const col = player.plasma ? '#f472b6' : def.color;

        const addBolt = (ox, oy, vx, vy, opts = {}) => {
            bullets.push({
                x: player.x + ox,
                y: player.y + oy,
                vx, vy, dmg, col,
                plasma: player.plasma,
                kind: player.weapon,
                ...opts,
            });
        };

        if (player.weapon === 'laser') {
            // Focused piercing beams: narrow but hits through multiple targets.
            if (lvl <= 3) {
                addBolt(0, -16, 0, speed * 1.25, { pierce: true });
            } else if (lvl === 4) {
                addBolt(-7, -14, 0, speed * 1.25, { pierce: true });
                addBolt(7, -14, 0, speed * 1.25, { pierce: true });
            } else {
                addBolt(0, -18, 0, speed * 1.3, { pierce: true, dmg: dmg + 1 });
                addBolt(-9, -12, 0, speed * 1.25, { pierce: true });
                addBolt(9, -12, 0, speed * 1.25, { pierce: true });
            }
        } else if (player.weapon === 'lightning') {
            // Jagged bolts fanning out; count grows with level.
            const n = Math.min(5, lvl);
            for (let i = 0; i < n; i++) {
                const spread = (i - (n - 1) / 2) * 1.2;
                addBolt(spread * 6, -12, spread, speed * 0.95, { zig: i * 2.1 });
            }
        } else if (lvl === 1) {
            addBolt(0, -16, 0, speed);
        } else if (lvl === 2) {
            addBolt(-9, -12, 0, speed);
            addBolt(9, -12, 0, speed);
        } else if (lvl === 3) {
            addBolt(0, -16, 0, speed);
            addBolt(-11, -10, -1.1, speed);
            addBolt(11, -10, 1.1, speed);
        } else if (lvl === 4) {
            addBolt(-7, -14, -0.35, speed);
            addBolt(7, -14, 0.35, speed);
            addBolt(-15, -8, -1.7, speed);
            addBolt(15, -8, 1.7, speed);
        } else {
            addBolt(0, -18, 0, speed);
            addBolt(-10, -13, -0.9, speed);
            addBolt(10, -13, 0.9, speed);
            addBolt(-17, -7, -2.1, speed);
            addBolt(17, -7, 2.1, speed);
        }

        player.fireCd = player.plasma ? 8 : 9;
        muzzleFlash = 5;
        player.heat = Math.min(100, player.heat + (player.plasma ? 7.5 : 5.5));
        if (player.heat >= 100) {
            player.overheated = true;
            addPopup(player.x, player.y - 26, 'OVERHEAT!', '#fb7185');
        }
        if (state === 'playing') sfx.shoot(lvl);
    }

    // Secondary weapon (right mouse button): slow, heavy, piercing plasma orb.
    function fireSecondary() {
        if (player.overheated || player.secondaryCd > 0) return;
        player.secondaryCd = 42;
        player.heat = Math.min(100, player.heat + 16);
        if (player.heat >= 100) {
            player.overheated = true;
            addPopup(player.x, player.y - 26, 'OVERHEAT!', '#fb7185');
        }
        bullets.push({
            x: player.x,
            y: player.y - 22,
            vx: 0,
            vy: -7.4,
            dmg: 4,
            col: '#e879f9',
            plasma: true,
            kind: 'secondary',
            pierce: true,
        });
        if (state === 'playing') sfx.secondary();
        syncSecondaryReadyClass();
    }

    function damagePlayer() {
        if (player.invuln > 0) return;
        if (player.shield) {
            player.shield = false;
            player.invuln = 65;
            screenShake = 8;
            spawnParticles(player.x, player.y, '#22d3ee', 18, 4.2);
            addPopup(player.x, player.y - 22, 'SHIELD BROKEN!', '#22d3ee');
            sfx.hit();
            return;
        }
        lives--;
        player.weaponLevel = Math.max(1, player.weaponLevel - 1);
        player.plasma = false;
        player.invuln = 110;
        screenShake = 14;
        spawnParticles(player.x, player.y, '#fb7185', 26, 4.8);
        sfx.playerHit();
        updateHUD();
        if (lives <= 0) {
            state = 'gameover';
            submitFinalScore();
            showOverlay('GAME OVER', `Final Score: ${score}  •  Wave ${wave}`, 'Play Again', true);
        }
    }

    function maybeDropPickup(x, y, tier) {
        const r = Math.random();
        if (r < (tier === 2 ? 0.24 : 0.12)) {
            const types = [
                'weapon', 'weapon',
                'laser', 'lightning',
                'plasma', 'shield',
                'star', 'drumstick',
                'satellite', 'missile',
            ];
            const type = types[Math.floor(Math.random() * types.length)];
            pickups.push({ x, y, vy: 1.85, type, bob: Math.random() * 6 });
        } else if (r < 0.34) {
            pickups.push({ x, y, vy: 1.9, type: 'drumstick', bob: Math.random() * 6 });
        }
    }

    function updateAttractAI() {
        const targetX = W / 2 + Math.sin(tickCount * 0.028) * 210;
        player.x += (targetX - player.x) * 0.06;
        player.y = H - 56 + Math.sin(tickCount * 0.04) * 10;
        player.tilt = (targetX - player.x) * 0.015;
        if (tickCount % 14 === 0 && enemies.length > 0) {
            firePlayerWeapon();
            player.heat = Math.min(40, player.heat);
        }
    }

    function stepGame() {
        const turbo = getTurboMult();
        tickCount++;

        // Marching beat: the classic four-note loop, quicker as the swarm thins.
        if (state === 'playing' && (enemies.length > 0 || boss)) {
            const remaining = enemies.length + (boss ? 8 : 0);
            const interval = Math.max(7, Math.min(40, 6 + remaining * 1.5));
            if (++marchTick >= interval) {
                marchTick = 0;
                marchStep = (marchStep + 1) % 4;
                playSample('fastinvader' + (marchStep + 1), { channel: 'sirens', vol: 0.20, maxVoices: 1 });
            }
        } else {
            marchTick = 0;
        }

        if (screenShake > 0) screenShake *= 0.86;
        if (waveBannerTimer > 0) waveBannerTimer--;
        if (muzzleFlash > 0) muzzleFlash--;
        if (streakTimer > 0) {
            streakTimer--;
            if (streakTimer <= 0) killStreak = 0;
        }
        for (let i = shockwaves.length - 1; i >= 0; i--) {
            shockwaves[i].r += shockwaves[i].speed;
            if (shockwaves[i].r >= shockwaves[i].maxR) shockwaves.splice(i, 1);
        }
        if (state === 'playing' && tickCount % 2 === 0 && Math.abs(player.tilt) > 0.03) {
            playerTrail.push({ x: player.x, y: player.y + 12, life: 12, col: getPlayerColor() });
            if (playerTrail.length > 8) playerTrail.shift();
        }
        for (let i = playerTrail.length - 1; i >= 0; i--) {
            playerTrail[i].life--;
            if (playerTrail[i].life <= 0) playerTrail.splice(i, 1);
        }
        if (zoneBannerTimer > 0) zoneBannerTimer--;

        // Starfield (warps into hyperspace streaks between waves)
        const starBoost = warpPending ? 6 : 1;
        stars.forEach(s => {
            s.y += s.sp * turbo * starBoost;
            if (s.y > H) {
                s.y = -4;
                s.x = Math.random() * W;
            }
        });

        // Parallax planets & comets
        planets.forEach(p => { p.y += p.sp * turbo; });
        for (let i = planets.length - 1; i >= 0; i--) {
            if (planets[i].y - planets[i].r > H + 40) planets.splice(i, 1);
        }
        if (planets.length < 2 && Math.random() < 0.002) spawnPlanet(false);
        if (comets.length < 2 && Math.random() < 0.005) {
            comets.push({
                x: Math.random() * W * 0.8,
                y: -10 + Math.random() * H * 0.3,
                vx: 3.2 + Math.random() * 2.4,
                vy: 1.8 + Math.random() * 1.2,
                life: 1,
            });
        }
        for (let i = comets.length - 1; i >= 0; i--) {
            const c = comets[i];
            c.x += c.vx;
            c.y += c.vy;
            c.life -= 0.012;
            if (c.life <= 0) comets.splice(i, 1);
        }

        // Zone ambient motes (embers rise, snow falls, spores/dust drift)
        {
            const zm = currentZone().mote;
            for (const m of zoneMotes) {
                if (zm.kind === 'ember') {
                    m.y -= m.sp;
                    m.x += Math.sin(tickCount * 0.02 + m.phase) * 0.3;
                } else {
                    m.y += m.sp * (zm.kind === 'spore' ? 0.5 : 1);
                    m.x += Math.cos(tickCount * 0.012 + m.phase) * 0.22;
                }
                if (m.y < -8) { m.y = H + 8; m.x = Math.random() * W; }
                if (m.y > H + 8) { m.y = -8; m.x = Math.random() * W; }
            }
        }

        if (state === 'paused' || state === 'gameover') return;

        // Player movement & firing
        if (state === 'attract') {
            updateAttractAI();
        } else {
            let mx = 0;
            let my = 0;
            if (keys.has('ArrowLeft') || keys.has('a') || keys.has('A')) mx -= 1;
            if (keys.has('ArrowRight') || keys.has('d') || keys.has('D')) mx += 1;
            if (keys.has('ArrowUp') || keys.has('w') || keys.has('W')) my -= 1;
            if (keys.has('ArrowDown') || keys.has('s') || keys.has('S')) my += 1;
            mx += joyVec.x + dpadVec.x;
            my += joyVec.y + dpadVec.y;

            // Poll native gamepad if connected
            const gps = navigator.getGamepads ? navigator.getGamepads() : [];
            let gpFire = false;
            for (const gp of gps) {
                if (!gp) continue;
                if (Math.abs(gp.axes[0] || 0) > 0.2) mx += gp.axes[0];
                if (Math.abs(gp.axes[1] || 0) > 0.2) my += gp.axes[1];
                if ((gp.buttons[0] && gp.buttons[0].pressed) || (gp.buttons[7] && gp.buttons[7].pressed)) gpFire = true;
            }

            const mag = Math.hypot(mx, my);
            if (mag > 1) { mx /= mag; my /= mag; }

            const speed = 5.4 * turbo;
            // Mouse steering: the ship follows the cursor automatically; any
            // keyboard / stick input takes over while it is held.
            const usePointer = pointerTarget && (pointerFromMouse || pointerDown) && mag < 0.15;
            if (usePointer) {
                const dx = pointerTarget.x - player.x;
                const dy = pointerTarget.y - player.y;
                player.x += Math.max(-speed * 1.4, Math.min(speed * 1.4, dx * 0.28));
                player.y += Math.max(-speed * 1.4, Math.min(speed * 1.4, dy * 0.28));
                player.tilt = Math.max(-0.35, Math.min(0.35, dx * 0.015));
            } else {
                player.x += mx * speed;
                player.y += my * speed;
                player.tilt += (mx * 0.32 - player.tilt) * 0.2;
            }

            player.x = Math.max(24, Math.min(W - 24, player.x));
            player.y = Math.max(H * 0.45, Math.min(H - 28, player.y));

            const tvAutoFire = !!(window.__PACBROWSE_TV_MODE && !player.overheated && player.heat < 74 && (enemies.length > 0 || boss));
            const firing = keys.has(' ') || keys.has('z') || keys.has('Z') || pointerDown || gpFire || tvAutoFire;
            if (firing) {
                firePlayerWeapon();
            } else {
                player.heat = Math.max(0, player.heat - (player.overheated ? 1.35 : 2.1));
                if (player.overheated && player.heat <= 15) player.overheated = false;
            }
        }

        if (pointerSecondary) fireSecondary();

        if (player.fireCd > 0) player.fireCd--;
        if (player.secondaryCd > 0) player.secondaryCd--;
        syncSecondaryReadyClass();
        if (player.invuln > 0) player.invuln--;
        if (player.overheated) {
            player.heat = Math.max(0, player.heat - 1.35);
            if (player.heat <= 15) player.overheated = false;
        }

        // Satellite helpers: orbit and fire alongside the main weapon
        satelliteAngle += 0.05 * turbo;
        if (state === 'playing' && player.satellites > 0 && tickCount % 24 === 0 && (enemies.length > 0 || boss)) {
            for (let s = 0; s < player.satellites; s++) {
                const ang = satelliteAngle + s * Math.PI;
                bullets.push({
                    x: player.x + Math.cos(ang) * 34,
                    y: player.y + Math.sin(ang) * 16,
                    vx: 0,
                    vy: -8.5,
                    dmg: 1,
                    col: '#fbbf24',
                    plasma: false,
                    kind: 'satellite',
                });
            }
        }

        // Homing missiles
        if (state === 'playing' && player.missiles > 0) {
            player.missileCd -= turbo;
            if (player.missileCd <= 0 && (enemies.length > 0 || boss)) {
                player.missiles--;
                player.missileCd = 40;
                bullets.push({
                    x: player.x,
                    y: player.y - 10,
                    vx: (Math.random() - 0.5) * 2,
                    vy: -6,
                    dmg: 3,
                    col: '#fb923c',
                    plasma: false,
                    kind: 'missile',
                    homing: true,
                });
            }
        }

        // Bullets
        for (let i = bullets.length - 1; i >= 0; i--) {
            const b = bullets[i];
            if (b.homing) {
                // Steer toward the nearest enemy (or the boss).
                let target = boss;
                let best = target ? Math.hypot(target.x - b.x, target.y - b.y) : Infinity;
                for (const e of enemies) {
                    const d = Math.hypot(e.x - b.x, e.y - b.y);
                    if (d < best) { best = d; target = e; }
                }
                if (target) {
                    const ang = Math.atan2(target.y - b.y, target.x - b.x);
                    b.vx += Math.cos(ang) * 0.4 * turbo;
                    b.vy += Math.sin(ang) * 0.4 * turbo;
                    const sp = Math.hypot(b.vx, b.vy);
                    const maxSp = 9.5;
                    if (sp > maxSp) {
                        b.vx = b.vx / sp * maxSp;
                        b.vy = b.vy / sp * maxSp;
                    }
                }
            }
            b.x += b.vx * turbo;
            b.y += b.vy * turbo;
            if (b.y < -20 || b.x < -20 || b.x > W + 20 || b.y > H + 20) {
                bullets.splice(i, 1);
            }
        }

        // Formation motion & Enemies
        const swarmDx = Math.sin(tickCount * 0.022) * 34;
        const swarmDy = Math.sin(tickCount * 0.045) * 6;
        for (let i = enemies.length - 1; i >= 0; i--) {
            const e = enemies[i];
            if (e.flash > 0) e.flash--;

            if (e.diving) {
                e.x += e.diveVx * turbo;
                e.y += e.diveVy * turbo;
                e.diveVy += 0.03 * turbo;
                if (e.y > H + 30) {
                    e.diving = false;
                    e.y = -24;
                    e.x = e.homeX + swarmDx;
                }
            } else if (e.mode === 'ring') {
                e.phase += (e.ringIdx === 0 ? 0.018 : -0.013) * turbo;
                const tx = W / 2 + Math.cos(e.phase) * e.ringRadius;
                const ty = 152 + Math.sin(e.phase) * (e.ringRadius * 0.52);
                e.x += (tx - e.x) * 0.14;
                e.y += (ty - e.y) * 0.14;
            } else if (e.mode === 'sine') {
                const tx = e.homeX + Math.sin(tickCount * 0.035 + e.phase) * 44;
                const ty = e.homeY + Math.cos(tickCount * 0.05 + e.phase) * 14;
                e.x += (tx - e.x) * 0.16;
                e.y += (ty - e.y) * 0.16;
            } else {
                const tx = e.homeX + swarmDx;
                const ty = e.homeY + swarmDy;
                e.x += (tx - e.x) * 0.18;
                e.y += (ty - e.y) * 0.18;
            }

            // Occasional dive bomber
            if (state === 'playing' && !e.diving && e.tier === 2 && Math.random() < 0.0015 * (1 + wave * 0.18)) {
                e.diving = true;
                const ang = Math.atan2(player.y - e.y, player.x - e.x);
                e.diveVx = Math.cos(ang) * 2.5;
                e.diveVy = Math.max(1.8, Math.sin(ang) * 2.5);
            }

            // Egg / Plasma Drop
            e.fireCd -= turbo;
            if (e.fireCd <= 0) {
                const relief = enemyFireRelief(wave);
                e.fireCd = (Math.max(28, 150 - wave * 5) + Math.random() * Math.max(45, 130 - wave * 4)) * (1 + relief * 0.35) * (e.elite ? 0.65 : 1);
                if (Math.random() < Math.min(0.85, 0.4 + wave * 0.03 - relief * 0.1)) {
                    enemyBullets.push({
                        x: e.x,
                        y: e.y + 12,
                        vx: (e.tier === 2 ? (player.x - e.x) * 0.004 : 0),
                        vy: 2.7 + Math.min(3.6, wave * 0.18),
                        egg: true,
                    });
                }
            }

            // Bullet vs Enemy
            for (let j = bullets.length - 1; j >= 0; j--) {
                const b = bullets[j];
                if (Math.abs(b.x - e.x) < 18 && Math.abs(b.y - e.y) < 16) {
                    e.hp -= b.dmg;
                    e.flash = 6;
                    if (!b.plasma && !b.pierce) bullets.splice(j, 1);
                    else b.dmg = Math.max(1, b.dmg - 1);
                    if (e.hp <= 0) {
                        const basePts = (e.tier === 2 ? 250 : e.tier === 1 ? 150 : 100) + (wave - 1) * 10 + (e.elite ? 300 : 0);
                        const col = e.tier === 2 ? '#fb7185' : e.tier === 1 ? '#c084fc' : '#22d3ee';
                        if (state === 'playing') {
                            killStreak++;
                            streakTimer = 84;
                            const mult = killStreak >= 12 ? 4 : (killStreak >= 7 ? 3 : (killStreak >= 3 ? 2 : 1));
                            const pts = basePts * mult;
                            addScore(pts);
                            addPopup(e.x, e.y, mult > 1 ? `+${pts} ×${mult}` : `+${pts}`, e.elite ? '#fbbf24' : (mult >= 3 ? '#38bdf8' : '#fde047'));
                            sfx.cluck();
                            if (killStreak >= 3) sfx.streakChime(killStreak);
                            maybeDropPickup(e.x, e.y, e.elite ? 2 : e.tier);
                        }
                        spawnShockwave(e.x, e.y, e.elite ? '#fbbf24' : col, e.elite ? 62 : 36, e.elite ? 4 : 2.5, e.elite ? 4.2 : 3.2);
                        spawnFeathers(e.x, e.y, col, e.tier === 2 ? 12 : 8);
                        spawnParticles(e.x, e.y, '#ffffff', 4, 2.4);
                        enemies.splice(i, 1);
                        break;
                    } else {
                        if (state === 'playing') sfx.hit();
                        spawnParticles(b.x, b.y, '#ffffff', 4, 2);
                    }
                }
            }

            // Player collision with enemy
            if (state === 'playing' && enemies[i] && Math.abs(player.x - e.x) < 24 && Math.abs(player.y - e.y) < 22) {
                damagePlayer();
                spawnParticles(e.x, e.y, '#fb7185', 14, 3.5);
                enemies.splice(i, 1);
            }
        }

        // Boss Logic
        if (boss && boss.enterT > 0) {
            // Dramatic entrance: ease into position, invulnerable, no fire.
            boss.enterT--;
            boss.y += (boss.targetY - boss.y) * 0.045;
            if (boss.enterT === 0) boss.y = boss.targetY;
        } else if (boss) {
            if (boss.flash > 0) boss.flash--;
            if (boss.y < boss.targetY) {
                boss.y += 1.8 * turbo;
            } else {
                boss.x += boss.vx * turbo;
                if (boss.x < 75 || boss.x > W - 75) boss.vx *= -1;
            }
            // Bosses also speed up as the waves climb.
            const bossRate = Math.max(0.55, 1 - wave * 0.02);
            boss.fireTimer -= turbo;
            if (boss.fireTimer <= 0) {
                boss.phase = (boss.phase + 1) % 3;
                if (boss.phase === 0) {
                    for (let a = -2; a <= 2; a++) {
                        enemyBullets.push({ x: boss.x + a * 18, y: boss.y + 34, vx: a * 0.75, vy: 3.6, egg: true });
                    }
                    boss.fireTimer = 50 * bossRate;
                } else if (boss.phase === 1) {
                    const ang = Math.atan2(player.y - boss.y, player.x - boss.x);
                    for (let k = -2; k <= 2; k++) {
                        const a = ang + k * 0.18;
                        enemyBullets.push({ x: boss.x, y: boss.y + 30, vx: Math.cos(a) * 4.2, vy: Math.sin(a) * 4.2, egg: false });
                    }
                    boss.fireTimer = 42 * bossRate;
                } else {
                    for (let a = -3; a <= 3; a++) {
                        enemyBullets.push({ x: boss.x, y: boss.y + 26, vx: a * 1.2, vy: 3.3, egg: false });
                    }
                    boss.fireTimer = 65 * bossRate;
                }
            }

            for (let j = bullets.length - 1; j >= 0; j--) {
                const b = bullets[j];
                if (Math.abs(b.x - boss.x) < boss.w * 0.5 && Math.abs(b.y - boss.y) < boss.h * 0.5) {
                    boss.hp -= b.dmg;
                    boss.flash = 5;
                    if (bossGhostHp < boss.hp) bossGhostHp = boss.hp;
                    if (!b.pierce) bullets.splice(j, 1);
                    else b.dmg = Math.max(1, b.dmg - 1);
                    spawnParticles(b.x, b.y, '#fde047', 4, 2.2);
                    if (boss.hp <= 0) {
                        const pts = 2500 + wave * 250;
                        if (state === 'playing') {
                            addScore(pts);
                            addPopup(boss.x, boss.y, `BOSS DEFEATED +${pts}!`, '#ffd700');
                            sfx.waveClear();
                            sfx.bossBoom();
                            pickups.push({ x: boss.x - 24, y: boss.y, vy: 1.7, type: 'weapon', bob: 0 });
                            pickups.push({ x: boss.x + 24, y: boss.y, vy: 1.7, type: 'star', bob: 1 });
                        }
                        screenShake = 18;
                        spawnShockwave(boss.x, boss.y, '#ffd700', 180, 7, 8.5);
                        spawnShockwave(boss.x, boss.y, '#fb7185', 140, 5, 6.2);
                        spawnParticles(boss.x, boss.y, '#fb7185', 45, 5.5);
                        spawnParticles(boss.x, boss.y, '#ffd700', 30, 4.2);
                        spawnFeathers(boss.x, boss.y, '#fb7185', 24);
                        boss = null;
                        bossGhostHp = 0;
                        break;
                    }
                }
            }
        }

        // Enemy Bullets vs Player
        for (let i = enemyBullets.length - 1; i >= 0; i--) {
            const eb = enemyBullets[i];
            eb.x += eb.vx * turbo;
            eb.y += eb.vy * turbo;
            if (eb.y > H + 20 || eb.x < -20 || eb.x > W + 20) {
                if (eb.egg && eb.y > H + 20) addSplat(eb.x);
                enemyBullets.splice(i, 1);
                continue;
            }
            if (state === 'playing' && Math.abs(eb.x - player.x) < 16 && Math.abs(eb.y - player.y) < 16) {
                enemyBullets.splice(i, 1);
                damagePlayer();
            }
        }

        // Pickups
        for (let i = pickups.length - 1; i >= 0; i--) {
            const p = pickups[i];
            p.y += p.vy * turbo;
            p.bob += 0.1;
            if (p.y > H + 20) {
                pickups.splice(i, 1);
                continue;
            }
            if (Math.abs(p.x - player.x) < 24 && Math.abs(p.y - player.y) < 24) {
                if (state === 'playing') {
                    sfx.powerup();
                    if (p.type === 'weapon') {
                        player.weaponLevel = Math.min(5, player.weaponLevel + 1);
                        addScore(150);
                        addPopup(p.x, p.y, `WEAPON LVL ${player.weaponLevel}!`, '#38bdf8');
                    } else if (p.type === 'laser') {
                        player.weapon = 'laser';
                        addScore(200);
                        addPopup(p.x, p.y, 'LASER CANNON!', '#a78bfa');
                    } else if (p.type === 'lightning') {
                        player.weapon = 'lightning';
                        addScore(200);
                        addPopup(p.x, p.y, 'LIGHTNING FRYER!', '#fde047');
                    } else if (p.type === 'satellite') {
                        player.satellites = Math.min(2, player.satellites + 1);
                        addScore(200);
                        addPopup(p.x, p.y, `SATELLITE x${player.satellites}!`, '#fbbf24');
                    } else if (p.type === 'missile') {
                        player.missiles = Math.min(6, player.missiles + 3);
                        addScore(150);
                        addPopup(p.x, p.y, 'MISSILES +3!', '#fb923c');
                    } else if (p.type === 'plasma') {
                        player.plasma = true;
                        addScore(200);
                        addPopup(p.x, p.y, 'PLASMA OVERDRIVE!', '#f472b6');
                    } else if (p.type === 'shield') {
                        player.shield = true;
                        addScore(150);
                        addPopup(p.x, p.y, 'ENERGY SHIELD!', '#22d3ee');
                    } else if (p.type === 'star') {
                        addScore(500);
                        addPopup(p.x, p.y, '+500 STAR!', '#ffd700');
                    } else {
                        addScore(250);
                        addPopup(p.x, p.y, '+250 YUM!', '#fb923c');
                    }
                }
                spawnParticles(p.x, p.y, '#fde047', 10, 2.8);
                pickups.splice(i, 1);
            }
        }

        // Particles & Popups
        for (let i = particles.length - 1; i >= 0; i--) {
            const pt = particles[i];
            if (pt.kind === 'feather') {
                // Feathers flutter: drag, light gravity and a gentle sway.
                pt.vx *= 0.985;
                pt.vy = pt.vy * 0.985 + 0.012;
                pt.sway += 0.08;
                pt.x += pt.vx + Math.sin(pt.sway) * 0.35;
                pt.y += pt.vy;
                pt.rot += pt.vr;
            } else {
                pt.x += pt.vx;
                pt.y += pt.vy;
            }
            pt.life -= pt.decay;
            if (pt.life <= 0) particles.splice(i, 1);
        }
        for (let i = popups.length - 1; i >= 0; i--) {
            const pp = popups[i];
            pp.y -= 0.7;
            pp.life -= 0.02;
            if (pp.life <= 0) popups.splice(i, 1);
        }

        // Egg splats fade on the "glass"
        for (let i = splats.length - 1; i >= 0; i--) {
            splats[i].life -= 0.004;
            if (splats[i].life <= 0) splats.splice(i, 1);
        }

        // Next Wave (with warp transition)
        if (enemies.length === 0 && !boss && !warpPending) {
            warpPending = true;
            warpTimer = WARP_LEN;
            if (state === 'playing') {
                sfx.waveClear();
                sfx.warp();
                addScore(300);
            }
        }
        if (warpPending) {
            warpTimer--;
            if (warpTimer <= 0) {
                warpPending = false;
                wave++;
                if (state !== 'playing' && wave > 6) wave = 1;
                spawnWave(wave);
                updateHUD();
            }
        }
    }

    // --- Painted enemy sprites (assets/art/enemy-*.webp) ---
    // Raster flock generated for arcade mode (see
    // docs/neon-invaders-enemy-art.md). Sprites are preferred once loaded;
    // the procedural vector bird in drawChicken below stays as the
    // fallback for the first frames / if art fails to load, mirroring the
    // zone-backdrop pattern. Hit-flash white silhouettes are pre-rendered
    // once per sprite (no per-frame compositing), and wing-flap is faked
    // with a slight squash so a still sprite still feels alive.
    const ENEMY_SPRITES = {
        0: { file: 'enemy-scout.webp' },
        1: { file: 'enemy-armored.webp' },
        2: { file: 'enemy-bomber.webp' },
        boss: { file: 'enemy-boss.webp' },
    };
    for (const spr of Object.values(ENEMY_SPRITES)) {
        spr.img = null;
        spr.flashImg = null;
        const img = new Image();
        img.onload = () => {
            spr.img = img;
            const cv = document.createElement('canvas');
            cv.width = img.naturalWidth || img.width;
            cv.height = img.naturalHeight || img.height;
            const g = cv.getContext('2d');
            g.drawImage(img, 0, 0);
            g.globalCompositeOperation = 'source-in';
            g.fillStyle = '#ffffff';
            g.fillRect(0, 0, cv.width, cv.height);
            spr.flashImg = cv;
        };
        // Root-relative, like getZoneArt: resolves against the internal
        // page origin on desktop and Android.
        img.src = `/${spr.file}`;
    }

    // Returns true when a loaded sprite was drawn. SIZE is the sprite
    // frame in enemy units; the painted subject fills ~90% of the frame,
    // so this matches the old vector bird's ~44-unit wingspan footprint.
    function drawEnemySprite(x, y, tier, flash, scale, opts) {
        const spr = opts.boss ? ENEMY_SPRITES.boss : ENEMY_SPRITES[tier];
        if (!spr || !spr.img) return false;
        const t = tickCount;
        const flap = Math.sin(t * 0.25 + x * 0.05);
        const bob = Math.sin(t * 0.12 + x * 0.03) * 0.7;
        const SIZE = 54;
        ctx.save();
        ctx.translate(x, y + bob * scale);
        ctx.rotate(Math.sin(t * 0.12 + x * 0.03) * 0.03);
        ctx.scale(scale * (1 - flap * 0.025), scale * (1 + flap * 0.045));

        // Elite aura stays procedural so it signals elite on any art set.
        if (opts.elite) {
            const pulse = 0.5 + 0.5 * Math.sin(t * 0.15);
            ctx.strokeStyle = `rgba(253, 224, 71, ${0.3 + pulse * 0.4})`;
            ctx.lineWidth = 1.4;
            ctx.beginPath();
            ctx.arc(0, 2, SIZE * 0.52 + pulse * 2.5, 0, Math.PI * 2);
            ctx.stroke();
            ctx.strokeStyle = 'rgba(253, 224, 71, 0.25)';
            ctx.beginPath();
            ctx.arc(0, 2, SIZE * 0.44, t * 0.06, t * 0.06 + Math.PI * 1.4);
            ctx.stroke();
        }

        ctx.drawImage(spr.img, -SIZE / 2, -SIZE / 2, SIZE, SIZE);

        // Hit flash: pre-rendered white silhouette over the sprite.
        if (flash > 0 && spr.flashImg) {
            ctx.globalAlpha = Math.min(1, flash / 4) * 0.95;
            ctx.drawImage(spr.flashImg, -SIZE / 2, -SIZE / 2, SIZE, SIZE);
            ctx.globalAlpha = 1;
        }

        // Damage cracks once below half health (same tell as the fallback).
        if (opts.hpRatio !== undefined && opts.hpRatio < 0.5 && flash === 0 && !opts.elite) {
            ctx.strokeStyle = 'rgba(2, 6, 23, 0.55)';
            ctx.lineWidth = 1.2;
            ctx.beginPath();
            ctx.moveTo(-7, -1);
            ctx.lineTo(-3, 7);
            ctx.lineTo(-9, 12);
            ctx.stroke();
        }
        ctx.restore();
        return true;
    }

    function drawChicken(x, y, tier, flash, scale = 1, opts = {}) {
        // Painted sprite when loaded; procedural vector bird otherwise.
        if (drawEnemySprite(x, y, tier, flash, scale, opts)) return;
        const elite = !!opts.elite;
        const hpRatio = opts.hpRatio === undefined ? 1 : opts.hpRatio;
        const t = tickCount;
        const flap = Math.sin(t * 0.25 + x * 0.05);
        const bob = Math.sin(t * 0.12 + x * 0.03) * 0.7;

        const base = tier === 2 ? '#fb7185' : tier === 1 ? '#c084fc' : '#22d3ee';
        const wing = tier === 2 ? '#f43f5e' : tier === 1 ? '#a855f7' : '#0ea5e9';
        const dark = tier === 2 ? '#7f1d1d' : tier === 1 ? '#4c1d95' : '#0e7490';
        const eyeCol = tier === 2 ? '#fde047' : tier === 1 ? '#f0abfc' : '#67e8f9';
        const bodyCol = flash > 0 ? '#ffffff' : base;
        const wingCol = flash > 0 ? '#ffffff' : wing;

        ctx.save();
        ctx.translate(x, y);
        ctx.scale(scale, scale);

        // Elite aura
        if (elite) {
            const pulse = 0.5 + 0.5 * Math.sin(t * 0.15);
            ctx.strokeStyle = `rgba(253, 224, 71, ${0.3 + pulse * 0.4})`;
            ctx.lineWidth = 1.4;
            ctx.beginPath();
            ctx.arc(0, 1, 23 + pulse * 2.5, 0, Math.PI * 2);
            ctx.stroke();
            ctx.strokeStyle = 'rgba(253, 224, 71, 0.25)';
            ctx.beginPath();
            ctx.arc(0, 1, 19, t * 0.06, t * 0.06 + Math.PI * 1.4);
            ctx.stroke();
        }

        // Tail feathers
        ctx.fillStyle = dark;
        ctx.beginPath();
        ctx.moveTo(-5, 5);
        ctx.lineTo(-20, 1 + flap * 1.2);
        ctx.lineTo(-15, 7);
        ctx.lineTo(-21, 12 + flap * 1.2);
        ctx.lineTo(-5, 11);
        ctx.closePath();
        ctx.fill();

        // Wings (animated flap)
        [-1, 1].forEach(side => {
            ctx.save();
            ctx.translate(side * 9, -1 + bob);
            ctx.rotate(side * (0.3 + flap * 0.3));
            ctx.fillStyle = wingCol;
            ctx.beginPath();
            ctx.ellipse(side * 5.5, 1, 8.5, 4.5, side * 0.35, 0, Math.PI * 2);
            ctx.fill();
            ctx.strokeStyle = dark;
            ctx.lineWidth = 0.8;
            for (let f = 1; f <= 2; f++) {
                ctx.beginPath();
                ctx.moveTo(side * 3, 1 + f * 1.4);
                ctx.lineTo(side * (8 + f * 1.6), 1 + f * 1.6);
                ctx.stroke();
            }
            ctx.restore();
        });

        // Body
        ctx.fillStyle = bodyCol;
        ctx.beginPath();
        ctx.ellipse(0, 2 + bob, 10.5, 11.5, 0, 0, Math.PI * 2);
        ctx.fill();
        ctx.fillStyle = 'rgba(255, 255, 255, 0.22)';
        ctx.beginPath();
        ctx.ellipse(-3, -1 + bob, 4.8, 6.5, -0.35, 0, Math.PI * 2);
        ctx.fill();

        // Tier gear
        if (tier === 1) {
            // Armored chest plate + rivets
            ctx.fillStyle = 'rgba(15, 23, 42, 0.6)';
            ctx.beginPath();
            ctx.ellipse(0, 5 + bob, 7.5, 6.5, 0, 0, Math.PI);
            ctx.fill();
            ctx.fillStyle = '#e2e8f0';
            [-4, 0, 4].forEach(ox => {
                ctx.beginPath();
                ctx.arc(ox, 6 + bob, 0.9, 0, Math.PI * 2);
                ctx.fill();
            });
        } else if (tier === 2) {
            // Jetpack + exhaust flame
            ctx.fillStyle = '#334155';
            ctx.fillRect(-4.5, 9 + bob, 9, 5);
            const flick = 4 + Math.random() * 5;
            ctx.fillStyle = '#fb923c';
            ctx.beginPath();
            ctx.moveTo(-3, 14 + bob);
            ctx.lineTo(3, 14 + bob);
            ctx.lineTo(0, 14 + bob + flick);
            ctx.closePath();
            ctx.fill();
            ctx.fillStyle = '#fef08a';
            ctx.beginPath();
            ctx.moveTo(-1.4, 14 + bob);
            ctx.lineTo(1.4, 14 + bob);
            ctx.lineTo(0, 14 + bob + flick * 0.55);
            ctx.closePath();
            ctx.fill();
        }

        // Head
        ctx.fillStyle = bodyCol;
        ctx.beginPath();
        ctx.arc(0, -10 + bob, 7, 0, Math.PI * 2);
        ctx.fill();

        // Comb
        ctx.fillStyle = flash > 0 ? '#ffffff' : '#fde047';
        ctx.beginPath();
        ctx.moveTo(-4, -16 + bob);
        ctx.lineTo(-2, -21 + bob);
        ctx.lineTo(0, -17 + bob);
        ctx.lineTo(2, -22 + bob);
        ctx.lineTo(4, -16 + bob);
        ctx.closePath();
        ctx.fill();

        // Elite crown
        if (elite) {
            ctx.fillStyle = '#fde047';
            ctx.beginPath();
            ctx.moveTo(-7, -22 + bob);
            ctx.lineTo(-5, -29 + bob);
            ctx.lineTo(-2, -23 + bob);
            ctx.lineTo(1, -30 + bob);
            ctx.lineTo(4, -23 + bob);
            ctx.lineTo(7, -29 + bob);
            ctx.lineTo(7, -21 + bob);
            ctx.closePath();
            ctx.fill();
        }

        // Tier helmets / horns
        if (tier === 1) {
            ctx.strokeStyle = '#e2e8f0';
            ctx.lineWidth = 1.2;
            ctx.beginPath();
            ctx.arc(0, -11 + bob, 8, Math.PI * 1.15, Math.PI * 1.85);
            ctx.stroke();
            ctx.strokeStyle = '#a855f7';
            ctx.beginPath();
            ctx.moveTo(0, -18 + bob);
            ctx.lineTo(0, -23 + bob);
            ctx.stroke();
            ctx.fillStyle = Math.sin(t * 0.3) > 0 ? '#f0abfc' : 'rgba(240, 171, 252, 0.3)';
            ctx.beginPath();
            ctx.arc(0, -24 + bob, 1.6, 0, Math.PI * 2);
            ctx.fill();
        } else if (tier === 2) {
            ctx.fillStyle = dark;
            ctx.beginPath();
            ctx.moveTo(-6, -14 + bob);
            ctx.lineTo(-11, -20 + bob);
            ctx.lineTo(-4, -16 + bob);
            ctx.closePath();
            ctx.moveTo(6, -14 + bob);
            ctx.lineTo(11, -20 + bob);
            ctx.lineTo(4, -16 + bob);
            ctx.closePath();
            ctx.fill();
        }

        // Visor with pupils that track the player
        const pAng = Math.atan2(player.y - y, player.x - x);
        const pupilX = Math.cos(pAng) * 0.9;
        const pupilY = Math.sin(pAng) * 0.5;
        ctx.fillStyle = '#090d16';
        ctx.fillRect(-6.5, -12 + bob, 13, 4.5);
        ctx.fillStyle = eyeCol;
        [-3.2, 3.2].forEach(ox => {
            ctx.beginPath();
            ctx.arc(ox, -9.8 + bob, 1.7, 0, Math.PI * 2);
            ctx.fill();
        });
        ctx.fillStyle = '#090d16';
        [-3.2, 3.2].forEach(ox => {
            ctx.beginPath();
            ctx.arc(ox + pupilX, -9.8 + bob + pupilY, 0.7, 0, Math.PI * 2);
            ctx.fill();
        });

        // Beak (opens with the flap)
        const open = 1 + Math.max(0, flap) * 1.2;
        ctx.fillStyle = '#fb923c';
        ctx.beginPath();
        ctx.moveTo(-3, -5 + bob);
        ctx.lineTo(3, -5 + bob);
        ctx.lineTo(0, -5 + bob + 3 * open);
        ctx.closePath();
        ctx.fill();
        ctx.fillStyle = '#ea580c';
        ctx.beginPath();
        ctx.moveTo(-2.2, -4.5 + bob);
        ctx.lineTo(2.2, -4.5 + bob);
        ctx.lineTo(0, -3 + bob + 1.5 * open);
        ctx.closePath();
        ctx.fill();

        // Feet
        ctx.strokeStyle = '#fb923c';
        ctx.lineWidth = 1.2;
        [-3, 3].forEach(ox => {
            ctx.beginPath();
            ctx.moveTo(ox, 13 + bob);
            ctx.lineTo(ox, 16 + bob);
            ctx.stroke();
        });

        // Damage cracks once below half health
        if (hpRatio < 0.5 && flash === 0 && !elite) {
            ctx.strokeStyle = 'rgba(2, 6, 23, 0.65)';
            ctx.lineWidth = 1;
            ctx.beginPath();
            ctx.moveTo(-4, 0 + bob);
            ctx.lineTo(-1, 5 + bob);
            ctx.lineTo(-5, 8 + bob);
            ctx.stroke();
        }

        ctx.restore();
    }

    function drawPlayer() {
        if (player.invuln > 0 && Math.floor(tickCount / 4) % 2 === 0) return;
        const col = getPlayerColor();

        // Engine glow behind the ship (cached sprite, no shadowBlur)
        playerTrail.forEach(tr => {
            ctx.save();
            ctx.globalAlpha = (tr.life / 12) * 0.25;
            ctx.fillStyle = tr.col;
            ctx.beginPath();
            ctx.arc(tr.x, tr.y, 6 * (tr.life / 12), 0, Math.PI * 2);
            ctx.fill();
            ctx.restore();
        });
        drawGlow(player.x, player.y + 18, col, 9, 16);
        if (muzzleFlash > 0) {
            drawGlow(player.x, player.y - 20, '#fef08a', 6 + muzzleFlash, 14);
        }

        ctx.save();
        ctx.translate(player.x, player.y);
        ctx.rotate(player.tilt);

        // Twin dual-stage thruster flames (hot white inner core inside plasma plume)
        const flameH = 11 + Math.random() * 8;
        if (!flameGrad) {
            flameGrad = ctx.createLinearGradient(0, 13, 0, 34);
            flameGrad.addColorStop(0, '#ffffff');
            flameGrad.addColorStop(0.28, '#fef08a');
            flameGrad.addColorStop(0.6, '#fb923c');
            flameGrad.addColorStop(1, 'rgba(239, 68, 68, 0)');
        }
        ctx.fillStyle = flameGrad;
        [-5.5, 5.5].forEach(ox => {
            const fh = flameH * (0.85 + Math.random() * 0.35);
            ctx.beginPath();
            ctx.moveTo(ox - 3.4, 13);
            ctx.lineTo(ox + 3.4, 13);
            ctx.lineTo(ox, 13 + fh);
            ctx.closePath();
            ctx.fill();
            ctx.fillStyle = 'rgba(255, 255, 255, 0.85)';
            ctx.beginPath();
            ctx.moveTo(ox - 1.5, 13);
            ctx.lineTo(ox + 1.5, 13);
            ctx.lineTo(ox, 13 + fh * 0.5);
            ctx.closePath();
            ctx.fill();
            ctx.fillStyle = flameGrad;
        });

        // Evolving wing-tip plasma pods tied to weapon level
        if (player.weaponLevel >= 2) {
            const podCol = player.weaponLevel >= 4 ? '#f472b6' : (player.weaponLevel >= 3 ? '#fbbf24' : '#38bdf8');
            [-17, 17].forEach(px => {
                ctx.fillStyle = '#0f172a';
                ctx.strokeStyle = podCol;
                ctx.lineWidth = 1.4;
                ctx.beginPath();
                ctx.moveTo(px, -4);
                ctx.lineTo(px + (px < 0 ? -3.5 : 3.5), 11);
                ctx.lineTo(px + (px < 0 ? 3.5 : -3.5), 13);
                ctx.closePath();
                ctx.fill();
                ctx.stroke();
                ctx.fillStyle = podCol;
                ctx.beginPath();
                ctx.arc(px, -3, player.weaponLevel >= 4 ? 2.4 : 1.7, 0, Math.PI * 2);
                ctx.fill();
            });
        }

        // Hull with cached per-color gradient
        let hull = hullGrads.get(col);
        if (!hull) {
            hull = ctx.createLinearGradient(0, -18, 0, 14);
            hull.addColorStop(0, '#e0f2fe');
            hull.addColorStop(0.4, col);
            hull.addColorStop(1, '#0b1624');
            hullGrads.set(col, hull);
        }
        ctx.fillStyle = hull;
        ctx.beginPath();
        ctx.moveTo(0, -18);
        ctx.lineTo(16, 12);
        ctx.lineTo(6, 9);
        ctx.lineTo(0, 14);
        ctx.lineTo(-6, 9);
        ctx.lineTo(-16, 12);
        ctx.closePath();
        ctx.fill();

        // Wing edge highlights
        ctx.strokeStyle = 'rgba(224, 242, 254, 0.75)';
        ctx.lineWidth = 1.2;
        ctx.beginPath();
        ctx.moveTo(-16, 12);
        ctx.lineTo(-6, 9);
        ctx.moveTo(16, 12);
        ctx.lineTo(6, 9);
        ctx.stroke();

        // Cockpit
        if (!cockpitGrad) {
            cockpitGrad = ctx.createRadialGradient(-1, -5, 1, 0, -2, 8);
            cockpitGrad.addColorStop(0, '#ffffff');
            cockpitGrad.addColorStop(0.4, '#bae6fd');
            cockpitGrad.addColorStop(1, 'rgba(14, 116, 144, 0.85)');
        }
        ctx.fillStyle = cockpitGrad;
        ctx.beginPath();
        ctx.ellipse(0, -2, 4, 7.5, 0, 0, Math.PI * 2);
        ctx.fill();

        // Engine nacelle lights
        const blink = Math.sin(tickCount * 0.5) > 0.2;
        ctx.fillStyle = blink ? '#fef08a' : 'rgba(254, 240, 138, 0.25)';
        ctx.fillRect(-15, 13, 3, 2);
        ctx.fillRect(12, 13, 3, 2);

        // Energy Shield
        if (player.shield) {
            const sh = 0.6 + 0.4 * Math.sin(tickCount * 0.2);
            ctx.strokeStyle = `rgba(34, 211, 238, ${sh})`;
            ctx.lineWidth = 2.2;
            ctx.beginPath();
            ctx.arc(0, 0, 24 + Math.sin(tickCount * 0.3) * 1.5, 0, Math.PI * 2);
            ctx.stroke();
            ctx.strokeStyle = 'rgba(224, 242, 254, 0.5)';
            ctx.lineWidth = 1;
            ctx.setLineDash([4, 6]);
            ctx.beginPath();
            ctx.arc(0, 0, 20, tickCount * 0.08, tickCount * 0.08 + Math.PI * 1.5);
            ctx.stroke();
            ctx.setLineDash([]);
        }
        ctx.restore();
    }

    // Cached glow sprites: shadowBlur is very expensive on WebView GPUs, so each
    // (color, radius, blur) halo is rendered once offscreen and blitted after.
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
    function drawGlow(x, y, color, radius, blur) {
        const sprite = getGlowSprite(color, radius, blur);
        ctx.drawImage(sprite, x - sprite.width / 2, y - sprite.height / 2);
    }

    function draw() {
        const scale = dpr * renderScale;
        ctx.save();
        ctx.setTransform(scale, 0, 0, scale, 0, 0);

        if (screenShake > 0.4) {
            ctx.translate((Math.random() - 0.5) * screenShake, (Math.random() - 0.5) * screenShake);
        }

        // Deep Space Gradient (cached: it never changes)
        if (!bgGrad) {
            const sky = currentZone().sky;
            bgGrad = ctx.createLinearGradient(0, 0, 0, H);
            bgGrad.addColorStop(0, sky[0]);
            bgGrad.addColorStop(1, sky[1]);
        }
        ctx.fillStyle = bgGrad;
        ctx.fillRect(0, 0, W, H);

        // Zone backdrop: the packaged painting when loaded, otherwise the
        // procedural nebula + planets.
        const zoneArt = getZoneArt(currentZone());
        if (zoneArt) {
            // Already at device resolution: blit 1:1 in device space.
            ctx.save();
            ctx.setTransform(1, 0, 0, 1, 0, 0);
            ctx.drawImage(zoneArt, 0, 0);
            ctx.restore();
        } else {
            if (nebulaCanvas) ctx.drawImage(nebulaCanvas, 0, 0, W, H);
            planets.forEach(drawPlanet);
        }

        // Subtle perspective grid lines (single batched path)
        ctx.strokeStyle = currentZone().grid;
        ctx.lineWidth = 1;
        ctx.beginPath();
        for (let x = 0; x <= W; x += 48) {
            ctx.moveTo(x, 0);
            ctx.lineTo(x, H);
        }
        ctx.stroke();

        // Subtle ambient horizon energy glow along the ship lane
        const hzGrad = ctx.createLinearGradient(0, H - 56, 0, H);
        hzGrad.addColorStop(0, 'rgba(0,0,0,0)');
        hzGrad.addColorStop(1, currentZone().grid.replace(/[\d.]+\)$/, '0.28)'));
        ctx.fillStyle = hzGrad;
        ctx.fillRect(0, H - 56, W, 56);

        // 3-tier parallax starfield with cross-flare glints on foreground stars
        stars.forEach(s => {
            ctx.fillStyle = s.col;
            ctx.fillRect(s.x, s.y, s.s, s.s);
            if (s.layer === 2 && (Math.sin(tickCount * 0.08 + s.tw) > 0.35)) {
                ctx.save();
                ctx.globalAlpha = 0.55;
                ctx.fillRect(s.x - 3.5, s.y + s.s * 0.5 - 0.5, 7 + s.s, 1);
                ctx.fillRect(s.x + s.s * 0.5 - 0.5, s.y - 3.5, 1, 7 + s.s);
                ctx.restore();
            }
        });

        // Comets
        comets.forEach(drawComet);

        // Zone ambient motes
        {
            const z = currentZone();
            ctx.save();
            for (const m of zoneMotes) {
                ctx.globalAlpha = m.a * (z.mote.kind === 'ember'
                    ? 0.35 + 0.45 * (0.5 + 0.5 * Math.sin(tickCount * 0.1 + m.phase))
                    : 0.75);
                ctx.fillStyle = z.mote.color;
                ctx.beginPath();
                ctx.arc(m.x, m.y, m.r, 0, Math.PI * 2);
                ctx.fill();
            }
            ctx.restore();
        }

        // Warp transition between waves: radial speed lines + final flash
        if (warpPending) {
            const p = 1 - warpTimer / WARP_LEN;
            ctx.save();
            ctx.globalAlpha = Math.min(1, p * 1.6) * 0.85;
            ctx.strokeStyle = 'rgba(125, 211, 252, 0.55)';
            ctx.lineWidth = 1.4;
            for (let i = 0; i < 28; i++) {
                const ang = (i / 28) * Math.PI * 2 + tickCount * 0.015;
                const r0 = 30 + p * 140;
                const r1 = r0 + 50 + p * 300;
                ctx.beginPath();
                ctx.moveTo(W / 2 + Math.cos(ang) * r0, H / 2 + Math.sin(ang) * r0 * 0.72);
                ctx.lineTo(W / 2 + Math.cos(ang) * r1, H / 2 + Math.sin(ang) * r1 * 0.72);
                ctx.stroke();
            }
            ctx.globalAlpha = Math.max(0, (p - 0.8) / 0.2);
            ctx.fillStyle = '#e0f2fe';
            ctx.fillRect(0, 0, W, H);
            ctx.restore();
        }

        // Pickups (no per-pickup save/restore: style set once, position offset inline)
        if (pickups.length) {
            ctx.font = '18px sans-serif';
            ctx.textAlign = 'center';
            ctx.textBaseline = 'middle';
            pickups.forEach(p => {
                const px = p.x + Math.sin(p.bob) * 3;
                const bCol = p.type === 'shield' ? '#22d3ee'
                    : p.type === 'star' ? '#fde047'
                    : (p.type === 'plasma' || p.type === 'missile') ? '#fb923c'
                    : '#c084fc';
                const pulse = 13 + Math.sin(tickCount * 0.16 + p.bob) * 3;
                ctx.save();
                ctx.strokeStyle = bCol;
                ctx.globalAlpha = 0.55;
                ctx.lineWidth = 1.6;
                ctx.beginPath();
                ctx.arc(px, p.y, pulse, 0, Math.PI * 2);
                ctx.stroke();
                ctx.restore();
                const icon = p.type === 'weapon' ? '💠'
                    : p.type === 'laser' ? '🔫'
                    : p.type === 'lightning' ? '🌩️'
                    : p.type === 'satellite' ? '🛰️'
                    : p.type === 'missile' ? '🚀'
                    : p.type === 'plasma' ? '🔥'
                    : p.type === 'shield' ? '🛡️'
                    : p.type === 'star' ? '⭐'
                    : '🍗';
                ctx.fillText(icon, px, p.y);
            });
            ctx.textBaseline = 'alphabetic';
        }

        // Player Bullets (cached glow sprite instead of per-bullet shadowBlur)
        bullets.forEach(b => {
            if (b.kind === 'laser') {
                drawGlow(b.x, b.y, b.col, 3, 10);
                ctx.fillStyle = b.col;
                ctx.fillRect(b.x - 1.5, b.y - 11, 3, 22);
                ctx.fillStyle = '#ffffff';
                ctx.fillRect(b.x - 0.5, b.y - 9, 1, 18);
            } else if (b.kind === 'lightning') {
                ctx.strokeStyle = b.col;
                ctx.lineWidth = 2;
                ctx.beginPath();
                ctx.moveTo(b.x, b.y + 8);
                ctx.lineTo(b.x + Math.sin(tickCount * 0.8 + b.zig) * 4, b.y);
                ctx.lineTo(b.x + Math.sin(tickCount * 0.8 + b.zig + 2) * 4, b.y - 8);
                ctx.stroke();
            } else if (b.kind === 'missile') {
                drawGlow(b.x, b.y + 6, '#fb923c', 3, 8);
                ctx.fillStyle = b.col;
                ctx.beginPath();
                ctx.moveTo(b.x, b.y - 7);
                ctx.lineTo(b.x + 3, b.y + 3);
                ctx.lineTo(b.x, b.y + 1);
                ctx.lineTo(b.x - 3, b.y + 3);
                ctx.closePath();
                ctx.fill();
            } else if (b.kind === 'secondary') {
                drawGlow(b.x, b.y, b.col, 8, 14);
                ctx.fillStyle = '#f5d0fe';
                ctx.beginPath();
                ctx.arc(b.x, b.y, 5, 0, Math.PI * 2);
                ctx.fill();
                ctx.strokeStyle = b.col;
                ctx.lineWidth = 1.5;
                ctx.beginPath();
                ctx.arc(b.x, b.y, 8.5, tickCount * 0.2, tickCount * 0.2 + Math.PI * 1.5);
                ctx.stroke();
            } else {
                drawGlow(b.x, b.y - 1, b.col, b.plasma ? 5 : 3.5, 9);
                ctx.fillStyle = b.col;
                const bw = b.plasma ? 6 : 4;
                ctx.beginPath();
                ctx.moveTo(b.x, b.y - 11);
                ctx.lineTo(b.x + bw / 2, b.y - 2);
                ctx.lineTo(b.x + bw * 0.35, b.y + 8);
                ctx.lineTo(b.x - bw * 0.35, b.y + 8);
                ctx.lineTo(b.x - bw / 2, b.y - 2);
                ctx.closePath();
                ctx.fill();
                ctx.fillStyle = '#ffffff';
                ctx.fillRect(b.x - 0.8, b.y - 8, 1.6, 11);
            }
        });

        // Enemy Bullets (Eggs / Plasma with danger halo for instant readability)
        enemyBullets.forEach(eb => {
            drawGlow(eb.x, eb.y, eb.egg ? '#facc15' : '#fb7185', eb.egg ? 4 : 4.5, 8);
            ctx.fillStyle = eb.egg ? '#fef08a' : '#fb7185';
            ctx.beginPath();
            ctx.ellipse(eb.x, eb.y, eb.egg ? 4.5 : 4, eb.egg ? 6 : 4, 0, 0, Math.PI * 2);
            ctx.fill();
            ctx.fillStyle = '#ffffff';
            ctx.beginPath();
            ctx.arc(eb.x - 1, eb.y - 1.5, 1.5, 0, Math.PI * 2);
            ctx.fill();
        });

        // Enemies
        enemies.forEach(e => drawChicken(e.x, e.y, e.tier, e.flash, 1, { elite: e.elite, hpRatio: e.hp / e.maxHp }));

        // Boss
        if (boss) {
            const entering = boss.enterT > 0;
            const pulse = entering ? 1 + Math.sin(tickCount * 0.3) * 0.06 : 1;
            ctx.save();
            if (entering) ctx.globalAlpha = 0.7 + 0.3 * Math.sin(tickCount * 0.45);
            drawChicken(boss.x, boss.y, 2, boss.flash, 2.8 * pulse, { boss: true });
            ctx.restore();
            if (entering) {
                ctx.save();
                ctx.globalAlpha = 0.5 + 0.5 * Math.sin(tickCount * 0.3);
                ctx.fillStyle = '#ef4444';
                ctx.font = '900 18px Cascadia Mono, Consolas, monospace';
                ctx.textAlign = 'center';
                ctx.fillText('⚠ WARNING ⚠', W / 2, H / 2);
                ctx.restore();
            }
            const barW = 286;
            const bx = (W - barW) / 2;
            if (bossGhostHp < boss.hp) bossGhostHp = boss.hp;
            bossGhostHp += (boss.hp - bossGhostHp) * 0.08;
            ctx.fillStyle = 'rgba(2, 6, 23, 0.84)';
            ctx.strokeStyle = 'rgba(251, 113, 133, 0.45)';
            ctx.lineWidth = 1;
            ctx.beginPath();
            if (ctx.roundRect) ctx.roundRect(bx - 3, 16, barW + 6, 13, 6.5); else ctx.rect(bx - 3, 16, barW + 6, 13);
            ctx.fill(); ctx.stroke();
            ctx.fillStyle = 'rgba(255, 255, 255, 0.52)';
            ctx.fillRect(bx, 18.5, barW * Math.max(0, bossGhostHp / boss.maxHp), 8);
            const bossGrad = ctx.createLinearGradient(bx, 0, bx + barW, 0);
            bossGrad.addColorStop(0, '#f43f5e');
            bossGrad.addColorStop(1, boss.accent || '#fb923c');
            ctx.fillStyle = bossGrad;
            ctx.fillRect(bx, 18.5, barW * Math.max(0, boss.hp / boss.maxHp), 8);
            ctx.fillStyle = 'rgba(255,255,255,0.22)';
            ctx.fillRect(bx, 18.5, barW * Math.max(0, boss.hp / boss.maxHp), 2.5);
            ctx.font = 'bold 10px Cascadia Mono, Consolas, monospace';
            ctx.fillStyle = '#fef08a';
            ctx.textAlign = 'center';
            ctx.fillText('CYBER-HEN DREADNOUGHT', W / 2, 12);
        }

        // Player
        drawPlayer();

        // Orbiting satellite helpers
        if (player.satellites > 0) {
            for (let s = 0; s < player.satellites; s++) {
                const ang = satelliteAngle + s * Math.PI;
                const sx = player.x + Math.cos(ang) * 34;
                const sy = player.y + Math.sin(ang) * 16;
                drawGlow(sx, sy, '#fbbf24', 4, 8);
                ctx.fillStyle = '#fbbf24';
                ctx.beginPath();
                ctx.arc(sx, sy, 4, 0, Math.PI * 2);
                ctx.fill();
                ctx.fillStyle = '#0f172a';
                ctx.beginPath();
                ctx.arc(sx, sy, 1.6, 0, Math.PI * 2);
                ctx.fill();
            }
        }

        // Particles (sparks + fluttering feathers)
        particles.forEach(pt => {
            ctx.globalAlpha = Math.max(0, pt.life);
            if (pt.kind === 'feather') {
                ctx.save();
                ctx.translate(pt.x, pt.y);
                ctx.rotate(pt.rot);
                ctx.fillStyle = pt.color;
                ctx.beginPath();
                ctx.ellipse(0, 0, pt.r * 0.5, pt.r, 0, 0, Math.PI * 2);
                ctx.fill();
                ctx.strokeStyle = 'rgba(2, 6, 23, 0.45)';
                ctx.lineWidth = 0.8;
                ctx.beginPath();
                ctx.moveTo(0, -pt.r);
                ctx.lineTo(0, pt.r);
                ctx.stroke();
                ctx.restore();
            } else {
                ctx.fillStyle = pt.color;
                ctx.beginPath();
                ctx.arc(pt.x, pt.y, pt.r, 0, Math.PI * 2);
                ctx.fill();
            }
        });
        ctx.globalAlpha = 1;

        // Egg splats on the "glass"
        splats.forEach(s => {
            ctx.save();
            ctx.translate(s.x, s.y);
            ctx.rotate(s.rot);
            ctx.globalAlpha = Math.min(1, s.life * 1.4) * 0.75;
            ctx.fillStyle = '#facc15';
            ctx.beginPath();
            ctx.ellipse(0, 0, s.r, s.r * 0.3, 0, 0, Math.PI * 2);
            ctx.fill();
            s.drips.forEach(d => {
                ctx.beginPath();
                ctx.arc(d.dx, d.dy, d.r, 0, Math.PI * 2);
                ctx.fill();
            });
            ctx.fillStyle = 'rgba(254, 240, 138, 0.85)';
            ctx.beginPath();
            ctx.ellipse(-s.r * 0.2, -1, s.r * 0.4, s.r * 0.12, 0, 0, Math.PI * 2);
            ctx.fill();
            ctx.restore();
        });

        // Shockwave rings
        shockwaves.forEach(sw => {
            const p = sw.r / sw.maxR;
            ctx.save();
            ctx.globalAlpha = Math.max(0, (1 - p) * 0.8);
            ctx.strokeStyle = sw.color;
            ctx.lineWidth = Math.max(1, sw.lineWidth * (1 - p * 0.6));
            ctx.beginPath();
            ctx.arc(sw.x, sw.y, sw.r, 0, Math.PI * 2);
            ctx.stroke();
            ctx.restore();
        });

        // Popups
        popups.forEach(pp => {
            ctx.globalAlpha = Math.max(0, pp.life);
            ctx.font = 'bold 13px Cascadia Mono, Consolas, monospace';
            ctx.fillStyle = pp.color;
            ctx.textAlign = 'center';
            ctx.fillText(pp.text, pp.x, pp.y);
        });
        ctx.globalAlpha = 1;

        // Weapon Heat Bar (bottom-left glassmorphic capsule during play)
        if (state === 'playing') {
            ctx.fillStyle = 'rgba(2, 6, 23, 0.80)';
            ctx.strokeStyle = player.overheated ? 'rgba(239, 68, 68, 0.65)' : 'rgba(56, 189, 248, 0.35)';
            ctx.lineWidth = 1;
            ctx.beginPath();
            if (ctx.roundRect) ctx.roundRect(14, H - 25, 128, 12, 6); else ctx.rect(14, H - 25, 128, 12);
            ctx.fill(); ctx.stroke();
            const heatW = 120 * Math.max(0, Math.min(1, player.heat / 100));
            const hGrad = ctx.createLinearGradient(18, 0, 138, 0);
            if (player.overheated) { hGrad.addColorStop(0, '#ef4444'); hGrad.addColorStop(1, '#fca5a5'); }
            else { hGrad.addColorStop(0, '#38bdf8'); hGrad.addColorStop(0.65, '#fbbf24'); hGrad.addColorStop(1, '#f43f5e'); }
            ctx.fillStyle = hGrad;
            if (heatW > 0) ctx.fillRect(18, H - 22, heatW, 6);
            // Segmented tick notches
            ctx.fillStyle = 'rgba(2, 6, 23, 0.45)';
            for (let t = 1; t < 4; t++) ctx.fillRect(18 + t * 30, H - 22, 1, 6);
            const secReady = 1 - Math.min(1, player.secondaryCd / 42);
            ctx.fillStyle = 'rgba(232, 121, 249, 0.22)';
            ctx.fillRect(18, H - 11, 120, 3);
            ctx.fillStyle = '#e879f9';
            ctx.fillRect(18, H - 11, 120 * secReady, 3);
            ctx.font = 'bold 10px Cascadia Mono, Consolas, monospace';
            ctx.fillStyle = player.overheated ? '#fca5a5' : '#cbd5e1';
            ctx.textAlign = 'left';
            ctx.fillText(player.overheated ? 'OVERHEAT!' : `HEAT • LVL ${player.weaponLevel}`, 16, H - 30);

            // Weapon icon + power pips + support pips
            const wx = 152;
            const wy = H - 19;
            const wdef = WEAPON_DEFS[player.weapon] || WEAPON_DEFS.blaster;
            const wcol = player.plasma ? '#f472b6' : wdef.color;
            ctx.fillStyle = wcol;
            if (player.weapon === 'laser') {
                ctx.beginPath();
                ctx.moveTo(wx, wy - 8);
                ctx.lineTo(wx + 5, wy);
                ctx.lineTo(wx, wy + 6);
                ctx.lineTo(wx - 5, wy);
                ctx.closePath();
                ctx.fill();
            } else if (player.weapon === 'lightning') {
                ctx.beginPath();
                ctx.moveTo(wx + 2, wy - 8);
                ctx.lineTo(wx - 4, wy);
                ctx.lineTo(wx + 1, wy);
                ctx.lineTo(wx - 2, wy + 6);
                ctx.lineTo(wx + 5, wy - 2);
                ctx.lineTo(wx, wy - 2);
                ctx.closePath();
                ctx.fill();
            } else {
                ctx.beginPath();
                ctx.moveTo(wx, wy - 8);
                ctx.lineTo(wx + 6, wy + 5);
                ctx.lineTo(wx, wy + 2);
                ctx.lineTo(wx - 6, wy + 5);
                ctx.closePath();
                ctx.fill();
            }
            for (let i = 0; i < 5; i++) {
                ctx.fillStyle = i < player.weaponLevel ? wcol : 'rgba(148, 163, 184, 0.28)';
                ctx.fillRect(wx + 10 + i * 7, wy - 1, 5, 3);
            }
            // Satellite / missile indicators
            for (let i = 0; i < player.satellites; i++) {
                ctx.fillStyle = '#fbbf24';
                ctx.beginPath();
                ctx.arc(wx + 12 + i * 9, wy + 7, 2.6, 0, Math.PI * 2);
                ctx.fill();
            }
            if (player.missiles > 0) {
                ctx.fillStyle = '#fb923c';
                ctx.fillRect(wx + 12 + player.satellites * 9, wy + 5, 8, 4);
            }
            if (killStreak >= 3) {
                const mult = killStreak >= 12 ? 4 : (killStreak >= 7 ? 3 : 2);
                ctx.save();
                ctx.textAlign = 'right';
                ctx.font = '900 12px Cascadia Mono, Consolas, monospace';
                ctx.fillStyle = mult >= 4 ? '#f472b6' : (mult >= 3 ? '#38bdf8' : '#ffd700');
                ctx.fillText(`STREAK ${killStreak} • ×${mult}`, W - 18, H - 18);
                ctx.restore();
            }
        }

        // Wave Banner with crisp horizontal flare rule
        if (waveBannerTimer > 0) {
            const ba = Math.min(1, waveBannerTimer / 25);
            ctx.save();
            ctx.globalAlpha = ba * 0.7;
            const lg = ctx.createLinearGradient(W * 0.2, 0, W * 0.8, 0);
            lg.addColorStop(0, 'rgba(253, 224, 71, 0)');
            lg.addColorStop(0.5, 'rgba(253, 224, 71, 0.65)');
            lg.addColorStop(1, 'rgba(253, 224, 71, 0)');
            ctx.fillStyle = lg;
            ctx.fillRect(W * 0.2, H / 2 - 4, W * 0.6, 1.5);
            ctx.globalAlpha = ba;
            ctx.font = '900 22px Cascadia Mono, Consolas, monospace';
            ctx.fillStyle = '#fde047';
            ctx.textAlign = 'center';
            ctx.shadowColor = 'rgba(253, 224, 71, 0.55)';
            ctx.shadowBlur = 14;
            ctx.fillText(waveBannerText, W / 2, H / 2 - 16);
            ctx.restore();
        }

        // Zone announcement (new sector every boss cycle)
        if (zoneBannerTimer > 0) {
            const z = currentZone();
            ctx.save();
            ctx.globalAlpha = Math.min(1, zoneBannerTimer / 40);
            ctx.textAlign = 'center';
            ctx.font = '900 16px Cascadia Mono, Consolas, monospace';
            ctx.fillStyle = z.accent;
            ctx.fillText(zoneBannerText, W / 2, H / 2 + 18);
            ctx.font = 'bold 10px Cascadia Mono, Consolas, monospace';
            ctx.fillStyle = 'rgba(226, 232, 240, 0.7)';
            ctx.fillText('ENTERING NEW SECTOR', W / 2, H / 2 + 34);
            ctx.restore();
        }

        ctx.restore();
    }

    function loop(now) {
        if ((hasLanding && !isArcadeOnly() && window.__pacbrowseWorkMode) || document.hidden || !isMyGame()) {
            rafId = null;
            return;
        }
        if (!lastTime) lastTime = now;
        const delta = Math.min(100, now - lastTime);
        lastTime = now;
        accumulator += delta;

        while (accumulator >= FIXED_STEP_MS) {
            stepGame();
            accumulator -= FIXED_STEP_MS;
        }
        draw();
        rafId = requestAnimationFrame(loop);
    }

    // Event Listeners (only active when Invaders is selected)
    window.addEventListener('keydown', (e) => {
        if (!isMyGame()) return;
        if (hasLanding && !isArcadeOnly() && window.__pacbrowseWorkMode) return;
        const activeTag = document.activeElement && document.activeElement.tagName;
        if (activeTag === 'INPUT' || activeTag === 'TEXTAREA') {
            if ((state === 'paused' || state === 'playing') && (e.key === 'Escape' || (state === 'paused' && e.key === 'ArrowDown'))) {
                e.preventDefault();
                document.activeElement.blur();
                if (stageWrap) stageWrap.focus();
                updatePauseMenuSelection();
            }
            return;
        }

        if (state === 'paused') {
            if (e.key === 'ArrowUp') {
                e.preventDefault();
                const inp = document.getElementById('pause-search-input');
                if (inp && getComputedStyle(inp).display !== 'none') {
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
            if (e.key === 'Enter' || e.key === ' ') {
                e.preventDefault();
                const btns = getVisiblePauseButtons();
                const activeBtn = btns[pauseMenuIdx] || overlayBtn;
                if (activeBtn === btnExit) exitToLanding();
                else if (activeBtn === overlayBtn) togglePause();
                else if (activeBtn && typeof activeBtn.click === 'function') activeBtn.click();
                else togglePause();
                return;
            }
        }

        if (state === 'playing' && (e.key === 'e' || e.key === 'E' || e.key === 'Shift')) {
            e.preventDefault();
            fireSecondary();
            return;
        }

        keys.add(e.key);
        if (['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', ' '].includes(e.key)) {
            e.preventDefault();
        }
        if ((state === 'attract' || state === 'gameover') && (e.key === ' ' || e.key === 'Enter')) {
            startNewGame();
            return;
        }
        if (e.key === 'p' || e.key === 'P' || e.key === 'Escape') {
            if (state === 'playing' || state === 'paused') {
                e.preventDefault();
                togglePause();
            }
        } else if (e.key === 'r' || e.key === 'R') {
            if (state === 'playing' || state === 'paused' || state === 'gameover') {
                e.preventDefault();
                startNewGame();
            }
        }
    }, true);

    window.addEventListener('keyup', (e) => {
        keys.delete(e.key);
    });

    if (stageWrap) {
        stageWrap.addEventListener('click', (e) => {
            if (!isMyGame()) return;
            stageWrap.focus();
            if (isArcadeOnly() && e.target && e.target.closest && e.target.closest('.pacman-overlay')) return;
            if (state === 'attract' || state === 'gameover') startNewGame();
        });
        const setPointerTarget = (e) => {
            const rect = canvas.getBoundingClientRect();
            pointerTarget = {
                x: ((e.clientX - rect.left) / rect.width) * W,
                y: ((e.clientY - rect.top) / rect.height) * H,
            };
        };
        const overUi = (e) => !!(e.target && e.target.closest && e.target.closest('button, input, .arcade-joystick, .floating-dpad, .pacman-overlay'));
        stageWrap.addEventListener('pointerdown', (e) => {
            if (!isMyGame() || state !== 'playing') return;
            if (overUi(e)) return;
            if (e.pointerType === 'mouse') {
                pointerFromMouse = true;
                setPointerTarget(e);
                if (e.button === 2) pointerSecondary = true;
                else if (e.button === 0) pointerDown = true;
            } else {
                pointerFromMouse = false;
                setPointerTarget(e);
                pointerDown = true;
            }
        });
        stageWrap.addEventListener('pointermove', (e) => {
            if (!isMyGame() || state !== 'playing') return;
            if (overUi(e)) return;
            if (e.pointerType === 'mouse') {
                // Ship follows the mouse even without a button held.
                pointerFromMouse = true;
                setPointerTarget(e);
            } else if (pointerDown) {
                setPointerTarget(e);
            }
        });
        stageWrap.addEventListener('pointerleave', () => {
            if (pointerFromMouse) pointerTarget = null;
        });
        // Right-click is our secondary weapon, not a browser context menu.
        stageWrap.addEventListener('contextmenu', (e) => {
            if (isMyGame()) e.preventDefault();
        });
        window.addEventListener('pointerup', (e) => {
            if (e.button === 2) pointerSecondary = false;
            else pointerDown = false;
        });
        window.addEventListener('pointercancel', () => {
            pointerDown = false;
            pointerSecondary = false;
        });
    }

    if (launchPlayBtn) {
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
    if (btnExit) {
        btnExit.addEventListener('click', (e) => {
            if (!isMyGame()) return;
            e.stopPropagation();
            exitToLanding();
        });
    }

    document.querySelectorAll('[data-dir]').forEach(btn => {
        const d = btn.getAttribute('data-dir');
        const setDpad = (on) => {
            if (!isMyGame()) return;
            if (!on) { dpadVec.x = 0; dpadVec.y = 0; return; }
            dpadVec.x = d === 'left' ? -1 : d === 'right' ? 1 : 0;
            dpadVec.y = d === 'up' ? -1 : d === 'down' ? 1 : 0;
        };
        btn.addEventListener('pointerdown', () => setDpad(true));
        btn.addEventListener('pointerup', () => setDpad(false));
        btn.addEventListener('pointercancel', () => setDpad(false));
        btn.addEventListener('pointerleave', () => setDpad(false));
    });

    document.querySelectorAll('.arcade-joystick').forEach(joy => {
        const base = joy.querySelector('.joy-base');
        if (!base) return;
        let ptrId = null;
        joy.addEventListener('pointerdown', (e) => {
            if (!isMyGame()) return;
            ptrId = e.pointerId;
        });
        joy.addEventListener('pointermove', (e) => {
            if (!isMyGame() || e.pointerId !== ptrId) return;
            const rect = base.getBoundingClientRect();
            const r = rect.width * 0.5;
            if (r <= 0) return;
            const dx = (e.clientX - (rect.left + r)) / (r * 0.55);
            const dy = (e.clientY - (rect.top + r)) / (r * 0.55);
            joyVec.x = Math.max(-1, Math.min(1, dx));
            joyVec.y = Math.max(-1, Math.min(1, dy));
        });
        const endStick = (e) => {
            if (e.pointerId !== ptrId) return;
            ptrId = null;
            joyVec.x = 0;
            joyVec.y = 0;
        };
        joy.addEventListener('pointerup', endStick);
        joy.addEventListener('pointercancel', endStick);
    });

    const prevSetWorkMode = window.__setPacWorkMode;
    window.__setPacWorkMode = function(on) {
        if (typeof prevSetWorkMode === 'function') prevSetWorkMode(on);
        if (!hasLanding || isArcadeOnly() || !isMyGame()) return;
        if (on) {
            sfx.stopAll && sfx.stopAll();
            if (document.body.classList.contains('game-active')) {
                exitToLanding();
            }
            if (rafId !== null) {
                cancelAnimationFrame(rafId);
                rafId = null;
            }
        } else {
            resizeCanvas();
            sfx.ensureCtx && sfx.ensureCtx();
            if (rafId === null) {
                lastTime = 0;
                rafId = requestAnimationFrame(loop);
            }
        }
    };

    document.addEventListener('visibilitychange', () => {
        if (!document.hidden && isMyGame() && !(hasLanding && !isArcadeOnly() && window.__pacbrowseWorkMode) && rafId === null) {
            lastTime = 0;
            rafId = requestAnimationFrame(loop);
        }
    });

    window.__pacbrowseInvadersApi = {
        startNewGame,
        togglePause,
        exitToLanding,
        resizeCanvas,
        updateHUD,
        fireSecondary,
        getStateSnapshot() {
            return { state, score, highScore, wave, lives, secondaryCd: player.secondaryCd };
        },
        stopForSwitch() {
            document.body.classList.remove('invaders-active');
            clearNewBestClasses();
            lastSecReady = null;
            if (stageWrap) stageWrap.classList.remove('secondary-ready');
            if (canvasFrame) canvasFrame.classList.remove('secondary-ready');
            if (state === 'playing' || state === 'paused') submitFinalScore();
            resetGame('attract');
            hideOverlay();
            document.body.classList.remove('game-active');
            if (rafId !== null) {
                cancelAnimationFrame(rafId);
                rafId = null;
            }
        },
        activate() {
            // Lighter CRT for the painted backdrops (see pacman.css).
            document.body.classList.add('invaders-active');
            resizeCanvas();
            updateHUD();
            if (isArcadeOnly()) {
                showOverlay('NEON INVADERS', 'Tap Play or press Space to launch!', '▶ Play', false);
            }
            // Switching back to this game must not require a reload: mark the
            // page active and (re)start the render loop from a clean slate.
            document.body.classList.add('game-active');
            if (rafId !== null) {
                cancelAnimationFrame(rafId);
                rafId = null;
            }
            if (!(hasLanding && !isArcadeOnly() && window.__pacbrowseWorkMode) && !document.hidden) {
                lastTime = 0;
                rafId = requestAnimationFrame(loop);
            }
            setTimeout(resizeCanvas, 20);
        },
    };

    resetGame('attract');
    if (isMyGame()) {
        if (hasLanding && !isArcadeOnly()) {
            // Keep New-Tab hub visible on load; prep canvas & attract loop without adding body.game-active.
            document.body.classList.add('invaders-active');
            resizeCanvas();
            updateHUD();
            if (rafId !== null) {
                cancelAnimationFrame(rafId);
                rafId = null;
            }
            if (!window.__pacbrowseWorkMode && !document.hidden) {
                lastTime = 0;
                rafId = requestAnimationFrame(loop);
            }
            setTimeout(resizeCanvas, 20);
        } else {
            window.__pacbrowseInvadersApi.activate();
        }
    }
})();
