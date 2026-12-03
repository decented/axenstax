"""Regenerate the inventory atlas and the 32-texel carried-item sources."""

import io
from pathlib import Path
import subprocess
import sys
import tempfile
import cairosvg
from PIL import Image, ImageDraw, ImageOps
import blocks
import goods
from drawing import BRASS, CREAM, INK, box, coat, line, mix, path, steel, svg, trim, wood

HERE = Path(__file__).resolve().parent
DEST = HERE.parents[1] / "engine/assets/icons"
CELL = 96
ACROSS = 12
COLOURS = ["#aa8157", "#89918c", "#a4b2b4", "#4bbcb7", "#db9a45"]
TOOLS = [
    "pickaxe",
    "axe",
    "sword",
    "shovel",
    "bow",
    "hoe",
    "flint_and_steel",
    "shears",
    "fishing_rod",
    "slingshot",
    "eraser",
    "drafting_stamp",
    "shield",
    "spyglass",
    "grappling_hook",
]
SINGLE_MATERIAL = {
    "bow": 0,
    "flint_and_steel": 2,
    "shears": 2,
    "fishing_rod": 0,
    "slingshot": 0,
    "eraser": 0,
    "drafting_stamp": 0,
    "shield": 0,
    "spyglass": 0,
    "grappling_hook": 0,
}
ARMOUR = ["#a67952", "#a8b4b7", "#52c7c0", "#e2a24b", "#839297", "#70574a"]


def raster(source):
    data = cairosvg.svg2png(bytestring=source.encode(), output_width=160, output_height=160)
    return Image.open(io.BytesIO(data)).convert("RGBA")


def tinted(image, colour):
    # Preserve the illumination and all translucent edge pixels.
    lum = ImageOps.grayscale(image)
    colourised = ImageOps.colorize(
        lum, mix(colour, INK, 0.67), mix(colour, "#fff2d4", 0.77), mid=colour, midpoint=133
    )
    colourised.putalpha(image.getchannel("A"))
    return colourised


def armour(slot, material, vec):
    c = ARMOUR[material]
    if slot in (0, 3):
        raw = Image.open(vec / ("helmet.png" if slot == 0 else "boots.png")).convert("RGBA")
        img = raw if (slot, material) in [(0, 1), (3, 0)] else tinted(raw, c)
    else:
        if slot == 1:
            body = path(
                "M12 33L26 18L39 13Q49 27 61 13L74 17L88 30L83 46L73 44L71 80L46 88L26 78L25 44L14 49Z", coat
            )
            body += (
                path("M15 31L28 20L38 17L32 37L17 44Z", trim)
                + path("M63 18L74 20L85 31L80 41L68 35Z", trim)
                + line("M32 42Q44 49 51 45Q58 50 67 42M49 47L48 71", mix(c, CREAM, 0.45), 2)
                + path("M27 68L49 75L71 68L71 76L48 83L27 76Z", wood)
                + box(44, 73, 10, 7, BRASS)
            )
        else:
            body = (
                path("M23 15L75 13L78 37L69 87L52 91L48 50L39 86L20 88L18 39Z", coat)
                + path("M23 15L75 13L76 26L22 31Z", wood)
                + box(44, 18, 12, 10, BRASS)
                + path("M23 52L40 50L37 68L22 71Z", trim)
                + path("M53 53L70 49L68 65L54 70Z", trim)
            )
        img = raster(svg(body, c, mix(c, CREAM, 0.17)))
    if material == 4:
        mask = img.getchannel("A")
        draw = ImageDraw.Draw(img)
        for y in range(20, 150, 9):
            for x in range(12 + (y % 2) * 4, 150, 9):
                if mask.getpixel((x, y)) > 245 and mask.getpixel((x + 5, y + 4)) > 245:
                    draw.arc((x, y, x + 6, y + 5), 15, 175, fill="#c3c9c4", width=1)
        img.putalpha(mask)
    return img


