# Neon Invaders — painted enemy sprites

Arcade-mode enemies used to be drawn entirely in code: `drawChicken()` in
`assets/invaders.js` builds each bird from canvas ellipses/polygons every
frame, which reads flat and vector-like. They now load **painted raster
sprites** first (the same pattern the zone backdrops and chess art already
use), with the procedural bird kept as an automatic fallback if a sprite is
missing or still loading. Dropping better art in means replacing four files
— no code changes.

## Current flock (shipped placeholders)

`scripts/generate_enemy_sprites.py` renders the placeholder flock
(layered raster plumage, shading, texture strokes, downscaled from 4x):

| File | Enemy | In-game role |
|---|---|---|
| `assets/art/enemy-scout.webp` | Cyan Scout | tier 0, 1 HP base |
| `assets/art/enemy-armored.webp` | Violet Armored | tier 1, chest plate + antenna |
| `assets/art/enemy-bomber.webp` | Rose Dive-bomber | tier 2, straps + thruster deck |
| `assets/art/enemy-boss.webp` | Cyber-Hen Dreadnought | boss every 5th wave (2.8×) |

Specs the game assumes: square frame, subject centred and filling ~90% of
the frame (regular sprites 512², boss 768²), transparent background.
`drawEnemySprite()` in `invaders.js` keeps the life signs on a still image:
bob + wing-flap squash, a pre-rendered white hit-flash silhouette, the gold
elite aura, and the under-half-HP damage crack. Baked into the art instead:
the downward gaze (pupils used to track the player) and tier gear.

## Generating replacements in Google Flow (Nano Banana 2.1)

Flow exports flat pictures, so generate on **flat pure magenta** and key it
out locally — true transparency is unreliable from image models, magenta
keys cleanly and none of the flock's palette collides with it.

1. In Flow, Image → **Nano Banana 2.1**, aspect ratio **1:1**.
2. Generate the **Scout** first (prompt below). Pick the best result.
3. For each other enemy, attach the Scout as a "character reference"
   ingredient and use its prompt — that keeps one family/style across tiers.
4. Download at the largest size offered. Keep the subject centred with
   margin on all sides; Flow often crops tight.
5. Process and ship (from the repo root):

   ```powershell
   python scripts/process_enemy_sprites.py `
     "$env:USERPROFILE\Downloads\flow-scout.png" `
     "$env:USERPROFILE\Downloads\flow-armored.png" `
     "$env:USERPROFILE\Downloads\flow-bomber.png" `
     "$env:USERPROFILE\Downloads\flow-boss.png"
   cargo build --release --bin pacbrowse
   ```

   The script keys magenta out (with de-spill), trims, pads to the standard
   square framing, and writes `assets/art/enemy-*.webp` at the right sizes.
   Filenames just need to contain `scout` / `armor` / `bomber` / `boss`.
   (Android picks the new files up via its `../../assets` source dir; no
   further wiring needed on either platform.)

### Master style block (paste into every prompt)

```
Game sprite, front view, perfectly symmetrical, facing the camera and
looking down the lens: a cybernetic battle chicken drone in flight.
High-end 3D-rendered game character, realistic detailed individual
feathers, glossy painted finish, soft rim lighting, chunky bold
silhouette that stays readable when shrunk to a tiny icon. Wings spread
out to both sides, orange talons tucked under the body, beak slightly
open. The whole bird is centred with generous empty margin on all sides,
isolated on a completely flat solid pure magenta (#FF00FF) background.
No shadow, no ground, no scenery, no text, no watermark, no border.
```

### 1 · Scout (cyan, tier 0)

```
[master style block] Iridescent cyan and teal plumage. Big glowing cyan
visor eyes. Three sunny yellow comb feathers on its head. Small, sleek
and cute-aggressive. Orange beak and wattles.
```

### 2 · Armored (violet, tier 1) — reference the Scout

```
[master style block] Same chicken drone character as the reference image,
but heavy armored variant: deep violet plumage like overlapping armour
scales, a riveted gunmetal chest plate with a glowing magenta core gem,
silver helmet crest with cheek guards, one antenna with a glowing pink
orb on top. Bulkier and wider than the reference.
```

### 3 · Dive-bomber (rose, tier 2) — reference the Scout

```
[master style block] Same chicken drone character as the reference image,
but aggressive dive-bomber variant: scarlet and rose plumage, swept-back
dark horn fins and a red mohawk crest, glowing yellow visor eyes, brown
leather cross-straps with gold studs over its chest, twin unlit thruster
nozzles under its belly (no flames). Angrier brow, leaning forward.
```

### 4 · Boss — Cyber-Hen Dreadnought — reference the Dive-bomber

```
[master style block] Same chicken drone character as the reference image,
but a massive boss version: dark crimson plumage, riveted steel crest
band with a red centre gem, glowing red eyes, mecha shoulder pods on both
sides each holding three cream eggs in launch tubes with yellow-black
hazard stripes, brown cross-straps over a glowing red chest core, twin
thruster nozzles under its belly (no flames). Intimidating dreadnought,
much broader and heavier than the reference.
```

### Optional · Elite variants

Elites currently read via the procedural gold aura ring, which works on any
art set. If you want crowned art too, edit each finished sprite in Flow:

```
Keep this exact character, pose, framing and magenta background unchanged.
Add only: a small ornate gold crown tilted on its head and subtle gold
trim on its gear. Nothing else changes.
```

(These would need a small loader change in `drawEnemySprite()` — ask and
it can be wired like the boss key.)

### Optional · Wing-down alternate frame (future 2-frame flap)

```
[master style block, same character/colors as reference] Same bird, same
framing, but with wings swept down and folded in close to its body instead
of spread. Everything else identical.
```

## Acceptance checklist (before shipping generated art)

- [ ] Downscale each sprite to 46×46 on the dark zone background: tier
      colour, eyes and silhouette must still read (Scout cyan, Armored
      violet, Bomber rose + X-strap, Boss pods + bulk).
- [ ] Corners fully transparent; no magenta fringe on feather edges
      (the processor de-spills, but check white/cream parts, e.g. boss eggs).
- [ ] Subject fills most of the frame without touching the edges;
      centred (the game draws the frame centred on the enemy).
- [ ] Eyes look down toward the player; beak visible (not hidden by wattles).
- [ ] No baked-in flames/shadows/glows that would freeze the animation —
      motion, flash and aura are added by the game.
- [ ] File sizes sane (roughly 20–150 KiB each; they are embedded in the
      desktop binary via `include_bytes!` in `src/main.rs`).

## Notes / future

- The desktop binary embeds the WebPs (`src/main.rs` → `lookup_art`);
  Android serves them from the shared `assets/` tree
  (`PageRenderer.kt` whitelist). Both already wired for these filenames.
- Why stills instead of sprite sheets: image models can't hold a character
  pixel-identical across frames, and the squash/bob/flash treatment keeps
  stills lively. A 2-frame wing flap is the natural v2 (prompt above).
- See `scripts/generate_enemy_sprites.py` to regenerate the shipped
  placeholder flock, and `assets/invaders.js` (`drawEnemySprite`) for how
  sprites are drawn.
