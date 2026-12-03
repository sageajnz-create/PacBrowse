(() => {
    if (window.__pacCtrlLoaded) return;
    window.__pacCtrlLoaded = true;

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
                    'border:2.5px solid #38bdf8',
                    'background:radial-gradient(circle, rgba(255,215,0,0.92) 0 3px, rgba(56,189,248,0.18) 4px, transparent 100%)',
                    'box-shadow:0 0 12px rgba(56,189,248,0.85), 0 0 4px rgba(0,0,0,0.9)',
                    'pointer-events:none',
                    'z-index:2147483647',
                    'display:none',
                    'transition:transform 0.08s ease, border-color 0.1s ease',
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
                    'border:2px solid #ffd700',
                    'box-shadow:0 0 14px rgba(255,215,0,0.55), inset 0 0 8px rgba(255,215,0,0.18)',
                    'pointer-events:none',
                    'z-index:2147483646',
                    'display:none',
                    'transition:all 0.09s ease',
                ].join(';'));
                document.documentElement.appendChild(focusEl);
            }
        }
        return true;
    }

    function setActive(on) {
        active = !!on;
        if (!ensureOverlayElements()) return;
        const hide = !active || isPacGameplayActive();
        cursorEl.style.display = hide ? 'none' : 'block';
        if (hide) {
            focusEl.style.display = 'none';
        } else {
            positionCursor();
        }
    }

    function positionCursor() {
        if (!ensureOverlayElements()) return;
        if (!active || isPacGameplayActive()) {
            cursorEl.style.display = 'none';
            focusEl.style.display = 'none';
            return;
        }
        cx = Math.max(4, Math.min(window.innerWidth - 4, cx));
        cy = Math.max(4, Math.min(window.innerHeight - 4, cy));
        cursorEl.style.display = 'block';
        cursorEl.style.transform = `translate3d(${Math.round(cx)}px, ${Math.round(cy)}px, 0)`;

        const hit = findInteractiveAt(cx, cy);
        if (hit) {
            cursorEl.style.borderColor = '#ffd700';
            highlightElement(hit);
        } else if (focusedEl && isElementVisible(focusedEl)) {
            const r = focusedEl.getBoundingClientRect();
            const inside = cx >= r.left - 18 && cx <= r.right + 18 && cy >= r.top - 18 && cy <= r.bottom + 18;
            if (inside) {
                cursorEl.style.borderColor = '#ffd700';
                highlightElement(focusedEl);
            } else {
                focusedEl = null;
                cursorEl.style.borderColor = '#38bdf8';
                focusEl.style.display = 'none';
            }
        } else {
            focusedEl = null;
            cursorEl.style.borderColor = '#38bdf8';
            focusEl.style.display = 'none';
        }
    }

    function highlightElement(el) {
        if (!ensureOverlayElements() || !el || !isElementVisible(el)) {
            if (focusEl) focusEl.style.display = 'none';
            return;
        }
        const r = el.getBoundingClientRect();
        focusEl.style.display = 'block';
        focusEl.style.left = `${Math.max(0, Math.round(r.left - 3))}px`;
        focusEl.style.top = `${Math.max(0, Math.round(r.top - 3))}px`;
        focusEl.style.width = `${Math.round(r.width + 6)}px`;
        focusEl.style.height = `${Math.round(r.height + 6)}px`;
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
        const canvas = document.getElementById('pacman-canvas');
        if (!canvas) return false;
        if (!document.body.classList.contains('game-active')) return false;
        const overlay = document.getElementById('pacman-overlay');
        const modal = document.getElementById('pac-modal-backdrop');
        const mixer = document.querySelector('.pac-mixer-pop.visible');
        const overlayOpen = overlay && !overlay.classList.contains('hidden');
        const modalOpen = modal && modal.classList.contains('open');
        const mixerOpen = Boolean(mixer);
        return !overlayOpen && !modalOpen && !mixerOpen;
    }

    function sendPacArrow(dir) {
        const keyMap = {
            up: 'ArrowUp',
            down: 'ArrowDown',
            left: 'ArrowLeft',
            right: 'ArrowRight',
        };
        const key = keyMap[dir];
        if (!key) return;
        const target = document.getElementById('pacman-stage') || window;
        try {
            window.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
            if (target !== window) {
                target.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
            }
        } catch (_) {}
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
        const overlay = document.getElementById('pacman-overlay');
        const scope = (modal && modal.classList.contains('open'))
            ? modal
            : (overlay && !overlay.classList.contains('hidden'))
                ? overlay
                : document;

        const current = focusedEl && scope.contains(focusedEl) && isElementVisible(focusedEl)
            ? focusedEl
            : findInteractiveAt(cx, cy);

        const originX = current ? (current.getBoundingClientRect().left + current.getBoundingClientRect().width * 0.5) : cx;
        const originY = current ? (current.getBoundingClientRect().top + current.getBoundingClientRect().height * 0.5) : cy;

        const all = Array.from(scope.querySelectorAll(INTERACTIVE_SEL))
            .filter(el => el !== current && isElementVisible(el));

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
            if (perp > forward * 1.9 + 64) continue;
            const score = forward + perp * 2.1;
            if (score < bestScore) {
                bestScore = score;
                best = el;
            }
        }

        if (!best) {
            scrollTarget(vx * 140, vy * 140);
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

        if (el.tagName && el.tagName.toLowerCase() === 'input' && (el.type || '').toLowerCase() === 'range') {
            const r = el.getBoundingClientRect();
            const min = parseFloat(el.min || '0');
            const max = parseFloat(el.max || '100');
            const step = parseFloat(el.step || '1') || 1;
            const frac = Math.max(0, Math.min(1, (cx - r.left) / Math.max(1, r.width)));
            const snapped = Math.round((min + frac * (max - min)) / step) * step;
            el.value = String(Math.max(min, Math.min(max, snapped)));
            el.dispatchEvent(new Event('input', { bubbles: true }));
            el.dispatchEvent(new Event('change', { bubbles: true }));
            return;
        }

        try { el.focus(); } catch (_) {}
        try {
            el.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, clientX: cx, clientY: cy }));
            el.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, clientX: cx, clientY: cy }));
        } catch (_) {}
        el.click();

        if (modal && modal.classList.contains('open')) {
            setTimeout(positionCursor, 20);
        }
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
        lastNativeInputAt = Date.now();
        setActive(true);
        if (!pressed) return;

        if (isPacGameplayActive()) {
            if (button === 'dpad_up' || button === 'dpad_down' || button === 'dpad_left' || button === 'dpad_right') {
                sendPacArrow(button.replace('dpad_', ''));
                return;
            }
            if (repeat) return;
            if (button === 'a' || button === 'start') {
                document.getElementById('pac-btn-pause')?.click();
                return;
            }
            if (button === 'b') {
                document.getElementById('pac-btn-pause')?.click();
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
                document.getElementById('pac-btn-mute')?.click();
                return;
            }
            return;
        }

        if (button === 'dpad_up' || button === 'dpad_down' || button === 'dpad_left' || button === 'dpad_right') {
            spatialMove(button.replace('dpad_', ''));
            return;
        }
        if (repeat) return;

        if (button === 'a') {
            activateCurrentElement();
        } else if (button === 'b') {
            dismissLocalModalsOrGoBack();
        } else if (button === 'x') {
            postHost({ type: 'controller_open_osk', source: 'omnibox', value: '', placeholder: 'Search Google or enter URL...', input_type: 'url' });
        } else if (button === 'y' || button === 'start') {
            postHost({ type: 'controller_command_menu' });
        } else if (button === 'lb') {
            postHost({ type: 'prev_tab' });
        } else if (button === 'rb') {
            postHost({ type: 'next_tab' });
        } else if (button === 'lt') {
            postHost({ type: 'nav_back' });
        } else if (button === 'rt') {
            postHost({ type: 'nav_forward' });
        } else if (button === 'select') {
            postHost({ type: 'toggle_work_mode' });
        }
    }

    function handleAnalog(lx, ly, rx, ry, dtMs) {
        lastNativeInputAt = Date.now();
        setActive(true);
        const step = Math.max(0.4, Math.min(2.4, (dtMs || 16) / 16.6));

        if (isPacGameplayActive()) {
            const absX = Math.abs(lx);
            const absY = Math.abs(ly);
            if (absX > 0.4 || absY > 0.4) {
                const dir = absX >= absY ? (lx > 0 ? 'right' : 'left') : (ly > 0 ? 'down' : 'up');
                if (dir !== lastGameDir) {
                    lastGameDir = dir;
                    sendPacArrow(dir);
                }
            } else {
                lastGameDir = null;
            }
            return;
        }

        if (Math.abs(lx) > 0.01 || Math.abs(ly) > 0.01) {
            const speed = 13.5 * step;
            cx += lx * Math.abs(lx) * speed + lx * 3.5 * step;
            cy += ly * Math.abs(ly) * speed + ly * 3.5 * step;

            if (cy < 28 && ly < -0.35) scrollTarget(0, ly * 12 * step);
            else if (cy > window.innerHeight - 28 && ly > 0.35) scrollTarget(0, ly * 12 * step);

            positionCursor();
        }

        if (Math.abs(rx) > 0.02 || Math.abs(ry) > 0.02) {
            scrollTarget(rx * 18 * step, ry * 22 * step);
            positionCursor();
        }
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

    window.__pacCtrl = {
        handleButton,
        handleAnalog,
        applyOskValue,
        setActive,
        isGameplayActive: isPacGameplayActive,
    };

    // Fallback Web Gamepad poller (only activates if host isn't feeding native controller events)
    if (typeof navigator !== 'undefined' && navigator.getGamepads) {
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
            if (Date.now() - lastNativeInputAt > 1200 && document.hasFocus()) {
                const pads = navigator.getGamepads ? navigator.getGamepads() : [];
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
        window.addEventListener('gamepadconnected', () => {
            if (!webPollTimer) webPollTimer = requestAnimationFrame(stepWeb);
        });
    }
})();
