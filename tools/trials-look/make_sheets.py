#!/usr/bin/env python3
"""Contact sheets and INDEX.md for the Trials look inventory.

Usage: make_sheets.py <look-inventory dir>

Reads the pictures the `game_harness_trials_look_inventory` test wrote under
<dir>/<folder>/*.png and writes <dir>/sheets/*.png (grids of 3x3 or 4x4, each
tile labelled with its file name) and <dir>/INDEX.md.
"""
import os
import sys

from PIL import Image, ImageDraw, ImageFont

OUT = sys.argv[1]
SHEETS = os.path.join(OUT, "sheets")
os.makedirs(SHEETS, exist_ok=True)
for old in os.listdir(SHEETS):
    if old.endswith(".png"):
        os.remove(os.path.join(SHEETS, old))

BG = (24, 28, 34)
FG = (232, 226, 212)
FONT = ImageFont.load_default(size=15)

# folder -> what it shows
DESC = {
    "gallery": "The Trials gallery page ('Show every trial' on): top and bottom of the page at the real screen size, "
    "and a full-height page per scroll position so every card appears at least once.",
    "shelves": "Each shelf header with its glyph.",
    "hero": "The hero view of every trial at desktop size (1280x800).",
    "hero-phone": "The hero view of six trials at phone size (390x844).",
    "home": "The home page, and the Trials tile with and without 'Play again'.",
    "cards": "Every trial's diorama card art, alone, at its gallery size (200x104).",
    "hud": "In a trial: the HUD badge, the Steps panel, the Satoshi briefing card; and the J board.",
    "end": "In a trial: the end cards (Challenge, race, Bloom, Grey Quarry with its flower).",
    "album": "The postcard album with fixture postcards.",
    "island": "The Trials island: landing, aerial, bridge, one view in each district, doorway close-ups and the doorway card.",
    "start": "The first view at launch of every trial and race (desktop size).",
    "blocks": "Blocks the trials feature: the Wind Turbine (still and turning; placed, in item frames, dropped) "
    "and the Works machines (Sawmill, Stone Mill, Bloomery).",
}

# sheet name -> (grid cols, rows, tile width, [folders])
SPEC = [
    ("01-gallery", 3, 3, 560, ["gallery", "shelves", "hero", "hero-phone", "home"]),
    ("02-cards", 4, 4, 400, ["cards"]),
    ("03-hud", 3, 3, 560, ["hud", "end"]),
    ("04-album", 3, 3, 560, ["album"]),
    ("05-island", 3, 3, 560, ["island"]),
    ("06-start", 4, 4, 440, ["start"]),
    ("07-blocks", 3, 3, 560, ["blocks"]),
]


def files_in(folders):
    out = []
    for f in folders:
        d = os.path.join(OUT, f)
        if os.path.isdir(d):
            for n in sorted(os.listdir(d)):
                if n.endswith(".png"):
                    out.append((f, n, os.path.join(d, n)))
    return out


def sheet(name, cols, rows, tile_w, items):
    per = cols * rows
    pages = [items[i : i + per] for i in range(0, len(items), per)] or [[]]
    written = []
    for pi, page in enumerate(pages):
        thumbs = []
        for folder, n, path in page:
            im = Image.open(path).convert("RGB")
            scale = tile_w / im.width
            h = max(1, int(im.height * scale))
            # Keep tall full-height pages readable: cap the tile height.
            if h > tile_w * 1.6:
                h = int(tile_w * 1.6)
                scale = h / im.height
            im = im.resize((max(1, int(im.width * scale)), h), Image.LANCZOS)
            thumbs.append((f"{folder}/{n}", im))
        row_h = []
        for r in range(rows):
            hs = [t[1].height for t in thumbs[r * cols : (r + 1) * cols]]
            row_h.append(max(hs) if hs else 0)
        pad, label_h = 10, 24
        w = cols * (tile_w + pad) + pad
        h = sum(rh + label_h + pad for rh in row_h if rh) + pad
        canvas = Image.new("RGB", (w, h), BG)
        d = ImageDraw.Draw(canvas)
        y = pad
        for r in range(rows):
            if not row_h[r]:
                continue
            for c in range(cols):
                i = r * cols + c
                if i >= len(thumbs):
                    break
                label, im = thumbs[i]
                x = pad + c * (tile_w + pad)
                canvas.paste(im, (x, y + label_h))
                d.text((x, y + 2), label, fill=FG, font=FONT)
            y += row_h[r] + label_h + pad
        fname = f"{name}-{pi + 1}.png" if len(pages) > 1 else f"{name}.png"
        canvas.save(os.path.join(SHEETS, fname))
        written.append((fname, [f"{t[0]}" for t in thumbs]))
    return written


index = ["# Trials look inventory", "", "Pictures from `game_harness_trials_look_inventory`; sheets from `tools/trials-look/make_sheets.py`.", ""]
total = 0
sheet_lines = []
for name, cols, rows, tile_w, folders in SPEC:
    items = files_in(folders)
    if not items:
        continue
    for fname, labels in sheet(name, cols, rows, tile_w, items):
        sheet_lines.append(f"- `sheets/{fname}`: " + ", ".join(f"`{l}`" for l in labels))
index += ["## Sheets", ""] + sheet_lines + ["", "## Pictures", ""]
for f, desc in DESC.items():
    names = [n for _, n, _ in files_in([f])]
    if not names:
        continue
    total += len(names)
    index += [f"### `{f}/` ({len(names)})", "", desc, ""]
    index += [f"- `{f}/{n}`" for n in names] + [""]
index.insert(3, f"Pictures: {total}.")
open(os.path.join(OUT, "INDEX.md"), "w").write("\n".join(index) + "\n")
print(f"{total} pictures, sheets in {SHEETS}")
