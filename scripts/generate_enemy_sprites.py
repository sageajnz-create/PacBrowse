#!/usr/bin/env python3
"""Procedural placeholder flock for Neon Invaders arcade mode.

Renders the four enemy sprites (Scout / Armored / Dive-bomber / Boss
Dreadnought) as layered, textured raster paintings at 4x supersample,
then trims/pads/downscales them to the shipped WebP sizes under
assets/art/. These are the fallback flock: generated replacements
(e.g. Nano Banana via Google Flow, see docs/neon-invaders-enemy-art.md)
only have to reuse the same file names.

Usage:  python scripts/generate_enemy_sprites.py [--preview DIR]
Requires Pillow.
"""

import math
import os
import sys

from PIL import Image, ImageDraw, ImageFilter

SRC = 1024                      # supersampled working canvas
OUT_DIR = os.path.join(os.path.dirname(__file__), "..", "assets", "art")
CX, CY = 512, 512               # bird centre

# Tier palettes mirror the procedural drawChicken colours in invaders.js
# so the flock reads identically at game size.
PALETTES = {
    "scout": dict(
        file="enemy-scout.webp", size=512, pad=0.05,
        base="#22d3ee", light="#a5f3fc", wing="#0ea5e9", dark="#0e7490",
        eye="#67e8f9", comb="#fde047", gear=None,
    ),
    "armored": dict(
        file="enemy-armored.webp", size=512, pad=0.05,
        base="#c084fc", light="#e9d5ff", wing="#a855f7", dark="#4c1d95",
        eye="#f0abfc", comb="#e9d5ff", gear="armor",
    ),
    "bomber": dict(
        file="enemy-bomber.webp", size=512, pad=0.05,
        base="#fb7185", light="#fecdd3", wing="#f43f5e", dark="#881337",
        eye="#fde047", comb="#fb7185", gear="straps",
    ),
    "boss": dict(
        file="enemy-boss.webp", size=768, pad=0.11,
        base="#f43f5e", light="#fda4af", wing="#be123c", dark="#4c0519",
        eye="#fca5a5", comb="#f43f5e", gear="boss",
    ),
}


def hx(c):
    c = c.lstrip("#")
    return tuple(int(c[i:i + 2], 16) for i in (0, 2, 4))


def shade(c, f):
    """Scale an RGB tuple by f (0=black, 1=original, >1 lightens)."""
    return tuple(max(0, min(255, round(v * f))) for v in hx(c) if isinstance(c, str)) \
        if isinstance(c, str) else tuple(max(0, min(255, round(v * f))) for v in c)


def mix(a, b, t):
    ca = hx(a) if isinstance(a, str) else tuple(a[:3])
    cb = hx(b) if isinstance(b, str) else tuple(b[:3])
    return tuple(round(ca[i] + (cb[i] - ca[i]) * t) for i in range(3))


def rgba(c, a=255):
    return hx(c) + (a,) if isinstance(c, str) else tuple(c) + (a,)


