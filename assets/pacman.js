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

    // Level Themes (walls, fill, pellets, bg tint, ambient fx, name)
    const LEVEL_THEMES = [
        { name: 'NEON ARCADE',     fx: 'stars',  wall: '#38bdf8', inner: '#1e3a8a', fill: 'rgba(10, 25, 72, 0.88)',  dot: '#fde68a', bg1: '#040818', bg2: '#0c1b44', grid: 'rgba(56, 189, 248, 0.10)' },
        { name: 'CYBER SYNTHWAVE', fx: 'bars',   wall: '#f472b6', inner: '#701a75', fill: 'rgba(59, 7, 100, 0.86)',  dot: '#67e8f9', bg1: '#120424', bg2: '#2e084d', grid: 'rgba(244, 114, 182, 0.11)' },
        { name: 'EMERALD MATRIX',  fx: 'matrix', wall: '#34d399', inner: '#065f46', fill: 'rgba(4, 52, 38, 0.88)',   dot: '#bbf7d0', bg1: '#02120c', bg2: '#052e1f', grid: 'rgba(52, 211, 153, 0.10)' },
        { name: 'SOLAR FLARE',     fx: 'embers', wall: '#fb923c', inner: '#9a3412', fill: 'rgba(67, 20, 7, 0.88)',   dot: '#fef08a', bg1: '#180602', bg2: '#3b1105', grid: 'rgba(251, 146, 60, 0.11)' },
        { name: 'FROSTBITE',       fx: 'snow',   wall: '#22d3ee', inner: '#155e75', fill: 'rgba(8, 51, 68, 0.88)',   dot: '#e0f2fe', bg1: '#03121c', bg2: '#082c40', grid: 'rgba(34, 211, 238, 0.11)' },
    ];
    function getTheme() {
        return LEVEL_THEMES[(level - 1) % LEVEL_THEMES.length];
    }

    // Ambient background particles for themed levels
    const bgMotes = Array.from({ length: 42 }, (_, i) => ({
        x: (i * 97) % LOGICAL_W,
        y: (i * 53) % LOGICAL_H,
        s: 1 + (i % 3) * 0.7,
        v: 0.35 + (i % 4) * 0.22,
    }));

    // Authentic 1980 Arcade Pac-Man Audio Engine (Web Audio API + real WAV assets)
    const SFX_FILES = [
        'credit', 'start', 'eat_dot_0', 'eat_dot_1', 'eat_fruit', 'eat_ghost',
        'death_0', 'death_1', 'extend', 'intermission',
        'siren0', 'siren0_firstloop', 'siren1', 'siren1_firstloop',
        'siren2', 'siren2_firstloop', 'siren3', 'siren3_firstloop',
        'siren4', 'siren4_firstloop', 'fright', 'fright_firstloop',
        'eyes', 'eyes_firstloop',
    ];

    class ArcadeAudio {
        constructor() {
            this.ctx = null;
            this.muted = false;
            this.chompFlip = false;
            this.buffers = Object.create(null);
            this.loading = Object.create(null);
            this.preloaded = false;
            this.loopKey = null;
            this.loopNodes = [];
            this.jingleNodes = [];
            this.loopUnlockTime = 0;
        }
        ensure(create = true) {
            if (this.muted) return null;
            if (!this.ctx && create) {
                const AC = window.AudioContext || window.webkitAudioContext;
                if (AC) this.ctx = new AC();
            }
            if (this.ctx && this.ctx.state === 'suspended') {
                this.ctx.resume().catch(() => {});
            }
            return this.ctx;
        }
        loadBuffer(name) {
            if (this.buffers[name]) return Promise.resolve(this.buffers[name]);
            if (this.loading[name]) return this.loading[name];
            const ctx = this.ensure(true);
            if (!ctx) return Promise.resolve(null);
            const p = fetch(`/sfx/${name}.wav`)
                .then(r => {
                    if (!r.ok) throw new Error('HTTP ' + r.status);
                    return r.arrayBuffer();
                })
                .then(ab => ctx.decodeAudioData(ab))
                .then(decoded => {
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
        playBuffer(buf, gainVal = 0.72, delay = 0, trackJingle = false) {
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
                gain.connect(ctx.destination);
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
        playSfx(name, { gain = 0.72, delay = 0, trackJingle = false, waitDecode = false } = {}) {
            const ctx = this.ensure(true);
            if (!ctx || this.muted) return;
            const cached = this.buffers[name];
            if (cached) {
                this.playBuffer(cached, gain, delay, trackJingle);
            } else if (waitDecode) {
                this.loadBuffer(name).then(buf => {
                    if (buf && !this.muted) this.playBuffer(buf, gain, delay, trackJingle);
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
            const gainVal = desiredKey === 'fright' || desiredKey === 'eyes' ? 0.56 : 0.62;
            const t0 = ctx.currentTime;
            if (firstBuf) {
                const s1 = ctx.createBufferSource();
                s1.buffer = firstBuf;
                const g1 = ctx.createGain();
                g1.gain.setValueAtTime(gainVal, t0);
                s1.connect(g1);
                g1.connect(ctx.destination);
                s1.start(t0);
                s1.stop(t0 + firstBuf.duration);
                this.loopNodes.push(s1);

                const s2 = ctx.createBufferSource();
                s2.buffer = mainBuf;
                s2.loop = true;
                const g2 = ctx.createGain();
                g2.gain.setValueAtTime(gainVal, t0 + firstBuf.duration);
                s2.connect(g2);
                g2.connect(ctx.destination);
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
                g2.connect(ctx.destination);
                s2.start(t0);
                this.loopNodes.push(s2);
            }
        }
        credit() {
            this.preload();
            this.playSfx('credit', { gain: 0.72, waitDecode: true });
        }
        chomp() {
            this.chompFlip = !this.chompFlip;
            this.playSfx(this.chompFlip ? 'eat_dot_0' : 'eat_dot_1', { gain: 0.72 });
        }
        power() {
            this.loadBuffer('fright_firstloop');
            this.loadBuffer('fright');
        }
        eatGhost() {
            this.playSfx('eat_ghost', { gain: 0.80, waitDecode: true });
        }
        fruit() {
            this.playSfx('eat_fruit', { gain: 0.80, waitDecode: true });
        }
        extend() {
            this.playSfx('extend', { gain: 0.76, waitDecode: true });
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
                this.playBuffer(buf, 0.72, 0, true);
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
                if (d0) this.playBuffer(d0, 0.78, 0, true);
                if (d1) {
                    this.playBuffer(d1, 0.78, d0Dur, true);
                    this.playBuffer(d1, 0.78, d0Dur + d1.duration + 0.03, true);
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
                this.playBuffer(buf, 0.72, delay, true);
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
    const btnExit = document.getElementById('pac-btn-exit');
    const pauseSearchForm = document.getElementById('pause-search-form');
    const launchPlayBtn = document.getElementById('launch-pacman-btn');

    const hasLanding = document.body.classList.contains('has-landing');

    let highScore = Number(window.__PACBROWSE_HIGH_SCORE || localStorage.getItem('pacbrowse_pacman_high') || 0);
    if (highEl) highEl.textContent = highScore;

    // Responsive DPI-aware scaling
    let renderScale = 1;
    let dpr = window.devicePixelRatio || 1;

    function resizeCanvas() {
        if (!stageWrap) return;
        const rect = stageWrap.getBoundingClientRect();
        const padX = hasLanding && !document.body.classList.contains('game-active') ? 24 : 28;
        const padY = hasLanding && !document.body.classList.contains('game-active') ? 20 : 20;
        const availW = Math.max(300, rect.width - padX);
        const availH = Math.max(200, rect.height - padY);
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
    let turboMode = false;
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
        pacman.speed = turboMode ? TURBO_PAC_SPEED : CLASSIC_PAC_SPEED;
        trail = [];

        const base = turboMode ? TURBO_GHOST_BASE : CLASSIC_GHOST_BASE;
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
                    player_id: pl.player_id,
                    username: pl.username,
                    score: score,
                    level: level,
                }),
            })
                .then(r => r.ok ? r.json() : null)
                .then(d => {
                    if (d && Array.isArray(d.leaderboard) && window.__onGlobalLeaderboardUpdated) {
                        window.__onGlobalLeaderboardUpdated(d.leaderboard);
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

    let pauseMenuIdx = 0; // 0 = Resume, 1 = Exit Game

    function updatePauseMenuSelection() {
        if (overlayBtn) overlayBtn.classList.toggle('kbd-selected', state === 'paused' && pauseMenuIdx === 0);
        if (btnExit) btnExit.classList.toggle('kbd-selected', state === 'paused' && pauseMenuIdx === 1);
    }

    function showOverlay(title, sub, btnText, isPaused = false) {
        if (!overlay) return;
        overlayTitle.textContent = title;
        overlaySub.textContent = sub;
        overlayBtn.textContent = btnText;
        if (pauseSearchForm) pauseSearchForm.classList.toggle('visible', isPaused);
        if (btnExit) btnExit.classList.toggle('visible', isPaused);
        pauseMenuIdx = 0;
        updatePauseMenuSelection();
        overlay.classList.remove('hidden');
        if (isPaused) {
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
        if (overlay) overlay.classList.add('hidden');
    }

    function enterActiveUi() {
        document.body.classList.add('game-active');
        setTimeout(resizeCanvas, 20);
    }

    function exitToLanding() {
        if (!hasLanding) return;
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
        if (hasLanding && window.__pacbrowseWorkMode) return;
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
            showOverlay('PAUSED', 'Press Esc, Space, or Resume — or search below to open a new tab', 'Resume', true);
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
        return maze[r][c] === 1;
    }

    function drawMaze() {
        const theme = getTheme();
        const grad = ctx.createLinearGradient(0, 0, 0, LOGICAL_H);
        grad.addColorStop(0, theme.bg1);
        grad.addColorStop(1, theme.bg2);
        ctx.fillStyle = grad;
        ctx.fillRect(0, 0, LOGICAL_W, LOGICAL_H);

        // Animated themed ambient backdrop
        bgMotes.forEach(m => {
            if (theme.fx === 'matrix' || theme.fx === 'snow') {
                m.y = (m.y + m.v) % LOGICAL_H;
            } else if (theme.fx === 'embers') {
                m.y = (m.y - m.v + LOGICAL_H) % LOGICAL_H;
            } else {
                m.x = (m.x + m.v * 0.5) % LOGICAL_W;
            }
            ctx.fillStyle = theme.wall;
            ctx.globalAlpha = theme.fx === 'stars' ? 0.22 + 0.15 * Math.sin(tickCount * 0.05 + m.x) : 0.2;
            ctx.beginPath();
            ctx.arc(m.x, m.y, m.s, 0, Math.PI * 2);
            ctx.fill();
        });
        ctx.globalAlpha = 1;

        // Subtle themed background grid
        ctx.strokeStyle = theme.grid;
        ctx.lineWidth = 1;
        ctx.beginPath();
        for (let c = 0; c <= COLS; c++) {
            ctx.moveTo(c * TILE, 0);
            ctx.lineTo(c * TILE, LOGICAL_H);
        }
        for (let r = 0; r <= MAZE_ROWS; r++) {
            ctx.moveTo(0, r * TILE);
            ctx.lineTo(LOGICAL_W, r * TILE);
        }
        ctx.stroke();

        for (let r = 0; r < MAZE_ROWS; r++) {
            for (let c = 0; c < COLS; c++) {
                const cell = maze[r][c];
                const x = c * TILE;
                const y = r * TILE;
                if (cell === 1) {
                    ctx.fillStyle = theme.fill;
                    ctx.fillRect(x, y, TILE, TILE);
                    // Inner bevel accent
                    ctx.fillStyle = theme.inner;
                    ctx.fillRect(x + 4, y + 4, TILE - 8, TILE - 8);
                    // Draw neon rail borders only on edges adjacent to non-wall tiles
                    ctx.strokeStyle = theme.wall;
                    ctx.lineWidth = 2.2;
                    ctx.beginPath();
                    if (!isWall(c, r - 1)) { ctx.moveTo(x, y + 1); ctx.lineTo(x + TILE, y + 1); }
                    if (!isWall(c, r + 1)) { ctx.moveTo(x, y + TILE - 1); ctx.lineTo(x + TILE, y + TILE - 1); }
                    if (!isWall(c - 1, r)) { ctx.moveTo(x + 1, y); ctx.lineTo(x + 1, y + TILE); }
                    if (!isWall(c + 1, r)) { ctx.moveTo(x + TILE - 1, y); ctx.lineTo(x + TILE - 1, y + TILE); }
                    ctx.stroke();
                } else if (cell === 5) {
                    ctx.fillStyle = '#f472b6';
                    ctx.fillRect(x, y + TILE / 2 - 2, TILE, 4);
                } else if (cell === 0) {
                    ctx.fillStyle = theme.dot;
                    ctx.beginPath();
                    ctx.arc(x + TILE / 2, y + TILE / 2, 2.5, 0, Math.PI * 2);
                    ctx.fill();
                } else if (cell === 3) {
                    const pulse = 5.2 + Math.sin(tickCount * 0.18) * 1.6;
                    ctx.fillStyle = '#ffd700';
                    ctx.shadowColor = '#ffd700';
                    ctx.shadowBlur = 11;
                    ctx.beginPath();
                    ctx.arc(x + TILE / 2, y + TILE / 2, pulse, 0, Math.PI * 2);
                    ctx.fill();
                    ctx.shadowBlur = 0;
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
                    ctx.save();
                    ctx.translate(t.x, t.y + syOff);
                    ctx.rotate(tickCount * 0.08 + idx);
                    ctx.fillStyle = idx % 2 === 0
                        ? `rgba(254, 240, 138, ${Math.min(1, alpha * 1.9)})`
                        : `rgba(125, 211, 252, ${Math.min(1, alpha * 1.9)})`;
                    ctx.shadowColor = '#fef08a';
                    ctx.shadowBlur = 10;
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
                    const fill = pacStyle.trail === 'rainbow'
                        ? `hsla(${(tickCount * 12 + idx * 24) % 360}, 95%, 62%, ${alpha})`
                        : hexToRgba(pacStyle.color, alpha);
                    ctx.save();
                    ctx.fillStyle = fill;
                    ctx.shadowColor = fill;
                    ctx.shadowBlur = 10;
                    ctx.beginPath();
                    ctx.arc(t.x, t.y, TILE * (0.22 + lifeRatio * 0.2), 0, Math.PI * 2);
                    ctx.fill();
                    ctx.restore();
                }
            });
        }

        const radius = TILE * 0.44;
        ctx.save();
        ctx.translate(pacman.x, pacman.y);
        ctx.rotate(pacman.dir.angle);
        ctx.fillStyle = pacStyle.color;
        ctx.shadowColor = hexToRgba(pacStyle.color, 0.7);
        ctx.shadowBlur = 14;
        ctx.beginPath();
        ctx.moveTo(0, 0);
        ctx.arc(0, 0, radius, pacman.mouth, Math.PI * 2 - pacman.mouth);
        ctx.closePath();
        ctx.fill();
        ctx.shadowBlur = 0;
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
            ctx.fillStyle = isFright ? (flashWhite ? '#f8fafc' : '#2563eb') : g.color;
            ctx.shadowColor = isFright ? '#3b82f6' : g.color;
            ctx.shadowBlur = 9;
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
            ctx.shadowBlur = 0;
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

    function syncBackgroundAudio() {
        if (state !== 'playing' || audio.muted || document.hidden || (hasLanding && window.__pacbrowseWorkMode)) {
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
        if ((hasLanding && window.__pacbrowseWorkMode) || document.hidden) {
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

    window.__setPacWorkMode = function(on) {
        if (!hasLanding) return;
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
            if (pacRafId === null) {
                lastTime = 0;
                pacRafId = requestAnimationFrame(loop);
            }
        }
    };

    function setDir(d) {
        if (hasLanding && window.__pacbrowseWorkMode) return;
        if (state === 'idle' || state === 'attract') startNewGame();
        if (state === 'playing' || state === 'ready') pacman.nextDir = d;
    }

    window.addEventListener('keydown', (e) => {
        if (hasLanding && window.__pacbrowseWorkMode) return;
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
                if (btnExit && btnExit.classList.contains('visible')) {
                    pauseMenuIdx = pauseMenuIdx === 0 ? 1 : 0;
                    updatePauseMenuSelection();
                }
                return;
            }
            if (e.key === 'Enter') {
                e.preventDefault();
                if (pauseMenuIdx === 1 && btnExit && btnExit.classList.contains('visible')) {
                    exitToLanding();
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
                if (state === 'playing' || state === 'ready' || state === 'paused') {
                    e.preventDefault();
                    togglePause();
                }
                break;
        }
    }, true);

    function toggleMute() {
        audio.muted = !audio.muted;
        if (audio.muted) {
            audio.stopAll();
        } else {
            audio.preload();
        }
        if (btnMute) {
            btnMute.textContent = audio.muted ? '🔇 Muted' : '🔊 Sound';
            btnMute.classList.toggle('active', !audio.muted);
        }
    }

    if (stageWrap) {
        stageWrap.addEventListener('mouseenter', () => audio.preload(), { once: true });
        stageWrap.addEventListener('click', () => {
            stageWrap.focus();
            if (state === 'idle' || state === 'attract' || state === 'gameover') {
                startNewGame();
            }
        });
    }
    if (launchPlayBtn) {
        launchPlayBtn.addEventListener('mouseenter', () => audio.preload(), { once: true });
        launchPlayBtn.addEventListener('click', (e) => {
            e.stopPropagation();
            startNewGame();
        });
    }
    if (overlayBtn) {
        overlayBtn.addEventListener('click', (e) => {
            e.stopPropagation();
            if (state === 'paused') togglePause();
            else startNewGame();
        });
    }
    if (btnPause) btnPause.addEventListener('click', togglePause);
    if (btnRestart) btnRestart.addEventListener('click', startNewGame);
    if (btnMute) btnMute.addEventListener('click', toggleMute);
    if (btnCrt) btnCrt.addEventListener('click', () => {
        const on = stageWrap.classList.toggle('crt');
        btnCrt.classList.toggle('active', on);
    });
    if (btnTurbo) btnTurbo.addEventListener('click', () => {
        turboMode = !turboMode;
        btnTurbo.classList.toggle('active', turboMode);
        pacman.speed = turboMode ? TURBO_PAC_SPEED : CLASSIC_PAC_SPEED;
        const base = turboMode ? TURBO_GHOST_BASE : CLASSIC_GHOST_BASE;
        ghosts.forEach(g => {
            g.speed = Math.min(base + 0.45, base + (level - 1) * 0.06);
        });
    });
    if (pauseSearchForm) {
        pauseSearchForm.addEventListener('click', (e) => e.stopPropagation());
    }
    if (btnExit) {
        btnExit.addEventListener('click', (e) => {
            e.stopPropagation();
            exitToLanding();
        });
    }

    const searchInput = document.getElementById('google-search-input');
    if (searchInput) {
        searchInput.addEventListener('focus', () => {
            if (state === 'playing') togglePause();
        });
    }

    document.querySelectorAll('[data-dir]').forEach(btn => {
        btn.addEventListener('click', (e) => {
            e.stopPropagation();
            const d = btn.getAttribute('data-dir');
            if (d === 'left') setDir(DIRS.LEFT);
            if (d === 'right') setDir(DIRS.RIGHT);
            if (d === 'up') setDir(DIRS.UP);
            if (d === 'down') setDir(DIRS.DOWN);
            stageWrap.focus();
        });
    });

    resetMaze();
    resetPositions();
    updateHUD();
    if (!hasLanding) {
        showOverlay('PAC-MAN', 'Click anywhere or press any Arrow Key to start!', 'Click to Play');
    }
    resizeCanvas();
    document.addEventListener('visibilitychange', () => {
        if (document.hidden) {
            audio.stopLoop();
        } else if (!(hasLanding && window.__pacbrowseWorkMode) && pacRafId === null) {
            lastTime = 0;
            pacRafId = requestAnimationFrame(loop);
        }
    });
    if (!(hasLanding && window.__pacbrowseWorkMode) && !document.hidden) {
        pacRafId = requestAnimationFrame(loop);
    }
})();
