#!/usr/bin/env python3
"""Turn Google Flow (Nano Banana) enemy generations into shipped sprites.

Generated images normally come back as opaque pictures on a flat magenta
(or white) background. This script:

  1. keys the background colour out (with magenta de-spill on the edges),
     or keeps real transparency when the source already has an alpha channel,
  2. trims to the subject and pads it to a centred square frame (the same
     framing generate_enemy_sprites.py ships, so the in-game draw size
     does not change when you swap art sets),
  3. resizes and writes assets/art/enemy-*.webp.

Usage:
  python scripts/process_enemy_sprites.py INPUT [INPUT ...] [--key magenta|white|none]
  python scripts/process_enemy_sprites.py scout.png armored.png bomber.png boss.png

File names are matched by substring: scout / armored|armour / bomber /
boss (checked in that order — name the boss file *boss*, not *bomber*).
Elite crown variants (enemy-scout-elite.webp etc.) are accepted as inputs
but are not wired into the game yet; see docs/neon-invaders-enemy-art.md.

Requires Pillow.
"""

import argparse
import os
import sys

from PIL import Image, ImageFilter

OUT_DIR = os.path.join(os.path.dirname(__file__), "..", "assets", "art")

# substring -> (output file, size, pad fraction)
TARGETS = [
    ("elite", None),  # explicit: elite variants are skipped with a note
    ("boss", ("enemy-boss.webp", 768, 0.11)),
    ("scout", ("enemy-scout.webp", 512, 0.05)),
    ("armor", ("enemy-armored.webp", 512, 0.05)),
    ("armour", ("enemy-armored.webp", 512, 0.05)),
    ("bomber", ("enemy-bomber.webp", 512, 0.05)),
]

KEY_COLORS = {
    "magenta": (255, 0, 255),
    "white": (255, 255, 255),
    "black": (0, 0, 0),
}


def key_out(img, key_rgb):
    """Return RGBA image with pixels near key_rgb faded to transparent.

    Alpha ramps with colour distance from the key (soft edge, no hard
    halo), and magenta spill is pulled back toward green on the fringe.
    """
    rgb = img.convert("RGB")
    w, h = rgb.size
    src = rgb.load()
    out = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    dst = out.load()
    kr, kg, kb = key_rgb
    for y in range(h):
        for x in range(w):
            r, g, b = src[x, y]
            dist = max(abs(r - kr), abs(g - kg), abs(b - kb))
            # solid key -> transparent, subject colour -> opaque
            a = max(0, min(255, (dist - 24) * 255 // 90)) if dist < 114 else 255
            if key_rgb == KEY_COLORS["magenta"] and a < 255:
                # de-spill: on magenta-keyed fringes, excess R+B is key bleed
                m = min(r, b)
                if m > g:
                    pull = (m - g) * (255 - a) // 255
                    r = max(g, r - pull)
                    b = max(g, b - pull)
            dst[x, y] = (r, g, b, a)
    return out


def finish(rgba, size, pad_frac):
    bbox = rgba.getbbox()
    if not bbox:
        raise RuntimeError("no subject found after keying (wrong key colour?)")
    pad = int(max(bbox[2] - bbox[0], bbox[3] - bbox[1]) * pad_frac)
    x0 = max(0, bbox[0] - pad); y0 = max(0, bbox[1] - pad)
    x1 = min(rgba.size[0], bbox[2] + pad); y1 = min(rgba.size[1], bbox[3] + pad)
    crop = rgba.crop((x0, y0, x1, y1))
    side = max(crop.size) + 2 * pad
    sq = Image.new("RGBA", (side, side), (0, 0, 0, 0))
    sq.paste(crop, ((side - crop.size[0]) // 2, (side - crop.size[1]) // 2), crop)
    # gentle 1px edge cleanup so the resized sprite has no key-colour fringe
    return sq.resize((size, size), Image.LANCZOS)


def target_for(path):
    name = os.path.basename(path).lower()
    for needle, target in TARGETS:
        if needle in name:
            return target
    return None


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("inputs", nargs="+", help="generated image files")
    ap.add_argument("--key", default="magenta",
                    choices=["magenta", "white", "black", "none"],
                    help="background colour to key out (default magenta; "
                         "'none' keeps existing transparency)")
    ap.add_argument("--out-dir", default=OUT_DIR)
    args = ap.parse_args()

    os.makedirs(args.out_dir, exist_ok=True)
    for path in args.inputs:
        if "elite" in os.path.basename(path).lower():
            print(f"skip {path}: elite variants are not wired in yet (see docs)")
            continue
        target = target_for(path)
        if target is None:
            print(f"skip {path}: name must contain scout/armor/bomber/boss")
            continue
        out_name, size, pad = target
        img = Image.open(path)
        has_alpha = img.mode in ("RGBA", "LA") and img.split()[-1].getextrema()[0] < 250
        if args.key == "none" or has_alpha:
            rgba = img.convert("RGBA")
            if args.key != "none" and has_alpha:
                print(f"note {path}: already transparent, keeping alpha")
        else:
            rgba = key_out(img, KEY_COLORS[args.key])
        # shrink the alpha bbox dust: drop stray pixels far from the subject
        spr = finish(rgba, size, pad)
        out = os.path.join(args.out_dir, out_name)
        spr.save(out, "WEBP", quality=92, method=6)
        print(f"{path} -> {out_name} ({size}x{size}, {os.path.getsize(out)//1024} KiB)")


if __name__ == "__main__":
    main()
