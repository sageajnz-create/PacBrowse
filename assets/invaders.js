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
        return [overlayBtn, btnExit].filter(b => b && getComputedStyle(b).display !== 'none');
    }

    function updatePauseMenuSelection() {
        const btns = getVisiblePauseButtons();
        [overlayBtn, btnExit].forEach(b => {
            if (b) b.classList.remove('menu-selected');
        });
        if (state === 'paused' && btns.length > 0) {
            pauseMenuIdx = ((pauseMenuIdx % btns.length) + btns.length) % btns.length;
            btns[pauseMenuIdx].classList.add('menu-selected');
        }
    }

    let highScore = Number(window.__PACBROWSE_INVADERS_HIGH || localStorage.getItem('pacbrowse_invaders_high') || 0);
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
    }

    if (typeof ResizeObserver !== 'undefined' && stageWrap) {
        new ResizeObserver(resizeCanvas).observe(stageWrap);
    }
    window.addEventListener('resize', resizeCanvas);

    // Lightweight Procedural Web Audio Synth (respects PacBrowse Sound Mixer)
    const sfx = {
        ctx: null,
        getGain(channel = 'sfx') {
            const m = window.__pacbrowseGetAudioMixer ? window.__pacbrowseGetAudioMixer() : null;
            if (!m) return 0.35;
            if (m.muted) return 0;
            const chMuted = m.mixer && m.mixer.chMuted && m.mixer.chMuted[channel];
            if (chMuted) return 0;
            const master = m.mixer ? m.mixer.master : 0.85;
            const chVol = m.mixer && typeof m.mixer[channel] === 'number' ? m.mixer[channel] : 0.9;
            return Math.max(0, Math.min(1, master * chVol)) * 0.35;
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
        tone(freqStart, freqEnd, dur, type = 'square', channel = 'sfx', volMul = 1) {
            const g = this.getGain(channel) * volMul;
            if (g <= 0.002) return;
            const c = this.ensureCtx();
            if (!c) return;
            const now = c.currentTime;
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
            gain.connect(c.destination);
            osc.start(now);
            osc.stop(now + dur + 0.01);
        },
        shoot(lvl) {
            this.tone(720 + lvl * 45, 220, 0.08, 'sawtooth', 'sfx', 0.45);
        },
        cluck() {
            this.tone(420 + Math.random() * 160, 180, 0.11, 'triangle', 'sfx', 0.7);
        },
        hit() {
            this.tone(240, 110, 0.06, 'square', 'sfx', 0.5);
        },
        powerup() {
            this.tone(520, 1040, 0.16, 'sine', 'jingles', 0.85);
            setTimeout(() => this.tone(780, 1320, 0.14, 'triangle', 'jingles', 0.7), 65);
        },
        playerHit() {
            this.tone(180, 42, 0.34, 'sawtooth', 'sfx', 1.0);
        },
        waveClear() {
            this.tone(440, 660, 0.14, 'triangle', 'jingles', 0.8);
            setTimeout(() => this.tone(660, 990, 0.2, 'triangle', 'jingles', 0.85), 110);
        },
        bossWarn() {
            this.tone(160, 260, 0.24, 'sawtooth', 'sirens', 0.85);
        },
    };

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
    let rafId = null;
    let lastTime = 0;
    let accumulator = 0;

    // Input state
    const keys = new Set();
    let joyVec = { x: 0, y: 0 };
    let dpadVec = { x: 0, y: 0 };
    let pointerTarget = null;
    let pointerDown = false;

    // Player
    const player = {
        x: W / 2,
        y: H - 56,
        vx: 0,
        vy: 0,
        w: 34,
        h: 32,
        weaponLevel: 1, // 1..5
        plasma: false,
        shield: false,
        heat: 0, // 0..100
        overheated: false,
        fireCd: 0,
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
    let stars = Array.from({ length: 75 }, () => {
        const a = 0.3 + Math.random() * 0.7;
        return {
            x: Math.random() * W,
            y: Math.random() * H,
            s: 0.7 + Math.random() * 1.9,
            sp: 0.4 + Math.random() * 1.8,
            a,
            // Precomputed: the alpha never changes, so avoid rebuilding the
            // rgba() string for every star on every frame.
            col: `rgba(226, 232, 240, ${a})`,
        };
    });
    // Static background gradient, created once instead of every frame.
    let bgGrad = null;

    function getTurboMult() {
        const m = window.__pacbrowseGetAudioMixer ? window.__pacbrowseGetAudioMixer() : null;
        const t = m && typeof m.turboStrength === 'number' ? m.turboStrength : 0;
        return 1 + (t / 100) * 0.55;
    }

    function getPlayerColor() {
        const s = (window.__PACBROWSE_PLAYER && window.__PACBROWSE_PLAYER.pac_style) || {};
        return /^#[0-9a-fA-F]{3,8}$/.test(s.color || '') ? s.color : '#38bdf8';
    }

    function addScore(pts) {
        score += pts;
        if (score > highScore) {
            highScore = score;
            window.__PACBROWSE_INVADERS_HIGH = highScore;
            try { localStorage.setItem('pacbrowse_invaders_high', String(highScore)); } catch (_) {}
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
        overlayTitle.textContent = title;
        overlaySub.textContent = sub;
        overlayBtn.textContent = btnText;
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

    function spawnWave(wNum) {
        enemies = [];
        boss = null;
        enemyBullets = [];
        const pattern = wNum % 5;

        if (pattern === 0) {
            // Boss Wave every 5 waves!
            const hp = 45 + wNum * 12;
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
            };
            waveBannerText = `⚠ BOSS WAVE ${wNum}: CYBER-HEN DREADNOUGHT!`;
            waveBannerTimer = 140;
            if (state === 'playing') sfx.bossWarn();
            return;
        }

        const hpBoost = Math.floor((wNum - 1) / 5);
        if (pattern === 1) {
            // Classic Marching Grid
            const cols = 9;
            const rows = 4;
            const startX = 110;
            const gapX = 62;
            const startY = 66;
            const gapY = 46;
            for (let r = 0; r < rows; r++) {
                for (let c = 0; c < cols; c++) {
                    const tier = r === 0 ? 2 : (r === 1 ? 1 : 0);
                    enemies.push(makeEnemy(startX + c * gapX, startY + r * gapY, tier, hpBoost, 'grid', c + r * 0.25));
                }
            }
        } else if (pattern === 2) {
            // Sine-Wave Swoopers
            const count = 24;
            for (let i = 0; i < count; i++) {
                const row = Math.floor(i / 8);
                const col = i % 8;
                const tier = row === 0 ? 2 : (row === 1 ? 1 : 0);
                enemies.push(makeEnemy(110 + col * 70, 62 + row * 48, tier, hpBoost, 'sine', i * 0.45));
            }
        } else if (pattern === 3) {
            // V-Formation Squadron
            for (let i = 0; i < 22; i++) {
                const side = i % 2 === 0 ? -1 : 1;
                const idx = Math.floor(i / 2);
                const x = W / 2 + side * (28 + idx * 28);
                const y = 58 + idx * 24;
                if (x > 48 && x < W - 48) {
                    const tier = idx < 3 ? 2 : (idx < 7 ? 1 : 0);
                    enemies.push(makeEnemy(x, y, tier, hpBoost, 'vform', idx * 0.3));
                }
            }
        } else {
            // Rotating Twin Rings
            const rings = [10, 14];
            rings.forEach((n, rIdx) => {
                const rad = rIdx === 0 ? 70 : 128;
                for (let i = 0; i < n; i++) {
                    const ang = (i / n) * Math.PI * 2;
                    const tier = rIdx === 0 ? 2 : (i % 2 === 0 ? 1 : 0);
                    const e = makeEnemy(W / 2 + Math.cos(ang) * rad, 150 + Math.sin(ang) * (rad * 0.52), tier, hpBoost, 'ring', ang);
                    e.ringRadius = rad;
                    e.ringIdx = rIdx;
                    enemies.push(e);
                }
            });
        }
        waveBannerText = `WAVE ${wNum}`;
        waveBannerTimer = 95;
    }

    function makeEnemy(x, y, tier, hpBoost, mode, phase) {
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
            flash: 0,
            diving: false,
            diveVx: 0,
            diveVy: 0,
            fireCd: 70 + Math.floor(Math.random() * 190),
        };
    }

    function resetGame(targetState) {
        state = targetState;
        score = 0;
        wave = 1;
        lives = 3;
        scoreSubmitted = false;
        bullets = [];
        enemyBullets = [];
        pickups = [];
        particles = [];
        popups = [];
        player.x = W / 2;
        player.y = H - 56;
        player.vx = 0;
        player.vy = 0;
        player.weaponLevel = 1;
        player.plasma = false;
        player.shield = false;
        player.heat = 0;
        player.overheated = false;
        player.fireCd = 0;
        player.invuln = 60;
        spawnWave(1);
        updateHUD();
    }

    function startNewGame() {
        if (hasLanding && !isArcadeOnly() && window.__pacbrowseWorkMode) return;
        sfx.ensureCtx();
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
        if (isArcadeOnly()) {
            if (state === 'playing' || state === 'paused') submitFinalScore();
            if (window.ipc && typeof window.ipc.postMessage === 'function') {
                window.ipc.postMessage(JSON.stringify({ type: 'toggle_work_mode' }));
            }
            return;
        }
        if (!hasLanding) return;
        if (state === 'playing' || state === 'paused') submitFinalScore();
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
        const col = player.plasma ? '#f472b6' : '#38bdf8';

        const addBolt = (ox, oy, vx, vy) => {
            bullets.push({ x: player.x + ox, y: player.y + oy, vx, vy, dmg, col, plasma: player.plasma });
        };

        if (lvl === 1) {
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
        player.heat = Math.min(100, player.heat + (player.plasma ? 7.5 : 5.5));
        if (player.heat >= 100) {
            player.overheated = true;
            addPopup(player.x, player.y - 26, 'OVERHEAT!', '#fb7185');
        }
        if (state === 'playing') sfx.shoot(lvl);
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
            const types = ['weapon', 'weapon', 'plasma', 'shield', 'drumstick', 'star'];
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
        if (screenShake > 0) screenShake *= 0.86;
        if (waveBannerTimer > 0) waveBannerTimer--;

        // Starfield
        stars.forEach(s => {
            s.y += s.sp * turbo;
            if (s.y > H) {
                s.y = -4;
                s.x = Math.random() * W;
            }
        });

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
            if (pointerTarget && pointerDown) {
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

        if (player.fireCd > 0) player.fireCd--;
        if (player.invuln > 0) player.invuln--;
        if (player.overheated) {
            player.heat = Math.max(0, player.heat - 1.35);
            if (player.heat <= 15) player.overheated = false;
        }

        // Bullets
        for (let i = bullets.length - 1; i >= 0; i--) {
            const b = bullets[i];
            b.x += b.vx * turbo;
            b.y += b.vy * turbo;
            if (b.y < -20 || b.x < -20 || b.x > W + 20) {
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
            if (state === 'playing' && !e.diving && e.tier === 2 && Math.random() < 0.0012 * (1 + wave * 0.08)) {
                e.diving = true;
                const ang = Math.atan2(player.y - e.y, player.x - e.x);
                e.diveVx = Math.cos(ang) * 2.5;
                e.diveVy = Math.max(1.8, Math.sin(ang) * 2.5);
            }

            // Egg / Plasma Drop
            e.fireCd -= turbo;
            if (e.fireCd <= 0) {
                e.fireCd = Math.max(55, 195 - wave * 6) + Math.random() * 140;
                if (Math.random() < 0.45) {
                    enemyBullets.push({
                        x: e.x,
                        y: e.y + 12,
                        vx: (e.tier === 2 ? (player.x - e.x) * 0.004 : 0),
                        vy: 2.7 + Math.min(2.2, wave * 0.14),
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
                    if (!b.plasma) bullets.splice(j, 1);
                    else b.dmg = Math.max(1, b.dmg - 1);
                    if (e.hp <= 0) {
                        const pts = (e.tier === 2 ? 250 : e.tier === 1 ? 150 : 100) + (wave - 1) * 10;
                        if (state === 'playing') {
                            addScore(pts);
                            addPopup(e.x, e.y, `+${pts}`, '#fde047');
                            sfx.cluck();
                            maybeDropPickup(e.x, e.y, e.tier);
                        }
                        const col = e.tier === 2 ? '#fb7185' : e.tier === 1 ? '#c084fc' : '#22d3ee';
                        spawnParticles(e.x, e.y, col, 14, 3.6);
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
        if (boss) {
            if (boss.flash > 0) boss.flash--;
            if (boss.y < boss.targetY) {
                boss.y += 1.8 * turbo;
            } else {
                boss.x += boss.vx * turbo;
                if (boss.x < 75 || boss.x > W - 75) boss.vx *= -1;
            }
            boss.fireTimer -= turbo;
            if (boss.fireTimer <= 0) {
                boss.phase = (boss.phase + 1) % 3;
                if (boss.phase === 0) {
                    for (let a = -2; a <= 2; a++) {
                        enemyBullets.push({ x: boss.x + a * 18, y: boss.y + 34, vx: a * 0.75, vy: 3.3, egg: true });
                    }
                    boss.fireTimer = 50;
                } else if (boss.phase === 1) {
                    const ang = Math.atan2(player.y - boss.y, player.x - boss.x);
                    for (let k = -1; k <= 1; k++) {
                        const a = ang + k * 0.22;
                        enemyBullets.push({ x: boss.x, y: boss.y + 30, vx: Math.cos(a) * 3.8, vy: Math.sin(a) * 3.8, egg: false });
                    }
                    boss.fireTimer = 42;
                } else {
                    for (let a = -3; a <= 3; a++) {
                        enemyBullets.push({ x: boss.x, y: boss.y + 26, vx: a * 1.1, vy: 3.0, egg: false });
                    }
                    boss.fireTimer = 65;
                }
            }

            for (let j = bullets.length - 1; j >= 0; j--) {
                const b = bullets[j];
                if (Math.abs(b.x - boss.x) < boss.w * 0.5 && Math.abs(b.y - boss.y) < boss.h * 0.5) {
                    boss.hp -= b.dmg;
                    boss.flash = 5;
                    bullets.splice(j, 1);
                    spawnParticles(b.x, b.y, '#fde047', 4, 2.2);
                    if (boss.hp <= 0) {
                        const pts = 2500 + wave * 250;
                        if (state === 'playing') {
                            addScore(pts);
                            addPopup(boss.x, boss.y, `BOSS DEFEATED +${pts}!`, '#ffd700');
                            sfx.waveClear();
                            pickups.push({ x: boss.x - 24, y: boss.y, vy: 1.7, type: 'weapon', bob: 0 });
                            pickups.push({ x: boss.x + 24, y: boss.y, vy: 1.7, type: 'star', bob: 1 });
                        }
                        screenShake = 18;
                        spawnParticles(boss.x, boss.y, '#fb7185', 45, 5.5);
                        spawnParticles(boss.x, boss.y, '#ffd700', 30, 4.2);
                        boss = null;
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
            pt.x += pt.vx;
            pt.y += pt.vy;
            pt.life -= pt.decay;
            if (pt.life <= 0) particles.splice(i, 1);
        }
        for (let i = popups.length - 1; i >= 0; i--) {
            const pp = popups[i];
            pp.y -= 0.7;
            pp.life -= 0.02;
            if (pp.life <= 0) popups.splice(i, 1);
        }

        // Next Wave
        if (enemies.length === 0 && !boss) {
            wave++;
            if (state === 'playing') {
                sfx.waveClear();
                addScore(300);
            } else if (wave > 6) {
                wave = 1;
            }
            spawnWave(wave);
            updateHUD();
        }
    }

    function drawChicken(x, y, tier, flash, scale = 1) {
        ctx.save();
        ctx.translate(x, y);
        ctx.scale(scale, scale);
        const flap = Math.sin(tickCount * 0.22 + x * 0.05) * 4;

        const bodyCol = flash > 0 ? '#ffffff' : (tier === 2 ? '#fb7185' : tier === 1 ? '#c084fc' : '#22d3ee');
        const wingCol = flash > 0 ? '#ffffff' : (tier === 2 ? '#f43f5e' : tier === 1 ? '#a855f7' : '#0ea5e9');

        // Wings
        ctx.fillStyle = wingCol;
        ctx.beginPath();
        ctx.ellipse(-14, -1 + flap * 0.4, 8, 5, -0.35, 0, Math.PI * 2);
        ctx.ellipse(14, -1 + flap * 0.4, 8, 5, 0.35, 0, Math.PI * 2);
        ctx.fill();

        // Body
        ctx.fillStyle = bodyCol;
        ctx.beginPath();
        ctx.ellipse(0, 1, 11, 12, 0, 0, Math.PI * 2);
        ctx.fill();

        // Crest (Mohawk)
        ctx.fillStyle = '#fde047';
        ctx.beginPath();
        ctx.moveTo(-4, -10);
        ctx.lineTo(0, -16);
        ctx.lineTo(4, -10);
        ctx.fill();

        // Cyber Visor
        ctx.fillStyle = '#090d16';
        ctx.fillRect(-7, -4, 14, 4);
        ctx.fillStyle = tier === 2 ? '#fde047' : '#67e8f9';
        ctx.fillRect(-5, -3, 4, 2);
        ctx.fillRect(1, -3, 4, 2);

        // Beak
        ctx.fillStyle = '#fb923c';
        ctx.beginPath();
        ctx.moveTo(-3, 2);
        ctx.lineTo(3, 2);
        ctx.lineTo(0, 6);
        ctx.closePath();
        ctx.fill();
        ctx.restore();
    }

    function drawPlayer() {
        if (player.invuln > 0 && Math.floor(tickCount / 4) % 2 === 0) return;
        const col = getPlayerColor();
        ctx.save();
        ctx.translate(player.x, player.y);
        ctx.rotate(player.tilt);

        // Thruster flame
        const flameH = 9 + Math.random() * 7;
        ctx.fillStyle = '#fb923c';
        ctx.beginPath();
        ctx.moveTo(-6, 13);
        ctx.lineTo(6, 13);
        ctx.lineTo(0, 13 + flameH);
        ctx.closePath();
        ctx.fill();

        // Ship hull
        ctx.shadowColor = col;
        ctx.shadowBlur = 12;
        ctx.fillStyle = col;
        ctx.beginPath();
        ctx.moveTo(0, -18);
        ctx.lineTo(16, 12);
        ctx.lineTo(6, 9);
        ctx.lineTo(0, 14);
        ctx.lineTo(-6, 9);
        ctx.lineTo(-16, 12);
        ctx.closePath();
        ctx.fill();

        // Cockpit
        ctx.shadowBlur = 0;
        ctx.fillStyle = '#e0f2fe';
        ctx.beginPath();
        ctx.ellipse(0, -2, 4, 7, 0, 0, Math.PI * 2);
        ctx.fill();

        // Energy Shield
        if (player.shield) {
            ctx.strokeStyle = 'rgba(34, 211, 238, 0.85)';
            ctx.lineWidth = 2.2;
            ctx.beginPath();
            ctx.arc(0, 0, 24, 0, Math.PI * 2);
            ctx.stroke();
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
            bgGrad = ctx.createLinearGradient(0, 0, 0, H);
            bgGrad.addColorStop(0, '#030614');
            bgGrad.addColorStop(1, '#091128');
        }
        ctx.fillStyle = bgGrad;
        ctx.fillRect(0, 0, W, H);

        // Subtle perspective grid lines (single batched path)
        ctx.strokeStyle = 'rgba(56, 189, 248, 0.06)';
        ctx.lineWidth = 1;
        ctx.beginPath();
        for (let x = 0; x <= W; x += 48) {
            ctx.moveTo(x, 0);
            ctx.lineTo(x, H);
        }
        ctx.stroke();

        // Stars
        stars.forEach(s => {
            ctx.fillStyle = s.col;
            ctx.fillRect(s.x, s.y, s.s, s.s);
        });

        // Pickups (no per-pickup save/restore: style set once, position offset inline)
        if (pickups.length) {
            ctx.font = '18px sans-serif';
            ctx.textAlign = 'center';
            ctx.textBaseline = 'middle';
            pickups.forEach(p => {
                const icon = p.type === 'weapon' ? '⚡'
                    : p.type === 'plasma' ? '🔥'
                    : p.type === 'shield' ? '🛡️'
                    : p.type === 'star' ? '⭐'
                    : '🍗';
                ctx.fillText(icon, p.x + Math.sin(p.bob) * 3, p.y);
            });
            ctx.textBaseline = 'alphabetic';
        }

        // Player Bullets (cached glow sprite instead of per-bullet shadowBlur)
        bullets.forEach(b => {
            drawGlow(b.x, b.y - 1, b.col, b.plasma ? 4 : 3, 8);
            ctx.fillStyle = b.col;
            ctx.fillRect(b.x - (b.plasma ? 3 : 2), b.y - 8, b.plasma ? 6 : 4, 14);
        });

        // Enemy Bullets (Eggs / Plasma)
        enemyBullets.forEach(eb => {
            ctx.fillStyle = eb.egg ? '#fef08a' : '#fb7185';
            ctx.beginPath();
            ctx.ellipse(eb.x, eb.y, eb.egg ? 4.5 : 4, eb.egg ? 6 : 4, 0, 0, Math.PI * 2);
            ctx.fill();
        });

        // Enemies
        enemies.forEach(e => drawChicken(e.x, e.y, e.tier, e.flash, 1));

        // Boss
        if (boss) {
            drawChicken(boss.x, boss.y, 2, boss.flash, 2.8);
            const barW = 280;
            const bx = (W - barW) / 2;
            ctx.fillStyle = 'rgba(15, 23, 42, 0.85)';
            ctx.fillRect(bx - 2, 16, barW + 4, 12);
            ctx.fillStyle = '#fb7185';
            ctx.fillRect(bx, 18, barW * Math.max(0, boss.hp / boss.maxHp), 8);
            ctx.font = 'bold 10px Cascadia Mono, Consolas, monospace';
            ctx.fillStyle = '#f8fafc';
            ctx.textAlign = 'center';
            ctx.fillText('CYBER-HEN DREADNOUGHT', W / 2, 13);
        }

        // Player
        drawPlayer();

        // Particles
        particles.forEach(pt => {
            ctx.globalAlpha = Math.max(0, pt.life);
            ctx.fillStyle = pt.color;
            ctx.beginPath();
            ctx.arc(pt.x, pt.y, pt.r, 0, Math.PI * 2);
            ctx.fill();
        });
        ctx.globalAlpha = 1;

        // Popups
        popups.forEach(pp => {
            ctx.globalAlpha = Math.max(0, pp.life);
            ctx.font = 'bold 13px Cascadia Mono, Consolas, monospace';
            ctx.fillStyle = pp.color;
            ctx.textAlign = 'center';
            ctx.fillText(pp.text, pp.x, pp.y);
        });
        ctx.globalAlpha = 1;

        // Weapon Heat Bar (bottom-left during play)
        if (state === 'playing') {
            ctx.fillStyle = 'rgba(15, 23, 42, 0.78)';
            ctx.fillRect(16, H - 24, 124, 10);
            ctx.fillStyle = player.overheated ? '#ef4444' : (player.heat > 70 ? '#f59e0b' : '#38bdf8');
            ctx.fillRect(18, H - 22, 120 * (player.heat / 100), 6);
            ctx.font = 'bold 10px Cascadia Mono, Consolas, monospace';
            ctx.fillStyle = player.overheated ? '#fca5a5' : '#94a3b8';
            ctx.textAlign = 'left';
            ctx.fillText(player.overheated ? 'OVERHEAT!' : `HEAT • LVL ${player.weaponLevel}`, 16, H - 29);
        }

        // Wave Banner
        if (waveBannerTimer > 0) {
            ctx.save();
            ctx.globalAlpha = Math.min(1, waveBannerTimer / 25);
            ctx.font = '900 22px Cascadia Mono, Consolas, monospace';
            ctx.fillStyle = '#fde047';
            ctx.textAlign = 'center';
            ctx.shadowColor = 'rgba(253, 224, 71, 0.5)';
            ctx.shadowBlur = 14;
            ctx.fillText(waveBannerText, W / 2, H / 2 - 20);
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
                else togglePause();
                return;
            }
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
        stageWrap.addEventListener('pointerdown', (e) => {
            if (!isMyGame() || state !== 'playing') return;
            if (e.target && e.target.closest && e.target.closest('button, input, .arcade-joystick, .floating-dpad, .pacman-overlay')) return;
            const rect = canvas.getBoundingClientRect();
            pointerDown = true;
            pointerTarget = {
                x: ((e.clientX - rect.left) / rect.width) * W,
                y: ((e.clientY - rect.top) / rect.height) * H,
            };
        });
        stageWrap.addEventListener('pointermove', (e) => {
            if (!isMyGame() || !pointerDown) return;
            const rect = canvas.getBoundingClientRect();
            pointerTarget = {
                x: ((e.clientX - rect.left) / rect.width) * W,
                y: ((e.clientY - rect.top) / rect.height) * H,
            };
        });
        window.addEventListener('pointerup', () => { pointerDown = false; });
        window.addEventListener('pointercancel', () => { pointerDown = false; });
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
        stopForSwitch() {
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
        // First load into Space Invaders (e.g. restored from localStorage) must
        // run the same activation path as an explicit switch, so game-active is
        // set and the render loop starts without requiring a reload.
        window.__pacbrowseInvadersApi.activate();
    }
})();
