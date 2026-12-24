(() => {
    if (window.__pacCtrlLoaded) return;
    window.__pacCtrlLoaded = true;

    // Sites that ship their own controller support use the Web Gamepad API.
    // Detect that from page code and hand control over to the site, instead of
    // driving PacBrowse's virtual cursor/synthetic clicks on top of it (which
    // otherwise double-controls the page).
    const origGetGamepads = typeof navigator !== 'undefined'
        && typeof navigator.getGamepads === 'function'
        ? navigator.getGamepads.bind(navigator)
        : null;
    const origAddEventListener = typeof EventTarget !== 'undefined'
        && EventTarget.prototype
        && typeof EventTarget.prototype.addEventListener === 'function'
        ? EventTarget.prototype.addEventListener
        : null;
    const GAMEPAD_EVENTS = { gamepadconnected: 1, gamepaddisconnected: 1 };
    let nativeControllerActive = false;

    function isPacBrowseInternal() {
        // PacBrowse's own arcade pages (Pac-Man + Space Invaders + Chess) implement
        // controller support ON TOP of us; they must not trigger the handoff.
        if (window.__pacbrowsePacApi || window.__pacbrowseInvadersApi || window.__pacbrowseChessApi) return true;
        if (document.getElementById('pacman-canvas') || document.getElementById('invaders-canvas') || document.getElementById('chess-canvas')) return true;
        if (document.body && document.body.classList && document.body.classList.contains('arcade-only')) return true;
        return false;
    }

    function noteNativeController() {
        if (nativeControllerActive) return;
        if (isPacBrowseInternal()) return;
        nativeControllerActive = true;
        try { setActive(false); } catch (_) {}
        if (cursorEl) cursorEl.style.display = 'none';
        if (focusEl) focusEl.style.display = 'none';
        stickLx = 0; stickLy = 0; stickRx = 0; stickRy = 0;
        smoothVx = 0; smoothVy = 0; smoothSx = 0; smoothSy = 0;
        lastMotionTs = 0;
    }

    // This runs as an initialization script (before any page script), so page
    // code that polls getGamepads() or listens for gamepad events is observable
    // here. Our own fallback poller calls the saved original directly, so it
    // cannot trigger a false positive.
    if (origGetGamepads) {
        const patchedGetGamepads = function () {
            noteNativeController();
            return origGetGamepads.apply(navigator, arguments);
        };
        try {
            Object.defineProperty(navigator, 'getGamepads', {
                configurable: true,
                writable: true,
                value: patchedGetGamepads,
            });
        } catch (_) {
            try { navigator.getGamepads = patchedGetGamepads; } catch (_) {}
        }
    }
    if (origAddEventListener) {
        try {
            EventTarget.prototype.addEventListener = function (type, listener, options) {
                if (GAMEPAD_EVENTS[type]) noteNativeController();
                return origAddEventListener.call(this, type, listener, options);
            };
        } catch (_) {}
    }

    const INTERACTIVE_SEL = [
        'a[href]',
        'button:not([disabled])',
        'input:not([type="hidden"]):not([disabled])',
        'textarea:not([disabled])',
        'select:not([disabled])',
        'summary',
        '[role="button"]',
        '[role="link"]',
        '[role="tab"]',
        '[role="menuitem"]',
        '[contenteditable="true"]',
        '.pb-select-opt',
        '.pac-swatch',
        '.pac-chip',
        '.sugg-item',
        '.omni-sugg-item',
        '[tabindex]:not([tabindex="-1"])',
    ].join(',');

    const NON_TEXT_INPUT_TYPES = new Set([
        'button', 'submit', 'reset', 'checkbox', 'radio',
        'range', 'file', 'color', 'hidden', 'image',
    ]);

    let active = false;
    let hostFocused = true;
    let cx = Math.round(window.innerWidth * 0.5);
    let cy = Math.round(window.innerHeight * 0.5);
    let focusedEl = null;
    let activeInputEl = null;
    let lastMouseX = -1;
    let lastMouseY = -1;
    let cursorEl = null;
    let focusEl = null;
    let lastGameDir = null;
    let lastNativeInputAt = 0;

    let stickLx = 0;
    let stickLy = 0;
    let stickRx = 0;
    let stickRy = 0;
    let stickUpdatedAt = 0;
    let smoothVx = 0;
    let smoothVy = 0;
    let smoothSx = 0;
    let smoothSy = 0;
    let scrollRemX = 0;
    let scrollRemY = 0;
    let motionRafId = 0;
    let lastMotionTs = 0;
    let lastHitTestTs = 0;
    let lastFocusGeom = '';

    function postHost(msg) {
        try {
            const payload = JSON.stringify(msg);
            if (window.PacBrowseBridge && typeof window.PacBrowseBridge.postMessage === 'function') {
                window.PacBrowseBridge.postMessage(payload);
                return true;
            }
            if (window.ipc && typeof window.ipc.postMessage === 'function') {
                window.ipc.postMessage(payload);
                return true;
            }
        } catch (_) {}
        return false;
    }

    function ensureOverlayElements() {
        if (!document.documentElement) return false;
        if (!cursorEl || !cursorEl.isConnected) {
            cursorEl = document.getElementById('__pac_ctrl_cursor');
            if (!cursorEl) {
                cursorEl = document.createElement('div');
                cursorEl.id = '__pac_ctrl_cursor';
                cursorEl.setAttribute('style', [
                    'position:fixed',
                    'left:0',
                    'top:0',
                    'width:22px',
                    'height:22px',
                    'margin:-11px 0 0 -11px',
                    'border-radius:50%',
                    'border:2.5px solid #52b8ae',
                    'background:radial-gradient(circle, rgba(223,125,68,0.92) 0 3px, rgba(82,184,174,0.18) 4px, transparent 100%)',
                    'box-shadow:0 0 12px rgba(82,184,174,0.85), 0 0 4px rgba(0,0,0,0.9)',
                    'pointer-events:none',
                    'z-index:2147483647',
                    'display:none',
                    'transition:border-color 0.12s ease',
                    'will-change:transform',
                ].join(';'));
                document.documentElement.appendChild(cursorEl);
            }
        }
        if (!focusEl || !focusEl.isConnected) {
            focusEl = document.getElementById('__pac_ctrl_focus');
            if (!focusEl) {
                focusEl = document.createElement('div');
                focusEl.id = '__pac_ctrl_focus';
                focusEl.setAttribute('style', [
                    'position:fixed',
                    'left:0',
                    'top:0',
                    'width:0',
                    'height:0',
                    'border-radius:8px',
                    'border:2px solid #df7d44',
                    'box-shadow:0 0 14px rgba(223,125,68,0.55), inset 0 0 8px rgba(223,125,68,0.18)',
                    'pointer-events:none',
                    'z-index:2147483646',
                    'display:none',
                    'will-change:transform,opacity',
                    'transition:opacity 0.1s ease',
                ].join(';'));
                document.documentElement.appendChild(focusEl);
            }
        }
        return true;
    }

    function setHostFocused(on) {
        hostFocused = !!on;
        if (!hostFocused) setActive(false);
    }

    function setActive(on) {
        active = !!on;
        if (!ensureOverlayElements()) return;
        const hide = !active || isPacGameplayActive();
        cursorEl.style.display = hide ? 'none' : 'block';
        if (hide) {
            stickLx = 0; stickLy = 0; stickRx = 0; stickRy = 0;
            smoothVx = 0; smoothVy = 0; smoothSx = 0; smoothSy = 0;
            focusEl.style.display = 'none';
            lastFocusGeom = '';
        } else {
            positionCursor(true);
        }
    }

    function positionCursor(runHitTest = true) {
        if (!ensureOverlayElements()) return;
        if (!active || isPacGameplayActive()) {
            cursorEl.style.display = 'none';
            focusEl.style.display = 'none';
            lastFocusGeom = '';
            return;
        }
        cx = Math.max(4, Math.min(window.innerWidth - 4, cx));
        cy = Math.max(4, Math.min(window.innerHeight - 4, cy));
        cursorEl.style.display = 'block';
        cursorEl.style.transform = `translate3d(${cx.toFixed(2)}px, ${cy.toFixed(2)}px, 0)`;

        if (!runHitTest) return;

        const hit = findInteractiveAt(cx, cy);
        if (hit) {
            cursorEl.style.borderColor = '#df7d44';
            highlightElement(hit);
        } else if (focusedEl && isElementVisible(focusedEl)) {
            const r = focusedEl.getBoundingClientRect();
            const inside = cx >= r.left - 18 && cx <= r.right + 18 && cy >= r.top - 18 && cy <= r.bottom + 18;
            if (inside) {
                cursorEl.style.borderColor = '#df7d44';
                highlightElement(focusedEl);
            } else {
                focusedEl = null;
                cursorEl.style.borderColor = '#52b8ae';
                focusEl.style.display = 'none';
                lastFocusGeom = '';
            }
        } else {
            focusedEl = null;
            cursorEl.style.borderColor = '#52b8ae';
            focusEl.style.display = 'none';
            lastFocusGeom = '';
        }
    }

    function highlightElement(el) {
        if (!ensureOverlayElements() || !el || !isElementVisible(el)) {
            if (focusEl) focusEl.style.display = 'none';
            lastFocusGeom = '';
            return;
        }
        const r = el.getBoundingClientRect();
        const x = Math.max(0, Math.round(r.left - 3));
        const y = Math.max(0, Math.round(r.top - 3));
        const w = Math.round(r.width + 6);
        const h = Math.round(r.height + 6);
        const geom = `${x}:${y}:${w}:${h}`;
        focusEl.style.display = 'block';
        if (geom !== lastFocusGeom) {
            lastFocusGeom = geom;
            focusEl.style.transform = `translate3d(${x}px, ${y}px, 0)`;
            focusEl.style.width = `${w}px`;
            focusEl.style.height = `${h}px`;
        }
    }

    function isElementVisible(el) {
        if (!el || !el.isConnected) return false;
        const style = window.getComputedStyle(el);
        if (style.display === 'none' || style.visibility === 'hidden' || style.pointerEvents === 'none') {
            return false;
        }
        const r = el.getBoundingClientRect();
        return r.width > 1 && r.height > 1 && r.bottom >= -40 && r.top <= window.innerHeight + 40;
    }

    function findInteractiveAt(x, y) {
        const el = document.elementFromPoint(x, y);
        if (!el) return null;
        if (el.id === '__pac_ctrl_cursor' || el.id === '__pac_ctrl_focus') return null;
        const matched = el.closest ? el.closest(INTERACTIVE_SEL) : null;
        if (matched && isElementVisible(matched)) return matched;
        return null;
    }

    function isRangeInput(el) {
        return !!(el && el.tagName && el.tagName.toLowerCase() === 'input' && (el.type || '').toLowerCase() === 'range');
    }

    function stepRangeInput(el, deltaDir) {
        const min = parseFloat(el.min || '0');
        const max = parseFloat(el.max || '100');
        const rawStep = parseFloat(el.step || '1') || 1;
        const step = Math.max(rawStep, (max - min) >= 20 ? 5 : rawStep);
        const cur = parseFloat(el.value || String(min));
        const next = Math.max(min, Math.min(max, cur + deltaDir * step));
        el.value = String(next);
        el.dispatchEvent(new Event('input', { bubbles: true }));
        el.dispatchEvent(new Event('change', { bubbles: true }));
        const br = el.getBoundingClientRect();
        const frac = (max > min) ? (next - min) / (max - min) : 0.5;
        cx = br.left + br.width * Math.max(0.05, Math.min(0.95, frac));
        cy = br.top + br.height * 0.5;
        positionCursor(false);
        highlightElement(el);
    }

    function isTextEditable(el) {
        if (!el) return false;
        if (el.isContentEditable) return true;
        const tag = (el.tagName || '').toLowerCase();
        if (tag === 'textarea') return !el.readOnly && !el.disabled;
        if (tag === 'input') {
            const tp = (el.type || 'text').toLowerCase();
            return !NON_TEXT_INPUT_TYPES.has(tp) && !el.readOnly && !el.disabled;
        }
        return false;
    }

    function getScrollContainer(startEl) {
        let cur = startEl || document.elementFromPoint(cx, cy);
        while (cur && cur !== document.body && cur !== document.documentElement) {
            const st = window.getComputedStyle(cur);
            const oy = st.overflowY;
            const ox = st.overflowX;
            if ((oy === 'auto' || oy === 'scroll') && cur.scrollHeight > cur.clientHeight + 2) {
                return cur;
            }
            if ((ox === 'auto' || ox === 'scroll') && cur.scrollWidth > cur.clientWidth + 2) {
                return cur;
            }
            cur = cur.parentElement;
        }
        return window;
    }

    function scrollTarget(dx, dy) {
        const sc = getScrollContainer(document.elementFromPoint(cx, cy));
        if (sc === window) {
            window.scrollBy({ left: dx, top: dy, behavior: 'auto' });
        } else {
            sc.scrollLeft += dx;
            sc.scrollTop += dy;
        }
    }

    function isPacGameplayActive() {
        if (!document.body.classList.contains('game-active')) return false;
        // Game-aware canvas: Pac-Man uses #pacman-canvas, Space Invaders uses
        // #invaders-canvas, Chess uses #chess-canvas. All share
        // #pacman-overlay / #pac-modal-backdrop.
        const game = getActiveArcadeGame();
        const canvas = document.getElementById(
            game === 'invaders' ? 'invaders-canvas' : game === 'chess' ? 'chess-canvas' : 'pacman-canvas'
        );
        if (!canvas) return false;
        const overlay = document.getElementById('pacman-overlay');
        const modal = document.getElementById('pac-modal-backdrop');
        const mixer = document.querySelector('.pac-mixer-pop.visible');
        const overlayOpen = overlay && !overlay.classList.contains('hidden');
        const modalOpen = modal && modal.classList.contains('open');
        const mixerOpen = Boolean(mixer);
        return !overlayOpen && !modalOpen && !mixerOpen;
    }

    function isPacPausedOverlayOpen() {
        if (!document.body.classList.contains('game-active')) return false;
        const overlay = document.getElementById('pacman-overlay');
        const modal = document.getElementById('pac-modal-backdrop');
        const mixer = document.querySelector('.pac-mixer-pop.visible');
        const overlayOpen = Boolean(overlay && !overlay.classList.contains('hidden'));
        const modalOpen = Boolean(modal && modal.classList.contains('open'));
        const mixerOpen = Boolean(mixer);
        return overlayOpen && !modalOpen && !mixerOpen;
    }

    const ARCADE_GAMES = ['pacman', 'invaders', 'chess'];

    function getActiveArcadeGame() {
        const g = window.__PACBROWSE_ACTIVE_GAME;
        return g === 'invaders' || g === 'chess' ? g : 'pacman';
    }

    function getActiveArcadeApi() {
        const game = getActiveArcadeGame();
        return game === 'invaders' ? window.__pacbrowseInvadersApi
            : game === 'chess' ? window.__pacbrowseChessApi
            : window.__pacbrowsePacApi;
    }

    function isOnHubLanding() {
        return !!(document.body
            && document.body.classList.contains('has-landing')
            && !document.body.classList.contains('game-active')
            && !document.body.classList.contains('arcade-only'));
    }

    function isPacGameOverActive() {
        if (!document.body.classList.contains('game-active')) return false;
        const api = getActiveArcadeApi();
        if (api && typeof api.getStateSnapshot === 'function') {
            try {
                if (api.getStateSnapshot().state === 'gameover') return true;
            } catch (_) {}
        }
        const overlay = document.getElementById('pacman-overlay');
        const modal = document.getElementById('pac-modal-backdrop');
        const mixer = document.querySelector('.pac-mixer-pop.visible');
        const overlayOpen = Boolean(overlay && !overlay.classList.contains('hidden'));
        if (overlayOpen && !(modal && modal.classList.contains('open')) && !mixer) {
            const title = (document.getElementById('pacman-overlay-title')?.textContent || '').trim().toUpperCase();
            const btn = (document.getElementById('pacman-start-btn')?.textContent || '').trim().toUpperCase();
            if (title.includes('GAME OVER') || title.startsWith('FINISH!') || title.startsWith('CLEAR!') || btn.includes('PLAY AGAIN')) {
                return true;
            }
        }
        return false;
    }

    function restartActiveGame() {
        const api = getActiveArcadeApi();
        if (api && typeof api.startNewGame === 'function') api.startNewGame();
        else document.getElementById('pacman-start-btn')?.click();
        setTimeout(() => positionCursor(true), 0);
    }

    function exitActiveGame() {
        const api = getActiveArcadeApi();
        if (api && typeof api.exitToLanding === 'function') api.exitToLanding();
        else document.getElementById('pac-btn-exit')?.click();
        setTimeout(() => positionCursor(true), 0);
    }

    function cycleArcadeGame(delta) {
        if (typeof window.__setArcadeGame !== 'function') return false;
        const cur = getActiveArcadeGame();
        const idx = ARCADE_GAMES.indexOf(cur);
        const next = ARCADE_GAMES[((idx < 0 ? 0 : idx) + delta + ARCADE_GAMES.length) % ARCADE_GAMES.length];
        window.__setArcadeGame(next);
        setTimeout(() => positionCursor(true), 0);
        return true;
    }

    function toggleArcadePause() {
        const game = getActiveArcadeGame();
        if (game === 'invaders' && window.__pacbrowseInvadersApi && typeof window.__pacbrowseInvadersApi.togglePause === 'function') {
            window.__pacbrowseInvadersApi.togglePause();
        } else if (game === 'chess' && window.__pacbrowseChessApi && typeof window.__pacbrowseChessApi.togglePause === 'function') {
            window.__pacbrowseChessApi.togglePause();
        } else if (game === 'pacman' && window.__pacbrowsePacApi && typeof window.__pacbrowsePacApi.togglePause === 'function') {
            window.__pacbrowsePacApi.togglePause();
        } else {
            document.getElementById('pac-btn-pause')?.click();
        }
        setTimeout(() => positionCursor(true), 0);
    }

    function sendGameKey(key, pressed = true) {
        if (!key) return;
        const type = pressed ? 'keydown' : 'keyup';
        const code = key === ' ' ? 'Space' : key;
        try {
            window.dispatchEvent(new KeyboardEvent(type, { key, code, bubbles: true, cancelable: true }));
        } catch (_) {}
    }

    function dirToArrowKey(dir) {
        return ({
            up: 'ArrowUp',
            down: 'ArrowDown',
            left: 'ArrowLeft',
            right: 'ArrowRight',
        })[dir] || '';
    }

    function spatialMove(dir) {
        const dirVec = {
            up: [0, -1],
            down: [0, 1],
            left: [-1, 0],
            right: [1, 0],
        }[dir];
        if (!dirVec) return;

        const [vx, vy] = dirVec;
        const modal = document.getElementById('pac-modal-backdrop');
        const mixerPop = document.querySelector('.pac-mixer-pop.visible');
        const scope = (modal && modal.classList.contains('open'))
            ? modal
            : mixerPop
                ? mixerPop
                : document;

        const current = focusedEl && scope.contains(focusedEl) && isElementVisible(focusedEl)
            ? focusedEl
            : findInteractiveAt(cx, cy);

        const all = Array.from(scope.querySelectorAll(INTERACTIVE_SEL))
            .filter(el => el !== current && isElementVisible(el));

        if (!current) {
            if (all.length > 0) {
                let first = all[0];
                let firstScore = Infinity;
                for (const el of all) {
                    const r = el.getBoundingClientRect();
                    const score = r.top * 2 + r.left;
                    if (score < firstScore) {
                        firstScore = score;
                        first = el;
                    }
                }
                focusedEl = first;
                try { first.scrollIntoView({ block: 'nearest', inline: 'nearest' }); } catch (_) {}
                const br = first.getBoundingClientRect();
                cx = br.left + br.width * 0.5;
                cy = br.top + br.height * 0.5;
                positionCursor();
                return;
            }
            if (dir === 'up') {
                const sc = getScrollContainer(document.elementFromPoint(cx, cy));
                const atTop = sc === window ? (window.scrollY || window.pageYOffset || 0) <= 2 : sc.scrollTop <= 2;
                if (atTop) {
                    setActive(false);
                    postHost({
                        type: document.body.classList.contains('arcade-only')
                            ? 'focus_arcade_work_btn'
                            : 'focus_chrome_bar',
                    });
                    return;
                }
            }
            scrollTarget(vx * 180, vy * 180);
            positionCursor();
            return;
        }

        const originR = current.getBoundingClientRect();
        const originX = originR.left + originR.width * 0.5;
        const originY = originR.top + originR.height * 0.5;

        let best = null;
        let bestScore = Infinity;

        for (const el of all) {
            const r = el.getBoundingClientRect();
            const ex = r.left + r.width * 0.5;
            const ey = r.top + r.height * 0.5;
            const dx = ex - originX;
            const dy = ey - originY;
            const forward = dx * vx + dy * vy;
            if (forward <= 6) continue;
            const perp = Math.abs(dx * vy - dy * vx);
            if (perp > forward * 1.9 + 96) continue;
            const score = forward + perp * 2.1;
            if (score < bestScore) {
                bestScore = score;
                best = el;
            }
        }

        if (!best) {
            if (dir === 'up') {
                const sc = getScrollContainer(current);
                const atTop = sc === window ? (window.scrollY || window.pageYOffset || 0) <= 2 : sc.scrollTop <= 2;
                if (atTop) {
                    setActive(false);
                    postHost({
                        type: document.body.classList.contains('arcade-only')
                            ? 'focus_arcade_work_btn'
                            : 'focus_chrome_bar',
                    });
                    return;
                }
            }
            scrollTarget(vx * 180, vy * 180);
            positionCursor();
            return;
        }

        focusedEl = best;
        try { best.scrollIntoView({ block: 'nearest', inline: 'nearest' }); } catch (_) {}
        const br = best.getBoundingClientRect();
        cx = br.left + br.width * 0.5;
        cy = br.top + br.height * 0.5;
        positionCursor();
    }

    function activateCurrentElement() {
        const modal = document.getElementById('pac-modal-backdrop');
        const el = (focusedEl && isElementVisible(focusedEl))
            ? focusedEl
            : (findInteractiveAt(cx, cy) || document.elementFromPoint(cx, cy));
        if (!el) return;

        if (isTextEditable(el)) {
            activeInputEl = el;
            try { el.focus(); } catch (_) {}
            const value = el.isContentEditable ? (el.innerText || '') : (el.value || '');
            const placeholder = el.getAttribute('placeholder') || el.getAttribute('aria-label') || el.getAttribute('name') || '';
            const inputType = (el.getAttribute('type') || (el.tagName.toLowerCase() === 'textarea' ? 'textarea' : 'text')).toLowerCase();
            postHost({
                type: 'controller_open_osk',
                source: 'page',
                value,
                placeholder,
                input_type: inputType,
            });
            return;
        }

        if (el.tagName && el.tagName.toLowerCase() === 'select') {
            el.focus();
            const nextIdx = (el.selectedIndex + 1) % Math.max(1, el.options.length);
            el.selectedIndex = nextIdx;
            el.dispatchEvent(new Event('change', { bubbles: true }));
            return;
        }

        if (isRangeInput(el)) {
            const min = parseFloat(el.min || '0');
            const max = parseFloat(el.max || '100');
            const cur = parseFloat(el.value || String(min));
            const jump = Math.max(1, Math.round((max - min) / 4));
            const next = cur >= max ? min : Math.min(max, cur + jump);
            el.value = String(next);
            el.dispatchEvent(new Event('input', { bubbles: true }));
            el.dispatchEvent(new Event('change', { bubbles: true }));
            highlightElement(el);
            return;
        }

        try { el.focus(); } catch (_) {}
        try {
            el.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, clientX: cx, clientY: cy }));
            el.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, clientX: cx, clientY: cy }));
        } catch (_) {}
        el.click();

        setTimeout(() => {
            const openPop = document.querySelector('.pac-mixer-pop.visible');
            if (openPop) {
                const firstSlider = openPop.querySelector('input[type="range"]');
                if (firstSlider && isElementVisible(firstSlider)) {
                    focusedEl = firstSlider;
                    const br = firstSlider.getBoundingClientRect();
                    cx = br.left + br.width * 0.5;
                    cy = br.top + br.height * 0.5;
                }
            }
            positionCursor(true);
        }, 0);
    }

    function dismissLocalModalsOrGoBack() {
        const mixer = document.querySelector('.pac-mixer-pop.visible');
        if (mixer) {
            mixer.classList.remove('visible');
            return;
        }
        const modal = document.getElementById('pac-modal-backdrop');
        if (modal && modal.classList.contains('open')) {
            modal.classList.remove('open');
            return;
        }
        const selOpen = document.querySelector('.pb-select-wrap.open');
        if (selOpen) {
            selOpen.classList.remove('open');
            return;
        }
        const sugg = document.getElementById('nt-suggestions');
        if (sugg && sugg.classList.contains('visible')) {
            sugg.classList.remove('visible');
            return;
        }
        postHost({ type: 'nav_back' });
    }

    function applyOskValue(value, submit) {
        const el = activeInputEl || document.activeElement;
        if (!el || !isTextEditable(el)) return;
        const str = String(value ?? '');
        try { el.focus(); } catch (_) {}

        if (el.isContentEditable) {
            el.textContent = str;
        } else {
            const tag = el.tagName ? el.tagName.toLowerCase() : '';
            const proto = tag === 'textarea'
                ? window.HTMLTextAreaElement.prototype
                : window.HTMLInputElement.prototype;
            const setter = Object.getOwnPropertyDescriptor(proto, 'value')?.set;
            if (setter) setter.call(el, str);
            else el.value = str;
        }

        try {
            el.dispatchEvent(new Event('input', { bubbles: true }));
            el.dispatchEvent(new Event('change', { bubbles: true }));
        } catch (_) {}

        if (submit) {
            try {
                el.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', keyCode: 13, which: 13, bubbles: true, cancelable: true }));
                el.dispatchEvent(new KeyboardEvent('keyup', { key: 'Enter', code: 'Enter', keyCode: 13, which: 13, bubbles: true }));
            } catch (_) {}
            const form = el.form || (el.closest && el.closest('form'));
            if (form) {
                if (typeof form.requestSubmit === 'function') form.requestSubmit();
                else form.submit();
            }
        }
    }

    function handleButton(button, pressed, repeat) {
        if (!hostFocused || nativeControllerActive) return;
        lastNativeInputAt = Date.now();
        setActive(true);

        if (isPacGameOverActive()) {
            const game = getActiveArcadeGame();
            if (!pressed) {
                if (game === 'invaders' && button === 'a') sendGameKey(' ', false);
                else if (game === 'invaders' && button === 'b') sendGameKey('e', false);
                return;
            }
            if (repeat) return;
            if (button === 'a' || button === 'start') {
                restartActiveGame();
                return;
            }
            if (button === 'b') {
                exitActiveGame();
                return;
            }
            const overlay = document.getElementById('pacman-overlay');
            if (!overlay || overlay.classList.contains('hidden')) return;
        }

        if (isPacGameplayActive()) {
            const game = getActiveArcadeGame();
            if (button === 'dpad_up' || button === 'dpad_down' || button === 'dpad_left' || button === 'dpad_right') {
                const arrow = dirToArrowKey(button.replace('dpad_', ''));
                sendGameKey(arrow, !!pressed);
                return;
            }
            if (game === 'invaders') {
                if (button === 'a') {
                    if (!repeat || !pressed) sendGameKey(' ', !!pressed);
                    return;
                }
                if (button === 'b') {
                    if (!repeat || !pressed) sendGameKey('e', !!pressed);
                    return;
                }
                if (!pressed || repeat) return;
                if (button === 'start') { toggleArcadePause(); return; }
                if (button === 'y') {
                    if (window.__cyclePacTurbo) window.__cyclePacTurbo();
                    else document.getElementById('pac-btn-turbo')?.click();
                    return;
                }
                if (button === 'x') {
                    if (window.__cyclePacCrt) window.__cyclePacCrt();
                    else document.getElementById('pac-btn-crt')?.click();
                    return;
                }
                if (button === 'select') {
                    window.__togglePacMute?.();
                    return;
                }
                return;
            }
            if (game === 'chess') {
                // A = select / move, B = back, Start = pause menu,
                // Y = hint, X = undo, Select = jump between board and panel.
                if (!pressed || repeat) return;
                if (button === 'a') { sendGameKey('Enter'); return; }
                if (button === 'b') { sendGameKey('Escape'); return; }
                if (button === 'start') { toggleArcadePause(); return; }
                if (button === 'y') { sendGameKey('h'); return; }
                if (button === 'x') { sendGameKey('u'); return; }
                if (button === 'select') { sendGameKey('Tab'); return; }
                return;
            }
            if (!pressed || repeat) return;
            if (button === 'start') {
                toggleArcadePause();
                return;
            }
            if (button === 'a') {
                const pacApi = window.__pacbrowsePacApi;
                const isClassic = pacApi && typeof pacApi.isClassicMode === 'function' && pacApi.isClassicMode();
                if (!isClassic && pacApi && typeof pacApi.triggerBomb === 'function') {
                    const snap = typeof pacApi.getStateSnapshot === 'function' ? pacApi.getStateSnapshot() : null;
                    const bombs = snap ? Number(snap.bombs) || 0 : 0;
                    if (bombs > 0) pacApi.triggerBomb();
                }
                return;
            }
            if (button === 'b') {
                toggleArcadePause();
                return;
            }
            if (button === 'y') {
                if (window.__cyclePacTurbo) window.__cyclePacTurbo();
                else document.getElementById('pac-btn-turbo')?.click();
                return;
            }
            if (button === 'x') {
                if (window.__cyclePacCrt) window.__cyclePacCrt();
                else document.getElementById('pac-btn-crt')?.click();
                return;
            }
            if (button === 'select') {
                window.__togglePacMute?.();
                return;
            }
            return;
        }

        if (!pressed) return;

        if (button === 'dpad_left' || button === 'dpad_right') {
            if (isRangeInput(focusedEl) && isElementVisible(focusedEl)) {
                stepRangeInput(focusedEl, button === 'dpad_right' ? 1 : -1);
                return;
            }
        }
        if (button === 'dpad_up' || button === 'dpad_down' || button === 'dpad_left' || button === 'dpad_right') {
            spatialMove(button.replace('dpad_', ''));
            return;
        }
        if (repeat) return;

        if (button === 'a' || button === 'l3') {
            activateCurrentElement();
        } else if (button === 'b') {
            if (isPacPausedOverlayOpen()) {
                toggleArcadePause();
            } else {
                dismissLocalModalsOrGoBack();
            }
        } else if (button === 'x') {
            postHost({ type: 'controller_open_osk', source: 'omnibox', value: '', placeholder: 'Search Google or enter URL...', input_type: 'url' });
        } else if (button === 'start') {
            if (isPacPausedOverlayOpen()) {
                toggleArcadePause();
            } else {
                postHost({ type: 'controller_command_menu' });
            }
        } else if (button === 'y') {
            postHost({ type: 'controller_command_menu' });
        } else if (button === 'lb') {
            if ((isOnHubLanding() || isPacPausedOverlayOpen()) && cycleArcadeGame(-1)) return;
            postHost({ type: 'prev_tab' });
        } else if (button === 'rb') {
            if ((isOnHubLanding() || isPacPausedOverlayOpen()) && cycleArcadeGame(1)) return;
            postHost({ type: 'next_tab' });
        } else if (button === 'lt') {
            postHost({ type: 'nav_back' });
        } else if (button === 'rt') {
            postHost({ type: 'nav_forward' });
        } else if (button === 'select') {
            postHost({ type: 'toggle_work_mode' });
        } else if (button === 'bookmark') {
            postHost({ type: 'toggle_bookmark' });
        } else if (button === 'page_up') {
            scrollTarget(0, -Math.round(window.innerHeight * 0.72));
            positionCursor(true);
        } else if (button === 'page_down') {
            scrollTarget(0, Math.round(window.innerHeight * 0.72));
            positionCursor(true);
        }
    }

    function motionStep(now) {
        motionRafId = 0;
        if (!active || isPacGameplayActive()) {
            smoothVx = 0; smoothVy = 0; smoothSx = 0; smoothSy = 0;
            return;
        }
        if (!lastMotionTs) lastMotionTs = now;
        const dt = Math.min(48, Math.max(1, now - lastMotionTs));
        lastMotionTs = now;

        if (now - stickUpdatedAt > 200) {
            stickLx = 0; stickLy = 0; stickRx = 0; stickRy = 0;
        }

        const lMag = Math.hypot(stickLx, stickLy);
        let targetVx = 0, targetVy = 0;
        if (lMag > 0.005) {
            const curve = Math.pow(Math.min(1, lMag), 1.55);
            const maxCursorPxPerSec = 760;
            targetVx = (stickLx / lMag) * curve * maxCursorPxPerSec;
            targetVy = (stickLy / lMag) * curve * maxCursorPxPerSec;
        }

        const rMag = Math.hypot(stickRx, stickRy);
        let targetSx = 0, targetSy = 0;
        if (rMag > 0.005) {
            const sCurve = Math.pow(Math.min(1, rMag), 1.35);
            targetSx = (stickRx / rMag) * sCurve * 1100;
            targetSy = (stickRy / rMag) * sCurve * 1350;
        }

        const alpha = 1 - Math.exp(-dt * 0.032);
        smoothVx += (targetVx - smoothVx) * alpha;
        smoothVy += (targetVy - smoothVy) * alpha;
        smoothSx += (targetSx - smoothSx) * alpha;
        smoothSy += (targetSy - smoothSy) * alpha;

        if (Math.abs(smoothVx) < 1.5 && targetVx === 0) smoothVx = 0;
        if (Math.abs(smoothVy) < 1.5 && targetVy === 0) smoothVy = 0;
        if (Math.abs(smoothSx) < 2 && targetSx === 0) smoothSx = 0;
        if (Math.abs(smoothSy) < 2 && targetSy === 0) smoothSy = 0;

        const dtSec = dt / 1000;
        let movedCursor = false;
        if (smoothVx !== 0 || smoothVy !== 0) {
            cx += smoothVx * dtSec;
            cy += smoothVy * dtSec;
            movedCursor = true;
            if (cy < 28 && stickLy < -0.35) scrollRemY += stickLy * 760 * dtSec;
            else if (cy > window.innerHeight - 28 && stickLy > 0.35) scrollRemY += stickLy * 760 * dtSec;
        }

        if (smoothSx !== 0 || smoothSy !== 0) {
            scrollRemX += smoothSx * dtSec;
            scrollRemY += smoothSy * dtSec;
        }
        const sdx = scrollRemX >= 0 ? Math.floor(scrollRemX) : Math.ceil(scrollRemX);
        const sdy = scrollRemY >= 0 ? Math.floor(scrollRemY) : Math.ceil(scrollRemY);
        if (sdx !== 0 || sdy !== 0) {
            scrollRemX -= sdx;
            scrollRemY -= sdy;
            scrollTarget(sdx, sdy);
            movedCursor = true;
        }

        const settling = targetVx === 0 && targetVy === 0 && smoothVx === 0 && smoothVy === 0;
        if (movedCursor) {
            const doHit = settling || (now - lastHitTestTs >= 42);
            if (doHit) lastHitTestTs = now;
            positionCursor(doHit);
        }

        const keepRunning =
            smoothVx !== 0 || smoothVy !== 0 ||
            smoothSx !== 0 || smoothSy !== 0 ||
            targetVx !== 0 || targetVy !== 0 ||
            targetSx !== 0 || targetSy !== 0;
        if (keepRunning) {
            motionRafId = requestAnimationFrame(motionStep);
        } else {
            lastMotionTs = 0;
            scrollRemX = 0;
            scrollRemY = 0;
            positionCursor(true);
        }
    }

    function startMotionLoop() {
        if (!motionRafId) {
            lastMotionTs = performance.now();
            motionRafId = requestAnimationFrame(motionStep);
        }
    }

    function handleAnalog(lx, ly, rx, ry) {
        if (!hostFocused || nativeControllerActive) return;
        lastNativeInputAt = Date.now();
        setActive(true);

        if (isPacGameplayActive()) {
            stickLx = 0; stickLy = 0; stickRx = 0; stickRy = 0;
            smoothVx = 0; smoothVy = 0; smoothSx = 0; smoothSy = 0;
            const absX = Math.abs(lx);
            const absY = Math.abs(ly);
            if (absX > 0.38 || absY > 0.38) {
                const dir = absX >= absY ? (lx > 0 ? 'right' : 'left') : (ly > 0 ? 'down' : 'up');
                if (dir !== lastGameDir) {
                    if (lastGameDir) sendGameKey(dirToArrowKey(lastGameDir), false);
                    lastGameDir = dir;
                    sendGameKey(dirToArrowKey(dir), true);
                }
            } else if (lastGameDir) {
                sendGameKey(dirToArrowKey(lastGameDir), false);
                lastGameDir = null;
            }
            return;
        }

        stickLx = lx || 0;
        stickLy = ly || 0;
        stickRx = rx || 0;
        stickRy = ry || 0;
        stickUpdatedAt = performance.now();
        startMotionLoop();
    }

    window.addEventListener('mousemove', (e) => {
        if (!active) return;
        if (Math.abs(e.clientX - lastMouseX) > 8 || Math.abs(e.clientY - lastMouseY) > 8) {
            lastMouseX = e.clientX;
            lastMouseY = e.clientY;
            setActive(false);
        }
    }, { passive: true });

    window.addEventListener('touchstart', () => {
        if (active) setActive(false);
    }, { passive: true });

    function focusFromChrome() {
        if (!hostFocused || nativeControllerActive) return;
        setActive(true);
        if (isPacGameplayActive()) return;
        const all = Array.from(document.querySelectorAll(INTERACTIVE_SEL))
            .filter(el => isElementVisible(el));
        if (all.length > 0) {
            let first = all[0];
            let firstScore = Infinity;
            for (const el of all) {
                const r = el.getBoundingClientRect();
                const score = r.top * 2 + r.left;
                if (score < firstScore) {
                    firstScore = score;
                    first = el;
                }
            }
            focusedEl = first;
            const br = first.getBoundingClientRect();
            cx = br.left + br.width * 0.5;
            cy = br.top + br.height * 0.5;
        }
        positionCursor(true);
    }

    window.__pacCtrl = {
        handleButton,
        handleAnalog,
        applyOskValue,
        setActive,
        setHostFocused,
        focusFromChrome,
        isGameplayActive: isPacGameplayActive,
        isNativeControllerActive: () => nativeControllerActive,
    };

    // Fallback Web Gamepad poller (only activates if host isn't feeding native controller events)
    if (origGetGamepads) {
        const prevBtn = [];
        let webTickLast = performance.now();
        let webPollTimer = null;
        const btnMap = {
            0: 'a', 1: 'b', 2: 'x', 3: 'y',
            4: 'lb', 5: 'rb', 6: 'lt', 7: 'rt',
            8: 'select', 9: 'start', 10: 'l3', 11: 'r3',
            12: 'dpad_up', 13: 'dpad_down', 14: 'dpad_left', 15: 'dpad_right',
        };
        const webDeadzone = (v) => Math.abs(v) < 0.2 ? 0 : (v > 0 ? (v - 0.2) / 0.8 : (v + 0.2) / 0.8);
        const stepWeb = () => {
            if (nativeControllerActive) { webPollTimer = 0; return; }
            if (hostFocused && Date.now() - lastNativeInputAt > 1200 && document.hasFocus()) {
                const pads = origGetGamepads();
                let pad = null;
                for (let i = 0; i < pads.length; i++) {
                    if (pads[i] && pads[i].connected) { pad = pads[i]; break; }
                }
                if (pad) {
                    const now = performance.now();
                    const dt = Math.min(80, Math.max(8, now - webTickLast));
                    webTickLast = now;
                    for (const idxStr of Object.keys(btnMap)) {
                        const idx = Number(idxStr);
                        const pr = !!(pad.buttons[idx] && pad.buttons[idx].pressed);
                        if (pr !== !!prevBtn[idx]) {
                            prevBtn[idx] = pr;
                            handleButton(btnMap[idx], pr, false);
                        }
                    }
                    const lx = webDeadzone(pad.axes[0] || 0);
                    const ly = webDeadzone(pad.axes[1] || 0);
                    const rx = webDeadzone(pad.axes[2] || 0);
                    const ry = webDeadzone(pad.axes[3] || 0);
                    if (lx || ly || rx || ry) handleAnalog(lx, ly, rx, ry, dt);
                }
            }
            webPollTimer = requestAnimationFrame(stepWeb);
        };
        if (origAddEventListener) {
            origAddEventListener.call(window, 'gamepadconnected', () => {
                if (!nativeControllerActive && !webPollTimer) {
                    webPollTimer = requestAnimationFrame(stepWeb);
                }
            });
        }
    }
})();