def build(vec):
    images = {}

    def master(name):
        return Image.open(HERE / "masters" / (name + ".png")).convert("RGBA")

    for row in (HERE / "catalogue.txt").read_text().splitlines():
        code, name = row.split()
        key = int(code, 16)
        if key < 65536:
            img = master(blocks.HERO[name]) if name in blocks.HERO else raster(blocks.art(name))
        elif name in ("IronIngot", "Satori", "GreenLog", "Bread"):
            img = master(
                {"IronIngot": "ingot", "Satori": "satori", "GreenLog": "green", "Bread": "bread"}[name]
            )
        elif name in ("SeasonedLog", "KilnDriedLog"):
            img = tinted(master("oak"), "#bd935c" if name == "SeasonedLog" else "#83634e")
        else:
            img = raster(goods.material(name))
        images[key] = img
    iron = ["#f0e9cf", "#c0ced0", "#8199a1", "#485e6a"]
    for t, kind in enumerate(TOOLS):
        for tier in [SINGLE_MATERIAL[kind]] if kind in SINGLE_MATERIAL else range(5):
            c = COLOURS[tier]
            if kind in ("pickaxe", "axe", "sword", "shovel"):
                f = vec / (("diamond" if tier == 3 else "iron") + "-" + kind + ".svg")
                source = f.read_text()
                if tier not in (2, 3):
                    for old, new in zip(
                        iron, [mix(c, CREAM, 0.62), mix(c, CREAM, 0.3), c, mix(c, INK, 0.49)]
                    ):
                        source = source.replace(old, new)
            else:
                source = svg(goods.utility(kind, c), c)
            images[0x20000 + (t << 8) + tier] = raster(source)
    for slot in range(4):
        for mat in range(6 if slot == 3 else 5):
            images[0x30000 + (slot << 8) + mat] = armour(slot, mat, vec)
    plan = Image.open(vec / "plan.png").convert("RGBA")
    for i, c in enumerate(["#c7d18c", "#8ca694", "#617f9e", "#3d669e", None]):
        images[0x40000 + i] = tinted(plan, c) if c else plan
    for i, k in enumerate(
        ["heart", "heart-half", "heart-empty", "hunger", "hunger-half", "hunger-empty", "leaf"]
    ):
        images[0x50000 + i] = Image.open(vec / (k + ".png")).convert("RGBA")
    images[0x50007] = raster(
        svg(
            path("M16 22L50 8L84 22L79 58Q74 77 50 92Q26 78 21 58Z", steel)
            + path("M25 28L50 17L74 28L69 56Q64 71 50 80Q36 68 31 56Z", coat)
            + line("M49 23L49 69", CREAM, 3),
            "#758e96",
        )
    )
    return images


def main():
    DEST.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as directory:
        vec = Path(directory)
        subprocess.run([sys.executable, str(HERE / "study/draw_vectors.py"), str(vec)], check=True)
        images = build(vec)
    keys = sorted(images)
    capacity = ACROSS**2
    pages = []
    for start in range(0, len(keys), capacity):
        chunk = keys[start : start + capacity]
        page = Image.new("RGBA", (ACROSS * CELL, ((len(chunk) + ACROSS - 1) // ACROSS) * CELL))
        for i, k in enumerate(chunk):
            tile = images[k].resize((CELL - 8, CELL - 8), Image.Resampling.LANCZOS)
            page.paste(tile, (i % ACROSS * CELL + 4, i // ACROSS * CELL + 4))
        filename = f"inventory-{len(pages)}.webp"
        page.save(DEST / filename, quality=76, method=6, exact=True)
        pages.append(filename)
    key_lines = [
        "    " + ", ".join(f"0x{k:05x}" for k in keys[i : i + 12]) + "," for i in range(0, len(keys), 12)
    ]
    (DEST / "index.rs").write_text(
        "// Generated by game/textures/icons-src/generate.py.\n"
        + f"pub(super) const CELL: u32 = {CELL};\npub(super) const ACROSS: u32 = {ACROSS};\n"
        + "pub(super) const KEYS: &[u32] = &[\n"
        + "\n".join(key_lines)
        + "\n];\n"
        + "pub(super) const PAGES: &[&[u8]] = &[\n"
        + "".join(f'    include_bytes!("{f}"),\n' for f in pages)
        + "];\n"
    )
    from handheld import bake

    bake(images, keys, DEST)
    print(f"{len(keys)} appearances on {len(pages)} UI pages")


if __name__ == "__main__":
    main()