def feather(draw, cx, cy, length, width, angle_deg, fill, outline=None, shaft=None):
    """One pointed-oval feather centred at (cx, cy), long axis at angle."""
    a = math.radians(angle_deg)
    ux, uy = math.cos(a), math.sin(a)
    px, py = -uy, ux
    pts_top, pts_bot = [], []
    steps = 14
    for i in range(steps + 1):
        u = i / steps                      # 0 tail -> 1 tip
        along = (u - 0.42) * length
        w = width * 0.5 * math.sin(math.pi * (0.12 + 0.8 * u)) ** 0.75
        if u > 0.92:
            w *= max(0.0, 1 - (u - 0.92) * 9)
        pts_top.append((cx + ux * along + px * w, cy + uy * along + py * w))
        pts_bot.append((cx + ux * along - px * w, cy + uy * along - py * w))
    pts = pts_top + pts_bot[::-1]
    draw.polygon(pts, fill=rgba(fill) if isinstance(fill, str) else fill,
                 outline=rgba(outline) if isinstance(outline, str) else outline)
    if shaft:
        sx, sy = cx - ux * length * 0.36, cy - uy * length * 0.36
        ex, ey = cx + ux * length * 0.44, cy + uy * length * 0.44
        draw.line([(sx, sy), (ex, ey)], fill=rgba(shaft, 150), width=max(2, int(width // 9)))
    return pts


def glow(draw, cx, cy, r, color, blur_layer):
    """Soft halo on a scratch layer (caller blurs + composites it)."""
    d = ImageDraw.Draw(blur_layer)
    for rr, aa in ((r * 2.4, 26), (r * 1.6, 60), (r, 130)):
        d.ellipse([cx - rr, cy - rr, cx + rr, cy + rr], fill=rgba(color, aa))


def composite_masked(base, layer, mask):
    """Alpha-composite layer over base, clipped to mask.

    (Image.paste would *replace* the destination inside the mask —
    including with transparent black — so multiply the layer's alpha
    by the mask and composite properly instead.)
    """
    from PIL import ImageChops
    clipped = layer.copy()
    alpha = ImageChops.multiply(layer.split()[3], mask)
    clipped.putalpha(alpha)
    base.alpha_composite(clipped)


def soft_shade(layer, mask, hi_xy, sh_xy):
    """Top-left highlight + bottom-right shade, clipped to mask."""
    sh = Image.new("RGBA", layer.size, (0, 0, 0, 0))
    d = ImageDraw.Draw(sh)
    hx_, hy_, hr = hi_xy
    d.ellipse([hx_ - hr, hy_ - hr * 0.8, hx_ + hr, hy_ + hr * 0.8], fill=(255, 255, 255, 70))
    sx_, sy_, sr = sh_xy
    d.ellipse([sx_ - sr, sy_ - sr * 0.85, sx_ + sr, sy_ + sr * 0.85], fill=(8, 10, 28, 95))
    sh = sh.filter(ImageFilter.GaussianBlur(38))
    layer.alpha_composite(sh)


def scallop_layer(pal, box, row_step, r):
    """Soft overlapping feather-row lobes inside box.

    Each lobe is a tall soft ellipse with only a faint dark lip along
    its lower edge — no hard scallop outlines, so the plumage reads as
    layered feathers rather than scales/eggshell.
    """
    layer = Image.new("RGBA", (SRC, SRC), (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    x0, y0, x1, y1 = box
    row = 0
    y = y0
    while y < y1 + r:
        off = (r * 0.85) if row % 2 else 0
        x = x0 - off
        i = 0
        while x < x1 + r:
            t = 0.5 + 0.5 * math.sin(row * 1.7 + i * 0.9)
            col = mix(pal["base"], pal["light"], 0.08 + 0.26 * t)
            if row % 4 == 3:
                col = mix(col, pal["dark"], 0.2)
            d.ellipse([x - r, y - r * 0.95, x + r, y + r * 0.95], fill=col + (255,))
            # lip shadow on the lower edge of the lobe
            d.arc([x - r * 0.92, y - r * 0.8, x + r * 0.92, y + r * 1.02],
                  start=25, end=155, fill=rgba(pal["dark"], 95), width=4)
            x += r * 1.7
            i += 1
        y += row_step
        row += 1
    # sparse fine barbs for texture (kept very faint)
    for k in range(150):
        bx = x0 + (k * 137) % max(1, int(x1 - x0))
        by = y0 + (k * 89) % max(1, int(y1 - y0))
        d.line([(bx, by), (bx + 7, by + 4)], fill=rgba(pal["dark"], 26), width=2)
    return layer


def render(key, pal):
    img = Image.new("RGBA", (SRC, SRC), (0, 0, 0, 0))
    boss = key == "boss"
    S = 1.14 if boss else 1.0            # boss bolstered proportions
    head_r = (124 if boss else 118) * S
    head_c = (512, 338 * S - 4)
    body_box = [512 - 218 * S, 408 * S, 512 + 218 * S, 766 * S]
    hc = (head_c[0], head_c[1])

    mask = Image.new("L", (SRC, SRC), 0)
    md = ImageDraw.Draw(mask)
    md.ellipse(body_box, fill=255)
    md.ellipse([hc[0] - head_r, hc[1] - head_r, hc[0] + head_r, hc[1] + head_r], fill=255)

    d = ImageDraw.Draw(img)

    # --- tail fan (behind wings/body) ---
    for s in (-1, 1):
        for i, ang in enumerate((58, 74, 90)):
            feather(d, 512 + s * 205, 655 - i * 14, 215, 58,
                    s * (90 - ang) + 90 if s > 0 else 90 + (90 - ang),
                    mix(pal["dark"], pal["wing"], 0.35 + i * 0.15), pal["dark"])

    # --- legs + talons (tops hidden by body) ---
    leg_c = "#fb923c"
    for s in (-1, 1):
        lx = 512 + s * 92 * S
        d.line([(lx, 700 * S), (lx + s * 8, 820 * S)], fill=rgba(leg_c), width=17)
        for toe_ang in (-42, 0, 42):      # splayed toes with dark claw tips
            tx = lx + s * 10 + math.sin(math.radians(toe_ang)) * 36
            ty = 856 * S
            d.line([(lx + s * 8, 818 * S), (tx, ty)], fill=rgba(leg_c), width=13)
            d.polygon([(tx - 7, ty - 4), (tx + 7, ty - 4), (tx, ty + 13)],
                      fill=rgba("#451a03"))

    # --- wings: layered feather fans, raised out to the sides ---
    for s in (-1, 1):
        for i in range(5):
            cxw = 512 + s * (322 - i * 24) * S
            cyw = (468 + i * 46) * S
            col = mix(pal["wing"], pal["dark"], i * 0.16)
            feather(d, cxw, cyw, 268 - i * 12, 74, s * (-20 - i * 7) if s > 0 else 180 + (20 + i * 7),
                    col, pal["dark"], shaft=pal["light"])
            hi = Image.new("RGBA", (SRC, SRC), (0, 0, 0, 0))
            hd = ImageDraw.Draw(hi)
            feather(hd, cxw - s * 12, cyw - 16, 180 - i * 10, 34,
                    s * (-20 - i * 7) if s > 0 else 180 + (20 + i * 7),
                    mix(col, pal["light"], 0.35) + (70,))
            img.alpha_composite(hi)

    # --- body plumage ---
    body_layer = scallop_layer(pal, body_box, 52, 47 * S)
    soft_shade(body_layer, mask, (430, 480, 190), (640, 720, 210))
    composite_masked(img, body_layer, mask)
    d = ImageDraw.Draw(img)

    # --- back crest plumage (behind the head silhouette) ---
    if pal["gear"] is None:        # scout: big sunny comb lobes
        for ang, ln in ((-44, 186), (-16, 216), (12, 206), (42, 176)):
            feather(d, hc[0] + math.sin(math.radians(ang)) * 74,
                    hc[1] - head_r * 0.88, ln * S, 68 * S, -90 + ang,
                    mix(pal["comb"], "#f97316", 0.22), "#b45309", shaft="#fde68a")
    elif pal["gear"] == "armor":   # armored: low violet crest fins behind helmet
        for ang, ln in ((-30, 128), (0, 148), (30, 128)):
            feather(d, hc[0] + math.sin(math.radians(ang)) * 58,
                    hc[1] - head_r * 0.8, ln * S, 52 * S, -90 + ang,
                    mix(pal["wing"], pal["dark"], 0.25), pal["dark"])
    else:                          # bomber/boss: mohawk + swept-back horns
        for ang, ln in ((-20, 138), (0, 162 if boss else 148), (20, 138)):
            feather(d, hc[0] + math.sin(math.radians(ang)) * 56,
                    hc[1] - head_r * 0.8, ln * S, 54 * S, -90 + ang,
                    mix(pal["comb"], pal["dark"], 0.18), pal["dark"])
        for s in (-1, 1):          # horn fins swept up-and-back
            feather(d, hc[0] + s * head_r * 0.98, hc[1] - head_r * 0.42,
                    (190 if boss else 165) * S, 50 * S, -90 - s * 42 if s < 0 else -90 + 42,
                    mix(pal["dark"], "#111827", 0.35), "#1c0505")

    # --- head plumage ---
    head_layer = scallop_layer(pal, [hc[0] - head_r, hc[1] - head_r,
                                     hc[0] + head_r, hc[1] + head_r], 40, 34 * S)
    soft_shade(head_layer, mask, (hc[0] - 45, hc[1] - 55, 95), (hc[0] + 70, hc[1] + 80, 95))
    composite_masked(img, head_layer, mask)
    d = ImageDraw.Draw(img)

    # faint pale chest bib (kept subtle so plumage still reads)
    bib = Image.new("RGBA", (SRC, SRC), (0, 0, 0, 0))
    bd = ImageDraw.Draw(bib)
    bd.ellipse([512 - 92 * S, 492 * S, 512 + 92 * S, 700 * S],
               fill=mix(pal["light"], "#ffffff", 0.35) + (46,))
    bib = bib.filter(ImageFilter.GaussianBlur(8))
    tmp = Image.new("RGBA", (SRC, SRC), (0, 0, 0, 0))
    tmp.alpha_composite(img)
    tmp.alpha_composite(bib)
    # re-clip to silhouette so the bib cannot spill (replace inside mask)
    from PIL import ImageChops
    img = ImageChops.composite(tmp, img, mask)
    d = ImageDraw.Draw(img)

    # --- headgear worn ON the head ---
    if pal["gear"] == "armor":     # helmet crest band + cheek guards + antenna orb
        d.pieslice([hc[0] - head_r - 4, hc[1] - head_r - 4,
                    hc[0] + head_r + 4, hc[1] + head_r * 0.28],
                   start=180, end=360, fill=rgba("#94a3b8"), outline=rgba("#334155"))
        d.pieslice([hc[0] - head_r + 18, hc[1] - head_r + 12,
                    hc[0] + head_r - 18, hc[1] + head_r * 0.14],
                   start=180, end=360, fill=rgba("#cbd5e1"))
        for s in (-1, 1):          # cheek guards
            gx = hc[0] + s * head_r * 0.88
            d.ellipse([gx - 26 * S, hc[1] + head_r * 0.05,
                       gx + 26 * S, hc[1] + head_r * 0.52],
                      fill=rgba("#a8b6c8"), outline=rgba("#334155"))
        d.line([(hc[0], hc[1] - head_r - 2), (hc[0] + 10, hc[1] - head_r - 54)],
               fill=rgba("#334155"), width=11)
        orb_glow = Image.new("RGBA", (SRC, SRC), (0, 0, 0, 0))
        glow(d, hc[0] + 10, hc[1] - head_r - 64, 20, pal["eye"], orb_glow)
        img.alpha_composite(orb_glow.filter(ImageFilter.GaussianBlur(9)))
        d = ImageDraw.Draw(img)
        d.ellipse([hc[0] - 7, hc[1] - head_r - 77, hc[0] + 27, hc[1] - head_r - 43],
                  fill=rgba(pal["eye"]), outline=rgba("#f5d0fe"))
        d.ellipse([hc[0] + 2, hc[1] - head_r - 70, hc[0] + 10, hc[1] - head_r - 62],
                  fill=(255, 255, 255, 255))
    if boss:                       # riveted crest band + centre gem
        d.arc([hc[0] - head_r * 0.72, hc[1] - head_r * 1.0,
               hc[0] + head_r * 0.72, hc[1] + head_r * 0.4],
              start=185, end=355, fill=rgba("#e2e8f0"), width=14)
        for k in range(-2, 3):
            rx = hc[0] + k * head_r * 0.36
            ry = hc[1] - head_r * 0.88 + abs(k) * 14
            d.ellipse([rx - 6, ry - 6, rx + 6, ry + 6], fill=rgba("#f8fafc"))
        d.ellipse([hc[0] - 16, hc[1] - head_r - 24, hc[0] + 16, hc[1] - head_r + 8],
                  fill=rgba("#ef4444"), outline=rgba("#fecaca"))

    # boss cheek scars (short slashes kept inside the head silhouette)
    if boss:
        for s in (-1, 1):
            for i in range(3):
                sx0 = hc[0] + s * (head_r * (0.46 + i * 0.09))
                sy0 = hc[1] + head_r * (0.34 + i * 0.08)
                d.line([(sx0, sy0), (sx0 + s * 15, sy0 + 17)], fill=rgba("#fda4af"), width=5)

    # --- wattles: plump teardrops flanking the beak ---
    for s in (-1, 1):
        feather(d, hc[0] + s * 62 * S, hc[1] + head_r * 0.84, 98 * S, 44 * S,
                90 + s * 16, "#f97316" if not boss else "#ef4444", "#9a3412")

    # --- visor + tracking eyes (gaze down at the player) ---
    vx0, vx1 = hc[0] - head_r * 0.74, hc[0] + head_r * 0.74
    vy0, vy1 = hc[1] - head_r * 0.34, hc[1] + head_r * 0.26
    d.rounded_rectangle([vx0, vy0, vx1, vy1], radius=30 * S, fill=rgba("#070b14"),
                        outline=rgba("#cbd5e1"), width=4)
    eye_glow = Image.new("RGBA", (SRC, SRC), (0, 0, 0, 0))
    eg = ImageDraw.Draw(eye_glow)
    for s in (-1, 1):
        ex = hc[0] + s * head_r * 0.34
        ey = hc[1] - head_r * 0.03 + 4
        glow(eg, ex, ey, 26 * S, pal["eye"], eye_glow)
    img.alpha_composite(eye_glow.filter(ImageFilter.GaussianBlur(10)))
    d = ImageDraw.Draw(img)
    for s in (-1, 1):
        ex = hc[0] + s * head_r * 0.34
        ey = hc[1] - head_r * 0.03 + 4
        er = 24 * S
        d.ellipse([ex - er, ey - er * 0.85, ex + er, ey + er * 0.85],
                  fill=rgba(pal["eye"]))
        pr = 8.5 * S
        d.ellipse([ex - pr, ey + 2 - pr, ex + pr, ey + 2 + pr], fill=(5, 8, 16, 255))
        d.ellipse([ex - er * 0.45, ey - er * 0.5, ex - er * 0.08, ey - er * 0.16],
                  fill=(255, 255, 255, 230))
    # glass streak
    streak = Image.new("RGBA", (SRC, SRC), (0, 0, 0, 0))
    sd = ImageDraw.Draw(streak)
    sd.polygon([(vx0 + 26, vy1 - 6), (vx0 + 92 * S, vy0 + 10),
                (vx0 + 132 * S, vy0 + 10), (vx0 + 66, vy1 - 6)], fill=(255, 255, 255, 52))
    streak = streak.filter(ImageFilter.GaussianBlur(3))
    img.alpha_composite(streak)
    d = ImageDraw.Draw(img)

    # --- beak (slightly open, chunky so it reads at 46px) ---
    bk_y = hc[1] + head_r * 0.34
    d.ellipse([hc[0] - 40 * S, bk_y, hc[0] + 40 * S, bk_y + 30 * S], fill=rgba("#431407"))
    d.polygon([(hc[0] - 54 * S, bk_y - 16 * S), (hc[0] + 54 * S, bk_y - 16 * S),
               (hc[0] + 15 * S, bk_y + 42 * S), (hc[0] - 15 * S, bk_y + 42 * S)],
              fill=rgba("#fb923c"), outline=rgba("#9a3412"))
    d.polygon([(hc[0] - 54 * S, bk_y - 16 * S), (hc[0] + 54 * S, bk_y - 16 * S),
               (hc[0] + 24 * S, bk_y + 4 * S), (hc[0] - 24 * S, bk_y + 4 * S)],
              fill=rgba("#fdba74"))
    d.polygon([(hc[0] - 36 * S, bk_y + 20 * S), (hc[0] + 36 * S, bk_y + 20 * S),
               (hc[0], bk_y + 58 * S)], fill=rgba("#ea580c"), outline=rgba("#9a3412"))
    for s in (-1, 1):
        d.ellipse([hc[0] + s * 21 * S - 5, bk_y - 10 * S, hc[0] + s * 21 * S + 5, bk_y - 2 * S],
                  fill=rgba("#7c2d12"))

    # --- tier body gear (clipped to body silhouette) ---
    gear = Image.new("RGBA", (SRC, SRC), (0, 0, 0, 0))
    gd = ImageDraw.Draw(gear)
    if pal["gear"] == "armor":
        # elliptical chest plate (follows the body's curve, not a TV screen)
        pb = [512 - 112 * S, 512 * S, 512 + 112 * S, 692 * S]
        plate_mask = Image.new("L", (SRC, SRC), 0)
        ImageDraw.Draw(plate_mask).ellipse(pb, fill=255)
        bands = Image.new("RGBA", (SRC, SRC), (0, 0, 0, 0))
        bd2 = ImageDraw.Draw(bands)
        for i in range(10):
            yy = pb[1] + (pb[3] - pb[1]) * i / 10
            col = mix("#232f42", "#46566c", 0.32 + 0.08 * math.sin(i * 1.3))
            bd2.rectangle([pb[0], yy, pb[2], yy + (pb[3] - pb[1]) / 10 + 2], fill=col + (245,))
        composite_masked(gear, bands, plate_mask)
        gd = ImageDraw.Draw(gear)
        gd.ellipse(pb, outline=rgba("#cbd5e1"), width=6)
        for rx, ry in ((512 - 80 * S, 552 * S), (512 + 80 * S, 552 * S),
                       (512 - 72 * S, 656 * S), (512 + 72 * S, 656 * S)):
            gd.ellipse([rx - 6, ry - 6, rx + 6, ry + 6], fill=rgba("#e2e8f0"),
                       outline=rgba("#0f172a"))
        gem_c = "#e879f9" if pal["gear"] == "armor" else "#fb7185"
        # glow on a scratch layer first: drawing straight onto gear would
        # *replace* plate pixels with translucent ones (ImageDraw does not
        # alpha-blend), punching a hole in the plate.
        gem_glow = Image.new("RGBA", (SRC, SRC), (0, 0, 0, 0))
        glow(gd, 512, 588 * S, 22 * S, gem_c, gem_glow)
        gear.alpha_composite(gem_glow.filter(ImageFilter.GaussianBlur(7)))
        gd = ImageDraw.Draw(gear)
        gd.ellipse([512 - 16 * S, 588 * S - 16 * S, 512 + 16 * S, 588 * S + 16 * S],
                   fill=rgba(gem_c), outline=rgba("#f8fafc"), width=4)
    if pal["gear"] in ("straps", "boss"):
        for s in (-1, 1):
            x0, y0 = 512 - 150 * S, 500 * S
            x1, y1 = 512 + 150 * S, 700 * S
            if s < 0:
                y0, y1 = 700 * S, 500 * S
            gd.line([(x0, y0), (x1, y1)], fill=rgba("#450a0a"), width=int(42 * S))
            gd.line([(x0, y0), (x1, y1)], fill=rgba("#7f1d1d"), width=int(30 * S))
            for k in range(1, 6):
                t = k / 6
                px, py = x0 + (x1 - x0) * t, y0 + (y1 - y0) * t
                gd.ellipse([px - 5, py - 5, px + 5, py + 5], fill=rgba("#fbbf24"))
        if boss:                   # glowing core where the straps cross
            core_glow = Image.new("RGBA", (SRC, SRC), (0, 0, 0, 0))
            glow(gd, 512, 600 * S, 24 * S, "#f87171", core_glow)
            gear.alpha_composite(core_glow.filter(ImageFilter.GaussianBlur(7)))
            gd = ImageDraw.Draw(gear)
            gd.ellipse([512 - 17 * S, 600 * S - 17 * S, 512 + 17 * S, 600 * S + 17 * S],
                       fill=rgba("#ef4444"), outline=rgba("#fecaca"), width=4)
    composite_masked(img, gear, mask)
    d = ImageDraw.Draw(img)

    if pal["gear"] in ("straps", "boss"):
        # thruster deck slung under the belly (unlit; no flame baked in).
        # Drawn unclipped so the nozzle bells hang below the silhouette.
        d.rounded_rectangle([512 - 105 * S, 700 * S, 512 + 105 * S, 772 * S],
                            radius=18 * S, fill=rgba("#1f2937"), outline=rgba("#9ca3af"), width=3)
        for s in (-1, 1):
            nx = 512 + s * 48 * S
            d.polygon([(nx - 27 * S, 772 * S), (nx + 27 * S, 772 * S),
                       (nx + 16 * S, 814 * S), (nx - 16 * S, 814 * S)],
                      fill=rgba("#111827"), outline=rgba("#6b7280"))
            d.ellipse([nx - 16 * S, 802 * S, nx + 16 * S, 816 * S], fill=rgba("#450a0a"))

    if boss:
        # shoulder egg-pod launchers — drawn AFTER the body-clipped gear
        # pass, otherwise the silhouette mask clips them away entirely.
        for s in (-1, 1):
            px, py = 512 + s * 270 * S, 502 * S
            d.ellipse([px - 86 * S, py - 66 * S, px + 86 * S, py + 92 * S],
                      fill=rgba("#334155"), outline=rgba("#0f172a"), width=4)
            d.rounded_rectangle([px - 72 * S, py - 88 * S, px + 72 * S, py + 68 * S],
                                radius=20 * S, fill=rgba("#273449"), outline=rgba("#cbd5e1"), width=4)
            d.rounded_rectangle([px - 72 * S, py - 88 * S, px + 72 * S, py - 48 * S],
                                radius=14 * S, fill=rgba("#475569"))
            for k in (-1, 0, 1):
                ex = px + k * 42 * S
                d.ellipse([ex - 18 * S, py - 30 * S, ex + 18 * S, py + 26 * S],
                          fill=rgba("#fef3c7"), outline=rgba("#111827"), width=3)
                d.ellipse([ex - 18 * S, py - 30 * S, ex + 18 * S, py - 12 * S],
                          fill=rgba("#111827"))
            for k in range(6):     # hazard chevrons
                hx0 = px - 64 * S + k * 24 * S
                d.polygon([(hx0, py + 68 * S), (hx0 + 13 * S, py + 68 * S),
                           (hx0 + 26 * S, py + 38 * S), (hx0 + 13 * S, py + 38 * S)],
                          fill=rgba("#facc15" if k % 2 == 0 else "#111827"))
            d.ellipse([px - 8 * S, py - 112 * S, px + 8 * S, py - 96 * S],
                      fill=rgba("#ef4444"), outline=rgba("#fecaca"))

    # painterly texture: hundreds of faint downward brush strokes clipped
    # to the body+head silhouette, breaking up the flat fills
    tex = Image.new("RGBA", (SRC, SRC), (0, 0, 0, 0))
    td = ImageDraw.Draw(tex)
    for k in range(700):
        bx = 300 + (k * 197) % 424
        by = 210 + (k * 311) % 560
        ln = 12 + (k * 13) % 16
        dark_m = (k % 3 == 0)
        col = rgba(pal["dark"], 15) if dark_m else rgba(pal["light"], 18)
        td.line([(bx, by), (bx + (k % 5) - 2, by + ln)], fill=col, width=3)
    composite_masked(img, tex, mask)
    d = ImageDraw.Draw(img)

    # rim light: a soft highlight arc on the head's upper edge only
    # (a body arc reads as a wire across the neck)
    d.arc([hc[0] - head_r, hc[1] - head_r, hc[0] + head_r, hc[1] + head_r],
          start=205, end=315, fill=rgba(mix(pal["light"], "#ffffff", 0.5), 110), width=5)

    return img


def finish(img, pal):
    bbox = img.getbbox()
    if not bbox:
        raise RuntimeError("empty sprite")
    pad = int(max(bbox[2] - bbox[0], bbox[3] - bbox[1]) * pal["pad"])
    x0 = max(0, bbox[0] - pad); y0 = max(0, bbox[1] - pad)
    x1 = min(SRC, bbox[2] + pad); y1 = min(SRC, bbox[3] + pad)
    crop = img.crop((x0, y0, x1, y1))
    side = max(crop.size) + 2 * pad
    sq = Image.new("RGBA", (side, side), (0, 0, 0, 0))
    sq.paste(crop, ((side - crop.size[0]) // 2, (side - crop.size[1]) // 2), crop)
    return sq.resize((pal["size"], pal["size"]), Image.LANCZOS)


def main():
    preview_dir = None
    if "--preview" in sys.argv:
        preview_dir = sys.argv[sys.argv.index("--preview") + 1]
    os.makedirs(OUT_DIR, exist_ok=True)
    if preview_dir:
        os.makedirs(preview_dir, exist_ok=True)
    for key, pal in PALETTES.items():
        spr = finish(render(key, pal), pal)
        out = os.path.join(OUT_DIR, pal["file"])
        spr.save(out, "WEBP", quality=92, method=6)
        print(f"{key:8s} -> {pal['file']:24s} {spr.size}  {os.path.getsize(out)//1024} KiB")
        if preview_dir:
            spr.save(os.path.join(preview_dir, pal["file"].replace(".webp", ".png")))


if __name__ == "__main__":
    main()
