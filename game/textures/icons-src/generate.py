"""Regenerate the inventory atlas and the 32-texel carried-item sources.

`generate.py --patch 318 319` redraws those icons only (see `patch`);
`generate.py` (or `--full`) rebakes every page (see `full`)."""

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


# A page is one lossy WebP image, and the encoder makes whole-image choices (its
# segment map and its token statistics), so re-encoding a page after one icon
# changes moves every other icon on it a little: up to 37/255 at quality 76
# when the Wind Turbine was redrawn. So an art change normally goes in a small
# lossless patch (`--patch KEY...`): the patched keys are re-rendered into
# `inventory-patch.webp` and `held-32-patch.webp`, which the engine lays over
# the pages' cells as it loads them (`inventory_art`, `held_art`), and the pages
# are not rewritten. A full bake (no arguments, or `--full`) re-encodes every
# page, folds every patch in, and reports how far each unchanged icon moved.

# The largest channel change, on a visible texel, a full bake may make to an icon
# before the report lists it (lossy re-encoding alone moves some this far).
DRIFT_LISTED = 8


def compose(images, keys):
    """The inventory pages, unencoded."""
    capacity = ACROSS**2
    pages = []
    for start in range(0, len(keys), capacity):
        chunk = keys[start : start + capacity]
        page = Image.new("RGBA", (ACROSS * CELL, ((len(chunk) + ACROSS - 1) // ACROSS) * CELL))
        for i, k in enumerate(chunk):
            tile = images[k].resize((CELL - 8, CELL - 8), Image.Resampling.LANCZOS)
            page.paste(tile, (i % ACROSS * CELL + 4, i // ACROSS * CELL + 4))
        pages.append(page)
    return pages


def cell(page, index, size, across):
    x, y = index % across * size, index // across * size
    return page.crop((x, y, x + size, y + size))


def committed():
    """The keys, patch keys and decoded pages written last, or None."""
    index = DEST / "index.rs"
    if not index.exists():
        return None
    text = index.read_text()

    def hexes(name):
        if f"const {name}:" not in text:
            return []
        body = text.split(f"const {name}:", 1)[1].split("];", 1)[0]
        return [int(v, 16) for v in body.replace(",", " ").split() if v.startswith("0x")]

    files = sorted(DEST.glob("inventory-[0-9]*.webp"), key=lambda f: int(f.stem.split("-")[1]))
    pages = [Image.open(f).convert("RGBA") for f in files]
    return hexes("KEYS"), hexes("PATCH_KEYS"), pages


def write_index(keys, pages, patch_keys):
    key_lines = lambda ks: [  # noqa: E731
        "    " + ", ".join(f"0x{k:05x}" for k in ks[i : i + 12]) + "," for i in range(0, len(ks), 12)
    ]
    patch = (
        "pub(super) const PATCH_KEYS: &[u32] = &[\n" + "\n".join(key_lines(patch_keys)) + "\n];\n"
        + 'pub(super) const PATCH_PAGE: &[u8] = include_bytes!("inventory-patch.webp");\n'
        + 'pub(super) const HELD_PATCH_PAGE: &[u8] = include_bytes!("held-32-patch.webp");\n'
        if patch_keys
        else "pub(super) const PATCH_KEYS: &[u32] = &[];\npub(super) const PATCH_PAGE: &[u8] = &[];\n"
        + "pub(super) const HELD_PATCH_PAGE: &[u8] = &[];\n"
    )
    (DEST / "index.rs").write_text(
        "// Generated by game/textures/icons-src/generate.py.\n"
        + f"pub(super) const CELL: u32 = {CELL};\npub(super) const ACROSS: u32 = {ACROSS};\n"
        + "pub(super) const KEYS: &[u32] = &[\n"
        + "\n".join(key_lines(keys))
        + "\n];\n"
        + "pub(super) const PAGES: &[&[u8]] = &[\n"
        + "".join(f'    include_bytes!("{f}"),\n' for f in pages)
        + "];\n"
        + "// Icons redrawn since the last full bake, laid over their cells as the pages load.\n"
        + patch
    )


def drift_report(before, keys, pages):
    """Per page, the icons a full bake moved by more than DRIFT_LISTED."""
    if before is None or before[0] != keys:
        print("new or reordered keys: no drift report")
        return
    old_pages = before[2]
    capacity = ACROSS**2
    for n, page in enumerate(pages):
        buf = io.BytesIO()
        page.save(buf, "WEBP", quality=76, method=6, exact=True)
        new = Image.open(buf).convert("RGBA")
        moved = []
        for i, k in enumerate(keys[n * capacity : (n + 1) * capacity]):
            a, b = cell(old_pages[n], i, CELL, ACROSS), cell(new, i, CELL, ACROSS)
            worst = 0
            for pa, pb in zip(a.getdata(), b.getdata()):
                if pb[3]:
                    worst = max(worst, max(abs(pa[c] - pb[c]) for c in range(3)))
            if worst > DRIFT_LISTED:
                moved.append(f"0x{k:05x}:{worst}")
        print(f"inventory-{n}: {len(moved)} icons moved by more than {DRIFT_LISTED}: {' '.join(moved)}")


def full(images):
    import handheld

    before = committed()
    keys = sorted(images)
    pages = compose(images, keys)
    drift_report(before, keys, pages)
    names = []
    for n, page in enumerate(pages):
        name = f"inventory-{n}.webp"
        page.save(DEST / name, quality=76, method=6, exact=True)
        names.append(name)
    for stale in ("inventory-patch.webp", "held-32-patch.webp"):
        (DEST / stale).unlink(missing_ok=True)
    write_index(keys, names, [])
    handheld.bake(images, keys, DEST)
    print(f"{len(keys)} appearances on {len(pages)} UI pages")


def patch(images, wanted):
    """Re-render `wanted` (with every key already patched) into the patch pages,
    leaving the pages themselves byte for byte as they are."""
    import hashlib
    import handheld

    before = committed()
    keys = sorted(images)
    if before is None or before[0] != keys:
        sys.exit("the keys changed (an icon was added or removed): run a full bake")
    missing = [k for k in wanted if k not in images]
    if missing:
        sys.exit("no such icon: " + " ".join(f"0x{k:05x}" for k in missing))
    # The pages (not the patch sheets, which this rewrites).
    pinned = {f: hashlib.sha256(f.read_bytes()).hexdigest() for f in DEST.glob("inventory-[0-9]*.webp")}
    pinned[DEST / "held-32.webp"] = hashlib.sha256((DEST / "held-32.webp").read_bytes()).hexdigest()
    patched = sorted(set(before[1]) | set(wanted))
    inventory = compose(images, keys)
    held = handheld.render(images, keys)
    capacity = ACROSS**2
    sheet = Image.new("RGBA", (ACROSS * CELL, ((len(patched) + ACROSS - 1) // ACROSS) * CELL))
    held_sheet = Image.new("RGBA", (handheld.COLUMNS * handheld.TILE, ((len(patched) + handheld.COLUMNS - 1) // handheld.COLUMNS) * handheld.TILE))
    for j, k in enumerate(patched):
        i = keys.index(k)
        tile = cell(inventory[i // capacity], i % capacity, CELL, ACROSS)
        sheet.paste(tile, (j % ACROSS * CELL, j // ACROSS * CELL))
        small = cell(held, i, handheld.TILE, handheld.COLUMNS)
        held_sheet.paste(small, (j % handheld.COLUMNS * handheld.TILE, j // handheld.COLUMNS * handheld.TILE))
    # Lossless: a patch is a few icons, and it must not drift either.
    sheet.save(DEST / "inventory-patch.webp", lossless=True, quality=100, method=6, exact=True)
    held_sheet.save(DEST / "held-32-patch.webp", lossless=True, quality=100, method=6, exact=True)
    names = [f.name for f in sorted(DEST.glob("inventory-[0-9]*.webp"), key=lambda f: int(f.stem.split("-")[1]))]
    write_index(keys, names, patched)
    for f, digest in pinned.items():
        assert hashlib.sha256(f.read_bytes()).hexdigest() == digest, f"{f.name} changed under a patch"
    print(f"{len(patched)} icons patched over unchanged pages: " + " ".join(f"0x{k:05x}" for k in patched))


def main():
    args = sys.argv[1:]
    DEST.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as directory:
        vec = Path(directory)
        subprocess.run([sys.executable, str(HERE / "study/draw_vectors.py"), str(vec)], check=True)
        images = build(vec)
    if args and args[0] == "--patch":
        patch(images, [int(a, 16) if a.lower().startswith("0x") else int(a) for a in args[1:]])
    elif not args or args == ["--full"]:
        full(images)
    else:
        sys.exit("usage: generate.py [--full | --patch KEY...]  (KEY: 318 or 0x0013e)")


if __name__ == "__main__":
    main()
