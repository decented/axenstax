"""Bake separate 32 × 32 cutouts and UV materials for the hand meshes."""

import math
from PIL import Image
from drawing import mix

# Surface names and order are mirrored by the held mesh material selector.
SURFACES = [
    ("ash", "#ae8052"),
    ("stone", "#869196"),
    ("iron", "#a6b6bb"),
    ("diamond", "#48bfbb"),
    ("satori", "#d89742"),
    ("hide", "#976846"),
    ("binding", "#beb59a"),
    ("brass", "#bf965a"),
    ("charcoal", "#566268"),
    ("wax", "#e6bd68"),
    ("linen", "#c7bc9e"),
    ("glass", "#9dbec4"),
    ("leaves", "#739154"),
    ("earth", "#926e4f"),
    ("lacquer", "#bd5949"),
]


def surface(kind, c):
    im = Image.new("RGB", (32, 32))
    for y in range(32):
        for x in range(32):
            if kind in ("ash", "hide", "binding", "linen"):
                value = math.sin(x * 1.07 + math.sin(y * 0.18) * 1.8) * 0.09 + (
                    0.10 if x % 9 in (1, 2) else 0
                )
            elif kind in ("iron", "brass", "diamond", "satori", "glass"):
                value = max(0, 1 - abs((x + y * 0.35) % 27 - 11) / 4) * 0.38 + (x - y) * 0.0019
            else:
                value = math.sin(x * 0.40 + y * 0.55 + math.sin(x * 0.61)) * 0.12
            im.putpixel(
                (x, y), tuple(bytes.fromhex(mix(c, "#f9eaca" if value > 0 else "#334348", abs(value))[1:]))
            )
    return im


COLUMNS = 32
TILE = 32


def render(images, keys):
    """The held page, unencoded: one 32-texel cell per key, then the surfaces."""
    cols = COLUMNS
    total = len(keys) + len(SURFACES)
    page = Image.new("RGBA", (cols * 32, ((total + cols - 1) // cols) * 32))
    for i, k in enumerate(keys):
        if 0x20000 <= k < 0x40000 or k >= 0x50000:
            continue  # Fully modelled equipment and HUD marks use no cutout.
        icon = images[k].resize((32, 32), Image.Resampling.LANCZOS)
        mask = icon.getchannel("A").point(lambda a: 255 if a >= 128 else 0)
        bounds = mask.getbbox()
        # Short young shoots sit near the ground in the inventory drawing.
        # Place those silhouettes above the knuckles in the independent hand tile.
        lift = max(0, (bounds[1] + bounds[3]) // 2 - 16) if bounds and bounds[1] >= 13 else 0
        icon.putalpha(255)
        page.paste(icon, (i % cols * 32, i // cols * 32 - lift), mask)
    for i, (name, c) in enumerate(SURFACES, len(keys)):
        page.paste(surface(name, c), (i % cols * 32, i // cols * 32))
    return page


def bake(images, keys, dest):
    render(images, keys).save(dest / "held-32.webp", quality=72, method=6, exact=True)
