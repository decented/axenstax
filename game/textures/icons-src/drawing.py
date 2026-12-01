"""Small, original vector constructions shared by inventory and handheld artwork."""

from math import cos, sin, tau
from PIL import ImageColor

INK = "#303a39"
CREAM = "#f5dfad"
WOOD = "#a37248"
STEEL = "#94a9ad"
BRASS = "#c49759"


def mix(colour, target, amount):
    a, b = ImageColor.getrgb(colour), ImageColor.getrgb(target)
    return "#%02x%02x%02x" % tuple(round(x + (y - x) * amount) for x, y in zip(a, b))


def path(d, fill, edge=INK, width=1.7):
    return f'<path d="{d}" fill="{fill}" stroke="{edge}" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round"/>'


def line(d, col=INK, w=2):
    return path(d, "none", col, w)


def oval(x, y, rx, ry, col, edge=INK, w=1.5):
    return f'<ellipse cx="{x}" cy="{y}" rx="{rx}" ry="{ry}" fill="{col}" stroke="{edge}" stroke-width="{w}"/>'


def box(x, y, w, h, col, r=2, edge=INK):
    return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{col}" stroke="{edge}" stroke-width="1.6"/>'


def group(body, transform):
    return f'<g transform="{transform}">{body}</g>'


def poly(points, col, edge=INK, w=1.5):
    return path("M" + " L".join(f"{x:.2f} {y:.2f}" for x, y in points) + " Z", col, edge, w)


def gradient(name, c):
    a = mix(c, "#fff3dc", 0.55)
    b = mix(c, "#233538", 0.44)
    return f'<linearGradient id="{name}" x1="0" y1="0" x2=".75" y2="1"><stop stop-color="{a}"/><stop offset=".44" stop-color="{c}"/><stop offset="1" stop-color="{b}"/></linearGradient>'


def svg(body, colour, accent=BRASS):
    defs = (
        gradient("coat", colour)
        + gradient("trim", accent)
        + gradient("wood", WOOD)
        + gradient("steel", STEEL)
    )
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><defs>{defs}</defs>{body}</svg>'


coat = "url(#coat)"
trim = "url(#trim)"
wood = "url(#wood)"
steel = "url(#steel)"


def sheen(d):
    return line(d, "#f4dbac", 2.4)


def leaf(x, y, angle, scale, c):
    shape = path("M0 0Q-12 -12 1 -27Q7 -29 12 -34Q16 -11 0 0Z", c) + line(
        "M1 -3L9 -26", mix(c, INK, 0.32), 1.4
    )
    return group(shape, f"translate({x} {y}) rotate({angle}) scale({scale})")


def cog(x, y, r, c):
    pts = []
    for i in range(40):
        a = tau * i / 40
        rad = r * (1 if i % 4 in (0, 1) else 0.80)
        pts.append((x + cos(a) * rad, y + sin(a) * rad))
    return poly(pts, c) + oval(x, y, r * 0.42, r * 0.42, INK) + oval(x, y, r * 0.21, r * 0.21, BRASS)


def stamp(x, y, colour):
    return path(f"M{x} {y - 4}l4 4 -4 4 -4 -4Z", colour, "none")


def project(x, y, z):
    return (50 + (0.82 * x - 0.60 * y) * 0.60, 78 + (0.36 * x + 0.46 * y - z) * 0.66)


def beam(x, y, z, w, d, h, c):
    # Rear-to-front order on an orthographic three-quarter projection.
    pts = [
        project(x + a * w, y + b * d, z + j * h) for j in (0, 1) for a, b in [(0, 0), (1, 0), (1, 1), (0, 1)]
    ]
    face = lambda ids, colour: poly([pts[i] for i in ids], colour, mix(c, INK, 0.40), 1.0)
    return (
        face([1, 2, 6, 5], mix(c, INK, 0.33))
        + face([2, 3, 7, 6], mix(c, INK, 0.12))
        + face([4, 5, 6, 7], mix(c, "#fff4dc", 0.31))
    )


def inset(body, x, y, scale):
    return group(body, f"translate({x} {y}) scale({scale})")


def shard(c):
    return (
        path("M15 64L26 32L54 12L78 23L91 51L74 77L40 89Z", coat)
        + path("M15 64L42 49L54 12L26 32Z", mix(c, "#ead9b9", 0.4))
        + path("M42 49L73 46L78 23L54 12Z", mix(c, "#fff4de", 0.53))
        + path("M42 49L40 89L74 77L73 46Z", c)
        + line("M27 34L18 59M54 17L73 25", CREAM, 1.7)
    )


def scroll():
    return (
        path("M18 22L69 11L84 70L33 90Z", coat)
        + path("M14 16L69 6Q79 9 76 18L21 31Q12 30 14 16Z", trim)
        + path("M28 80L82 66Q92 70 87 82L34 96Q23 94 28 80Z", trim)
        + line("M28 36L64 28M31 44L56 39M37 63L63 57", CREAM, 2.1)
    )
