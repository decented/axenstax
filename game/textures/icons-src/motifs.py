"""Profiles of small goods, utensils, plant parts and workshop fittings."""
from math import cos, sin, tau

from drawing import (
    BRASS,
    CREAM,
    INK,
    box,
    coat,
    group,
    leaf,
    line,
    mix,
    oval,
    path,
    poly,
    scroll,
    shard,
    stamp,
    steel,
    trim,
    wood,
)


def motif(kind, c, a=BRASS):
    light = mix(c, "#fff1d6", 0.50)
    dark = mix(c, INK, 0.40)
    if kind == "nugget":
        return shard(c)
    if kind == "ingot":
        return (
            path("M8 52L57 23L81 29L94 52L39 82L9 70Z", coat)
            + path("M8 52L39 64L89 38L80 29L56 24Z", light)
            + path("M39 64L39 82L94 52L89 38Z", dark)
            + line("M47 44L55 39M55 46L63 41", dark, 2.6)
        )
    if kind in ("twig", "reed", "arrow", "sparkler", "flare"):
        art = path("M15 87L11 82L71 19L78 18L79 25Z", wood) + line("M18 79L67 28", "#e2be82", 2)
        if kind == "twig":
            return art + path("M45 47L43 29L49 26L52 42Z", wood)
        if kind == "reed":
            return art + line("M30 67L36 70M47 49L53 52M62 31L68 34", dark, 3) + leaf(60, 37, 28, 0.75, c)
        if kind == "arrow":
            return (
                art
                + path("M60 25L89 8L82 40L74 30Z", coat)
                + path("M29 65L14 68L7 81L16 80L17 92L30 79Z", trim)
            )
        if kind == "flare":
            return art + group(
                box(0, 0, 17, 30, coat, 3) + box(0, 20, 17, 5, trim), "translate(71 8) rotate(40)"
            )
        return (
            art
            + "".join(line(s, a, 3) for s in ["M73 13L71 2", "M81 17L91 8", "M82 27L97 29", "M62 18L51 11"])
            + stamp(74, 21, CREAM)
        )
    if kind in ("feather", "fibre"):
        if kind == "fibre":
            return "".join(
                group(
                    path("M14 83Q40 74 65 19L74 11Q78 12 74 21Q52 78 21 89Z", coat)
                    + line("M27 77Q54 58 66 25", light, 1.6),
                    f"rotate({i} 28 78)",
                )
                for i in (-13, 0, 14)
            ) + line("M27 66L44 76", BRASS, 6)
        return (
            path("M14 87Q22 73 26 57Q35 22 84 8Q87 31 74 46L61 49L66 53Q50 69 32 71L21 90Z", coat)
            + line("M19 84Q45 48 77 18", light, 3)
            + line("M36 61L37 47M48 49L61 44M54 41L55 31", dark, 2)
        )
    if kind == "hide":
        return path(
            "M22 9Q32 19 42 18L58 15Q67 15 76 8L88 21L76 35Q69 46 79 58L91 67L82 83Q67 74 61 83L51 94L39 81Q32 74 17 84L9 69Q27 55 24 42Q24 34 10 26Z",
            coat,
        ) + line("M27 24Q36 32 48 26M27 69Q37 64 44 73M65 61L72 69", light, 3)
    if kind in ("bone", "tooth", "stinger", "claw"):
        if kind == "bone":
            return path(
                "M15 66Q7 61 12 53Q19 44 28 51L58 29Q54 16 62 12Q72 7 77 17Q88 13 91 22Q94 34 80 37L43 66Q47 78 39 84Q30 91 24 82Q12 87 9 77Q8 70 15 66Z",
                coat,
            ) + line("M32 61L66 35", light, 4)
        if kind == "claw":
            return (
                path(
                    "M19 84L10 69L32 54Q22 38 34 23Q47 10 63 11L49 35L54 46L70 35L84 17Q89 40 76 57Q63 73 43 70Z",
                    coat,
                )
                + path("M31 55L43 65L25 78L17 70Z", trim)
                + line("M35 39Q37 24 51 20", light, 3)
            )
        return (
            path("M17 24Q33 9 55 15L76 31Q72 62 33 90Q43 65 37 47L18 39Z", coat)
            + path("M18 25Q38 8 61 21L73 32L64 41Q39 28 21 39Z", trim)
            + line("M55 42Q58 60 41 76", light, 3)
        )
    if kind in ("rope", "string", "lead", "cable"):
        wide = 7 if kind != "string" else 3
        route = "M82 78Q69 90 58 78Q49 71 66 61Q93 44 75 25Q55 6 30 23Q7 40 17 65Q28 84 53 70Q78 53 60 37Q45 25 32 41Q21 59 38 63Q51 64 56 50"
        art = (
            line(route, INK, wide + 3)
            + line(route, c, wide)
            + line("M22 46Q29 22 51 22M36 60Q43 63 50 56", light, 2.4)
        )
        if kind == "lead":
            art += oval(78, 78, 10, 7, BRASS) + oval(78, 78, 5, 3, INK)
        if kind == "cable":
            art += line("M75 80L89 76", BRASS, 5)
        return art
    if kind in ("sack", "seeds", "powder", "dye"):
        art = (
            path("M33 10L48 17L64 9L62 29Q70 39 83 58Q94 83 73 88Q49 97 23 85Q8 75 19 56L36 30Z", coat)
            + path("M34 27Q47 31 63 26L66 32Q50 38 33 34Z", trim)
            + line("M33 45Q21 63 24 70", light, 3)
        )
        if kind == "seeds":
            art += oval(45, 65, 5, 9, CREAM) + group(oval(57, 64, 4, 8, CREAM), "rotate(35 57 64)")
        elif kind == "dye":
            art += path("M49 44Q32 65 44 72Q58 80 63 67Q64 61 49 44Z", a)
        elif kind == "powder":
            art += path("M31 73L49 51L69 73Z", a) + oval(57, 56, 2, 2, a)
        return art
    if kind in ("steak", "chop", "poultry", "fish", "rabbit"):
        if kind == "fish":
            return (
                path("M12 48L5 29L22 35Q46 9 74 29Q88 37 94 50Q80 74 54 77Q36 77 22 63L8 76Z", coat)
                + path("M29 37L48 20L64 27L56 33Z", trim)
                + line("M67 32Q58 45 68 63", dark, 3)
                + oval(78, 44, 3, 3, INK)
                + line("M35 51L41 56M43 43L49 48", light, 2.5)
            )
        if kind == "poultry" or kind == "rabbit":
            return (
                path("M50 58L74 73Q83 66 89 75Q93 82 85 87Q83 96 73 91Q68 87 70 81L44 69Z", CREAM)
                + path("M12 24Q30 6 52 21Q71 32 62 55Q54 77 33 71Q9 66 8 46Z", coat)
                + line("M17 39Q21 23 37 23", light, 4)
            )
        outline = "M13 51Q12 30 36 20Q52 13 60 22Q66 34 80 39Q98 50 86 69Q76 86 58 83L24 75Q13 68 13 51Z"
        art = path(outline, coat) + line("M20 49Q22 31 39 26Q50 22 56 30M28 67Q51 77 65 76", light, 4)
        if kind == "chop":
            art += oval(66, 54, 9, 7, CREAM) + oval(66, 54, 4, 3, "#c39a7a")
        else:
            art += line("M30 45Q40 52 46 45T63 46", a, 3)
        return art
    if kind in ("grain", "corn", "cotton", "flower", "sapling", "grass"):
        art = line("M25 89Q44 66 63 23", INK, 6) + line("M25 89Q44 66 63 23", "#728759", 3.5)
        if kind in ("grain", "corn"):
            if kind == "corn":
                return group(
                    oval(52, 47, 19, 35, coat)
                    + "".join(line(f"M{x} 24Q{x + 7} 44 {x + 1} 65", a, 1.7) for x in (43, 51, 59))
                    + path("M48 87Q19 67 20 34Q39 47 47 67Q58 45 80 35Q75 70 48 87Z", "#779450"),
                    "rotate(23 50 50)",
                )
            for i in range(4):
                art += leaf(43 + i * 4, 62 - i * 9, -43, 0.62 - i * 0.05, c) + leaf(
                    45 + i * 4, 63 - i * 9, 33, 0.59 - i * 0.05, light
                )
            return art
        if kind == "grass":
            return "".join(
                leaf(34 + i * 8, 90 - i % 2 * 4, ang, 1.5, c) for i, ang in enumerate((-38, -12, 5, 26, 48))
            )
        art += leaf(40, 67, -55, 0.75, "#638055") + leaf(47, 57, 38, 0.74, "#7f9b59")
        if kind == "sapling":
            return art + leaf(50, 50, -38, 0.8, c) + leaf(57, 37, 21, 0.76, light)
        for i in range(5):
            art += group(oval(62, 16, 8, 13, coat), "rotate(%d 60 29)" % (i * 72))
        return art + oval(60, 29, 8, 8, a)
    if kind in ("egg", "ball", "potato", "fruit"):
        art = (
            path("M14 62Q14 42 34 24Q51 6 65 17Q82 31 87 56Q91 79 67 86Q39 95 22 81Q15 75 14 62Z", coat)
            if kind == "egg"
            else oval(50, 53, 35, 29, coat)
        )
        art += line("M23 48Q29 33 43 30", light, 4)
        if kind == "potato":
            art += oval(58, 44, 2.6, 2, dark) + oval(68, 66, 3, 1.8, dark) + oval(40, 70, 2, 1.7, dark)
        if kind == "fruit":
            art += leaf(51, 31, 52, 0.53, "#729457")
        return art
    if kind in ("root", "beet"):
        shape = (
            "M11 85Q24 44 52 28Q68 21 75 34Q81 49 59 63Q35 76 11 85Z"
            if kind == "root"
            else "M25 39Q39 24 62 31Q80 41 68 58Q58 70 39 72L17 87L29 65Q16 52 25 39Z"
        )
        return (
            leaf(65, 36, -18, 0.75, "#729558")
            + leaf(66, 37, 33, 0.83, "#82a259")
            + path(shape, coat)
            + line("M31 61L40 67M47 44L57 49", dark, 2.6)
        )
    if kind == "berry":
        return (
            leaf(45, 35, -28, 0.79, "#729558")
            + leaf(50, 35, 37, 0.83, "#84a268")
            + "".join(
                oval(x, y, r, r, coat) + oval(x - 4, y - 5, 2.6, 2, light, "none")
                for x, y, r in [(33, 48, 16), (60, 45, 17), (71, 65, 14), (45, 70, 16)]
            )
        )
    if kind in ("bowl", "stew", "custard"):
        art = (
            path("M10 39Q47 29 90 40Q84 74 57 83L39 82Q15 73 10 39Z", trim)
            + oval(50, 40, 39, 13, coat)
            + line("M20 51Q29 67 41 70", CREAM, 2.7)
        )
        if kind != "bowl":
            art += oval(44, 39, 24, 6, c, "none") + oval(56, 39, 6, 3, a) + oval(39, 40, 4, 2, light)
        return art
    if kind in ("bottle", "jar", "bucket"):
        if kind == "bucket":
            return (
                path("M16 34L81 27L75 77Q54 94 28 82Z", steel)
                + oval(49, 32, 33, 9, coat)
                + line("M19 39Q13 2 41 7Q57 8 72 34", INK, 5)
                + line("M19 36Q15 6 40 9", CREAM, 2)
                + line("M31 48L36 73", CREAM, 3)
            )
        return (
            path("M34 12L65 12L64 32Q81 40 81 57L78 78Q52 94 24 80L22 54Q22 39 36 31Z", coat)
            + box(32, 11, 36, 10, trim, 3)
            + path("M24 54Q50 60 79 51L78 73Q48 83 25 74Z", a)
            + line("M30 45L33 39M30 63L31 71", CREAM, 3)
        )
    if kind in ("honeycomb", "cheese", "butter", "pie", "cake", "cookie", "pancakes", "omelette"):
        if kind == "honeycomb":
            return "".join(
                poly([(x + 14 * cos(i * tau / 6), y + 14 * sin(i * tau / 6)) for i in range(6)], coat)
                + oval(x, y, 6, 6, dark)
                for x, y in [(27, 47), (48, 34), (69, 47), (48, 59), (69, 72)]
            )
        if kind in ("cookie", "pancakes", "omelette"):
            art = oval(50, 59, 39, 22, dark) + oval(50, 50, 39, 23, coat)
            if kind == "pancakes":
                art += oval(50, 40, 35, 19, coat) + path("M39 37L52 29L64 35L52 43Z", CREAM)
            else:
                for x, y in [(28, 46), (46, 37), (58, 56), (70, 44), (37, 58)]:
                    art += oval(x, y, 3, 2, a)
            return art
        art = (
            path("M12 42L62 17L88 47L87 71L46 87L12 65Z", coat)
            + path("M12 42L62 17L88 47L45 65Z", light)
            + path("M45 65L88 47L87 71L46 87Z", dark)
        )
        if kind == "cheese":
            art += oval(30, 58, 5, 4, dark) + oval(61, 38, 5, 3, c) + oval(70, 66, 3, 4, c)
        if kind in ("pie", "cake"):
            art += line("M16 51L46 72L84 56", a, 5) + line("M29 42L61 27M41 50L71 35", a, 2)
        return art
    if kind == "envelope":
        # The Blimp Envelope: a pale folded gas bag with a dark band round its waist.
        return (
            oval(50, 46, 40, 25, coat)
            + line("M20 38Q34 26 56 26", light, 4)
            + path("M44 22Q40 46 44 70L56 70Q60 46 56 22Z", dark)
            + line("M30 70L38 84M70 70L62 84", dark, 2.4)
            + box(36, 82, 28, 8, trim, 2)
        )
    if kind in ("sheet", "cloth", "canvas", "map"):
        art = (
            path("M10 31L59 10L90 60L68 81L37 92Z", coat)
            + path("M37 92L53 71L90 60L68 81Z", dark)
            + line("M15 32L58 15", light, 2.8)
        )
        if kind in ("canvas", "cloth"):
            art += line("M24 45L62 27M28 53L65 36", light, 2.4)
        if kind == "map":
            art += line("M30 44L51 35L58 47L49 51L54 61L39 69Z", a, 3)
        return art
    if kind == "bell":
        return (
            oval(51, 79, 9, 9, trim)
            + path(
                "M14 69Q27 59 28 44Q28 24 45 20L48 12L56 12L58 20Q73 25 73 44Q75 60 87 65L87 73Q53 88 14 77Z",
                coat,
            )
            + line("M32 48Q32 31 44 28M22 71Q46 79 77 68", light, 3)
        )
    if kind == "wheel":
        wheel = oval(50, 50, 37, 37, coat) + oval(50, 50, 29, 29, "none", dark, 4)
        for i in range(6):
            wheel += group(line("M50 20L50 45", dark, 5), f"rotate({i * 60} 50 50)")
        return wheel + oval(50, 50, 8, 8, trim)
    if kind == "scroll":
        return scroll()
    raise KeyError(kind)
