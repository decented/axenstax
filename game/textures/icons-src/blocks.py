"""Orthographic blocks, joinery, crops, decorations and production equipment."""

import re
from drawing import (
    BRASS,
    CREAM,
    INK,
    STEEL,
    WOOD,
    beam,
    box,
    coat,
    cog,
    group,
    inset,
    leaf,
    line,
    mix,
    oval,
    path,
    poly,
    project,
    scroll,
    stamp,
    steel,
    svg,
    trim,
    wood,
)
from motifs import motif

DYES = dict(
    white="#e7dfca",
    black="#414448",
    red="#b95047",
    blue="#537dba",
    yellow="#e5bf56",
    orange="#d68c48",
    green="#54835a",
    purple="#906bab",
    pink="#d78b9c",
    lime="#9cb955",
    light_blue="#83bdcf",
    grey="#778288",
    light_grey="#b1b6af",
    brown="#966548",
    cyan="#508e96",
    magenta="#aa5794",
)
WOODS = dict(
    oak="#ac8056",
    birch="#d5b886",
    spruce="#805d41",
    jungle="#b57c53",
    acacia="#bc704f",
    dark_oak="#74503a",
    rubber="#a38857",
)
ROCKS = dict(
    stone="#839295",
    cobblestone="#8a9190",
    deepslate="#52626d",
    sandstone="#cda977",
    granite="#b08b7e",
    marble="#c9c7ba",
    limestone="#b4afa0",
    slate="#657581",
)
ORES = dict(
    coal="#45454a",
    iron="#c6a591",
    diamond="#65c6c3",
    copper="#c87f54",
    magnesium="#c5c5b0",
    nitre="#e4dcc5",
    satori="#dc9c46",
    amethyst="#9779aa",
)
HERO = dict(
    grass="grass",
    stone="stone",
    oak_log="oak",
    glass="glass",
    hearth="hearth",
    oak_door="door",
    lantern="lantern",
)


def cube(c, pattern="plain", h=72):
    shape = beam(-41, -39, 0, 82, 78, h, c)
    if pattern == "planks":
        for z in (18, 37, 56):
            shape += line(
                "M%.2f %.2fL%.2f %.2fL%.2f %.2f"
                % (*project(-40, 39, z), *project(41, 39, z), *project(41, -38, z)),
                mix(c, INK, 0.48),
                2.0,
            )
        for y in (-16, 10):
            shape += line(
                "M%.2f %.2fL%.2f %.2f" % (*project(-40, y, h), *project(41, y, h)), mix(c, INK, 0.35), 1.6
            )
    if pattern == "seams":
        shape += line("M15 57L28 62L36 61L50 68M53 24L44 28L36 27", mix(c, INK, 0.36), 2.1)
        shape += line("M60 68L76 60L81 54", mix(c, CREAM, 0.35), 1.6)
    if pattern == "masonry":
        for z in (23, 48):
            for x, y in [(-39, 39), (0, 39)]:
                p1, p2 = project(x, y, z), project(x + 39, y, z)
                shape += line("M%.2f %.2fL%.2f %.2f" % (*p1, *p2), mix(c, INK, 0.47), 2)
            for x in (41,):
                shape += line(
                    "M%.2f %.2fL%.2f %.2f" % (*project(x, 39, z), *project(x, -36, z)), mix(c, INK, 0.47), 2
                )
        for x, z in [(-12, 0), (11, 23), (-18, 48)]:
            shape += line(
                "M%.2f %.2fL%.2f %.2f" % (*project(x, 39, z + 1), *project(x, 39, z + 22)),
                mix(c, INK, 0.42),
                2,
            )
    if pattern == "ore":
        for x, y, k in [(31, 55, 8), (44, 66, 5), (62, 70, 7), (70, 54, 5), (52, 32, 6)]:
            shape += poly(
                [
                    (x - k, y),
                    (x - 2, y - k * 0.7),
                    (x + k, y - k * 0.3),
                    (x + k * 0.5, y + k * 0.65),
                    (x - k * 0.5, y + k * 0.5),
                ],
                trim,
            )
    return shape


def joinery(family, shape):
    c = WOODS.get(family, ROCKS.get(family, "#8b8e8b"))
    if shape == "slab":
        art = beam(-42, -40, 0, 84, 80, 35, c)
    elif shape == "stairs":
        art = beam(-41, -39, 0, 82, 78, 31, c) + beam(-41, -39, 31, 82, 39, 32, c)
    elif shape == "door":
        art = beam(-38, -5, 0, 76, 10, 104, c)
        for z in (13, 57, 88):
            art += beam(-37, 5, z, 74, 4, 8, mix(c, INK, 0.29))
        art += beam(18, 8, 45, 12, 7, 5, BRASS)
    elif shape == "trapdoor":
        art = beam(-42, -40, 6, 84, 80, 9, c)
        for x in (-25, 25):
            art += beam(x, -37, 15, 6, 65, 3, mix(c, INK, 0.45))
    elif shape in ("fence_post", "fence_gate", "wall"):
        thick = 24 if shape == "wall" else 11
        for z in [14, 46] if shape != "wall" else [5]:
            artpart = beam(-42, -5, z, 84, 10 if shape != "wall" else 30, 9 if shape != "wall" else 36, c)
            if z in (14, 5):
                art = artpart
            else:
                art += artpart
        for x in [-6] if shape == "fence_post" else [-42, 30]:
            art += beam(x, -thick / 2, 0, thick, thick, 72, c)
    else:
        raise KeyError(shape)
    return svg(art, c)


def furniture(kind, c, decoration):
    if kind == "chest":
        art = cube(c, "planks", 49) + beam(-41, -39, 49, 82, 78, 13, mix(c, CREAM, 0.14))
        for x in [-28, 23]:
            art += beam(x, 38, 3, 7, 2, 60, mix(c, INK, 0.55))
        art += beam(-6, 41, 32, 15, 5, 17, BRASS)
    elif kind == "bench":
        art = ""
        for x, y in [(-35, -24), (24, -24), (-35, 20), (24, 20)]:
            art += beam(x, y, 0, 10, 11, 42, c)
        art += beam(-43, -32, 39, 86, 64, 11, c)
    elif kind == "rack":
        art = beam(-35, -15, 0, 10, 13, 80, c) + beam(24, -15, 0, 10, 13, 80, c)
        for z in [12, 46, 72]:
            art += beam(-38, -13, z, 77, 11, 7, c)
    elif kind == "tower":
        art = (
            cube(c, "masonry", 57)
            + beam(-29, -27, 57, 58, 54, 13, c)
            + beam(-12, -14, 69, 24, 28, 17, darken(c))
        )
    elif kind == "board":
        art = (
            beam(-25, 0, 0, 9, 12, 65, WOOD)
            + beam(22, 0, 0, 9, 12, 65, WOOD)
            + beam(-41, -5, 32, 82, 10, 53, c)
        )
    else:
        art = cube(c, "plain", 57)
    if decoration:
        art += decoration
    return art


def darken(c):
    return mix(c, INK, 0.33)


def plant(n):
    stage = re.search(r"_(?:stage_)?([0-4])$", n)
    age = int(stage[1]) if stage else 3
    name = re.sub(r"_(?:stage_)?[0-4]$", "", n)
    tones = {
        "wheat": "#c7a55e",
        "corn": "#d7ac48",
        "carrot": "#cf8649",
        "potato": "#ba9e70",
        "papyrus": "#98a16b",
        "cotton": "#dfd9c8",
        "hemp": "#749060",
        "cornflower": "#658ec4",
        "field_poppy": "#ca604d",
        "buttercup": "#e0bb43",
        "sugar_beet": "#b28485",
        "beetroot": "#a85c77",
        "pumpkin_stem": "#b1a256",
        "berry_bush": "#b45d75",
    }
    c = tones.get(name, "#739358")
    kind = {
        "corn": "corn",
        "wheat": "grain",
        "cotton": "cotton",
        "field_poppy": "flower",
        "cornflower": "flower",
        "buttercup": "flower",
        "berry_bush": "berry",
        "papyrus": "reed",
        "hemp": "sapling",
    }.get(name, "grass")
    if age == 0:
        art = leaf(45, 83, -37, 0.76, "#708850") + leaf(48, 82, 37, 0.8, "#96ac6e")
    else:
        art = motif(kind if age >= 2 else "grass", c, BRASS)
        if kind == "grass" and age >= 2:
            root = (
                "fruit"
                if name == "pumpkin_stem"
                else ("beet" if "beet" in name else ("potato" if name == "potato" else "root"))
            )
            art += inset(motif(root, c, "#7c9659"), 39, 48, 0.46 if age == 3 else 0.36)
        height = 0.55 + 0.13 * age
        art = group(art, f"translate({50 * (1 - height)} {88 * (1 - height)}) scale({height})")
    return svg(art, c)


def banner(family, c):
    if family == "kite":
        art = (
            path("M12 44L54 8L88 39L54 76Z", coat)
            + path("M54 8L54 76L12 44Z", mix(c, "#fff2cf", 0.34))
            + line("M12 44L88 39M54 8L54 76", WOOD, 1.8)
            + line("M54 76Q55 88 68 88L75 93", darken(c), 2.8)
        )
    elif family == "sail":
        art = (
            line("M23 91L29 8", WOOD, 5)
            + path("M32 14Q49 38 84 68L27 78Q43 55 32 14Z", coat)
            + line("M33 72L73 66", mix(c, CREAM, 0.6), 3)
        )
    elif family == "bunting":
        art = (
            line("M6 24Q47 50 95 18", WOOD, 3)
            + path("M12 27L37 36L22 63Z", coat)
            + path("M40 37L66 34L55 75Z", coat)
            + path("M68 32L92 21L86 56Z", coat)
        )
    elif family == "paper_lantern":
        art = (
            line("M34 31Q30 0 50 7Q69 5 67 29", INK, 4)
            + path("M30 27L67 24Q90 47 72 75L60 83L34 81Q13 58 23 37Z", coat)
            + box(32, 23, 38, 7, wood)
            + box(33, 76, 34, 7, wood)
            + line("M30 40Q46 49 71 40M27 61Q48 70 72 58", darken(c), 1.9)
            + line("M48 83L48 94", BRASS, 3)
        )
    elif family == "wallpaper":
        art = scroll() + line("M34 41L48 32L61 42L49 53ZM42 62L54 55L64 62", mix(c, CREAM, 0.55), 2.8)
    else:
        art = (
            line("M18 93L24 10", WOOD, 5)
            + line("M18 15L82 12", WOOD, 4)
            + path("M27 16L78 14L75 68L57 62L39 76L23 70Z", coat)
            + path("M32 20L40 20L35 64L28 68Z", mix(c, CREAM, 0.37))
        )
    return svg(art, c)


def art(n):
    for prefix in ["wallpaper", "bunting", "paper_lantern", "kite", "banner", "sail"]:
        if n.startswith(prefix + "_"):
            return banner(prefix, DYES[n[len(prefix) + 1 :]])
    for family in sorted([*WOODS, *ROCKS], key=len, reverse=True):
        if n.startswith(family + "_"):
            shape = n[len(family) + 1 :]
            if shape in ("slab", "stairs", "door", "trapdoor", "fence_gate", "fence_post", "wall"):
                return joinery(family, shape)
            if shape == "planks":
                return svg(cube(WOODS[family], "planks"), WOODS[family])
            if shape in ("log", "log_tapped"):
                c = WOODS[family]
                body = path("M18 28L69 16L83 28L81 75Q51 95 20 80Z", coat) + oval(
                    50, 27, 32, 14, mix(c, CREAM, 0.5)
                )
                for r in (22, 12, 4):
                    body += oval(50, 27, r, r * 0.38, "none", darken(c), 1.8)
                body += line("M28 45L30 73M63 47L63 72", darken(c), 2.4)
                if shape == "log_tapped":
                    body += inset(motif("bucket", "#c19d68"), 41, 39, 0.40)
                return svg(body, c)
            if shape == "leaves":
                c = mix(WOODS[family], "#49814b", 0.76)
                body = cube(c, "plain", 57)
                for x, y, a in [(29, 57, -30), (49, 54, 5), (69, 64, 16), (57, 34, 58), (31, 36, 48)]:
                    body += leaf(x, y, a, 0.62, c)
                return svg(body, c)
    if n == "fence_post":
        return joinery("oak", "fence_post")
    if "_stage_" in n or re.search(r"(pumpkin_stem|berry_bush)_\d", n):
        return plant(n)
    if n.startswith("sapling_"):
        return svg(motif("sapling", mix(WOODS[n[8:]], "#4d8756", 0.65)), WOODS[n[8:]])
    if n in ROCKS:
        return svg(cube(ROCKS[n], "masonry" if n == "cobblestone" else "seams"), ROCKS[n])
    if n.endswith("_ore"):
        ore = n.removesuffix("_ore").removeprefix("deepslate_")
        c = "#51616a" if n.startswith("deepslate") else "#929491"
        return svg(cube(c, "ore"), c, ORES[ore])
    if n.startswith("pure_deepslate") or n == "cobbled_deepslate":
        c = {
            "pure_deepslate": "#55626e",
            "pure_deepslate_thin": "#64707a",
            "pure_deepslate_healthy": "#49545d",
            "pure_deepslate_fat": "#3f4856",
            "cobbled_deepslate": "#5c656b",
        }[n]
        return svg(cube(c, "masonry" if n == "cobbled_deepslate" else "seams"), c)
    if n.endswith("_block") and n[:-6] in ORES:
        c = ORES[n[:-6]]
        return svg(cube(c) + line("M21 43L49 54L78 40", mix(c, CREAM, 0.60), 2.5), c)
    return special(n)


def special(n):
    stones = {
        "dirt": "#966f4a",
        "bedrock": "#556268",
        "sand": "#d1b47e",
        "gravel": "#92908a",
        "snow": "#e2e6dd",
        "tilled_soil": "#795b42",
        "bone_block": "#d2c7a4",
        "hay_bale": "#c8a451",
        "rock_salt": "#c1aca2",
        "salt_lick": "#c6b4a4",
        "salt_block": "#d3c5bd",
        "salt_path": "#b9ae9f",
        "brimstone": "#b8a45a",
        "obsidian": "#4d495c",
        "snow_layer": "#dae0d9",
        "carpet": "#a38279",
        "pressure_plate": "#86928b",
        "button": "#8c999b",
    }
    if n in stones:
        c = stones[n]
        h = {"salt_path": 24, "snow_layer": 16, "carpet": 8, "button": 20, "pressure_plate": 10}.get(n, 72)
        body = cube(c, "masonry" if n == "bedrock" else "seams", h)
        if n == "hay_bale":
            body += line("M30 34L61 47L64 81M47 22L80 35L80 72", "#8a6445", 4)
        if n == "tilled_soil":
            for i in [-22, 0, 22]:
                body += line(
                    "M%.2f %.2fL%.2f %.2f" % (*project(i, -38, 72), *project(i, 38, 72)), "#513e32", 3
                )
        return svg(body, c)
    if n in ("water", "lava"):
        c = "#658fa6" if n == "water" else "#db7131"
        body = cube(c, "plain", 52) + line(
            "M18 41Q29 33 39 41T61 42M45 30Q56 25 68 32", mix(c, CREAM, 0.55), 3
        )
        return svg(body, c)
    if n in (
        "tall_grass",
        "sugarcane",
        "cornflower",
        "field_poppy",
        "buttercup",
        "cotton_plant",
        "hemp_plant",
    ):
        c = {
            "tall_grass": "#809a56",
            "sugarcane": "#9ba05c",
            "cornflower": "#6895cf",
            "field_poppy": "#c4564d",
            "buttercup": "#dcb74e",
            "cotton_plant": "#dfd8c6",
            "hemp_plant": "#749954",
        }[n]
        k = {"tall_grass": "grass", "sugarcane": "reed", "hemp_plant": "sapling"}.get(n, "flower")
        return svg(motif(k, c, "#cba55b"), c)
    if n == "pumpkin":
        c = "#d18a40"
        return svg(
            oval(49, 58, 37, 29, coat)
            + oval(50, 58, 20, 29, "none", darken(c), 2.6)
            + path("M46 32L49 15L60 13L55 32Z", wood),
            c,
        )
    if n in ("torch", "fire", "campfire", "campfire_unlit", "campfire_smoke"):
        flame = path("M31 56Q16 43 33 25Q37 37 45 32Q57 22 54 6Q83 24 70 46Q67 60 53 66Z", "#dd7834") + path(
            "M40 56Q35 46 48 35Q52 43 58 29Q66 48 54 58Z", "#f4cc69"
        )
        if n == "torch":
            body = (
                path("M30 90L20 85L46 37L60 43Z", wood)
                + group(flame, "translate(17 -1) scale(.76)")
                + line("M36 58L49 63", BRASS, 5)
            )
        elif n == "campfire_smoke":
            body = oval(37, 63, 23, 15, coat) + oval(54, 48, 20, 15, coat) + oval(60, 29, 13, 10, coat)
        elif n == "fire":
            body = flame
        else:
            body = beam(-42, -9, 0, 82, 18, 16, WOOD) + beam(-9, -38, 7, 18, 78, 14, darken(WOOD))
            if n == "campfire":
                body += flame
        return svg(body, "#a6aba5")
    if n in ("bed", "pet_bed", "feast_table"):
        c = "#9b5951" if n == "bed" else "#ac9266"
        body = furniture("bench", WOOD, "") + beam(-42, -32, 49, 84, 64, 11, c)
        if n == "bed":
            body += beam(-40, -31, 60, 23, 60, 6, "#ddd9c5")
        elif n == "pet_bed":
            body += beam(-42, -32, 59, 84, 7, 12, WOOD) + beam(32, -32, 59, 9, 64, 12, WOOD)
        else:
            body += inset(motif("bowl", "#d9bd87"), 23, 19, 0.57)
        return svg(body, c)
    if n in ("village_bell", "market_bell"):
        return svg(motif("bell", "#c5a263"), "#bca069" if n == "village_bell" else "#c99255")
    if n in ("blueprint_paper", "latent_print", "cyanotype_print"):
        return svg(
            motif("map", "#87a9af", "#ebd8ad"),
            {"blueprint_paper": "#b3c0aa", "latent_print": "#a8ac89", "cyanotype_print": "#6587a1"}[n],
        )
    if n in (
        "brigand_hideout_banner",
        "trophy_wall",
        "architect_plaque",
        "oak_sign",
        "construction_anchor",
        "bounty_board",
        "plot_marker",
        "site_board",
    ):
        c = {
            "brigand_hideout_banner": "#814c52",
            "trophy_wall": "#8a7760",
            "architect_plaque": "#66838a",
            "oak_sign": WOOD,
            "construction_anchor": "#ba965f",
            "bounty_board": "#94704e",
            "plot_marker": "#7f8e67",
            "site_board": "#658388",
        }[n]
        emblem = {
            "brigand_hideout_banner": "claw",
            "trophy_wall": "tooth",
            "architect_plaque": "map",
            "construction_anchor": "map",
            "bounty_board": "scroll",
            "plot_marker": "leaf",
            "site_board": "map",
        }.get(n)
        if n == "brigand_hideout_banner":
            return banner("banner", c)
        body = furniture("board", c, "")
        if emblem == "leaf":
            body += leaf(48, 53, 20, 0.73, "#aecc8c")
        elif emblem:
            body += inset(motif(emblem, c, CREAM), 32, 17, 0.38)
        else:
            body += line("M35 39L55 46M39 45L51 49", darken(c), 2)
        return svg(body, c)
    if n in ("drying_rack", "aging_rack", "commons_shelf", "ladder"):
        body = furniture("rack", WOOD, "")
        if n == "drying_rack":
            body += inset(motif("fish", STEEL), 29, 27, 0.44)
        if n == "aging_rack":
            body += inset(motif("cheese", "#d4ac68"), 40, 31, 0.42)
        if n == "commons_shelf":
            body += inset(motif("bottle", "#858f75"), 22, 29, 0.32) + inset(
                motif("bowl", "#ae7c59"), 46, 49, 0.34
            )
        return svg(body, {"drying_rack": STEEL, "aging_rack": "#d7b364"}.get(n, WOOD))
    if n == "chest" or n.endswith("_chest"):
        return svg(
            furniture(
                "chest",
                {
                    "chest": WOOD,
                    "copper_chest": "#b88563",
                    "iron_chest": "#94a5a7",
                    "diamond_chest": "#65b8b2",
                    "satori_chest": "#bc8c50",
                }[n],
                "",
            ),
            WOOD,
        )
    if n in ("cornerstone", "keystone"):
        # Tier 3 S9-1: a Great Work's Foundation Stone (a dressed block with its Plan laid on it) and a Keystone
        # (a stone with a dyed wedge set in it).
        c = "#8f8d86" if n == "cornerstone" else "#b9a27a"
        body = cube(c, "masonry")
        if n == "cornerstone":
            body += inset(motif("map", c, CREAM), 27, 18, 0.45)
        else:
            body += path("M38 22L64 15L58 44L45 47Z", INK) + path("M41 24L61 18L56 41L46 43Z", "#5b7fb4")
        return svg(body, c)
    if n in ("tent", "gate_arch"):
        if n == "tent":
            body = (
                path("M6 73L44 12L64 17L93 70L59 88Z", coat)
                + path("M6 73L44 12L58 84Z", trim)
                + path("M24 75L42 40L49 80Z", INK)
            )
        else:
            body = (
                beam(-39, -9, 0, 16, 20, 68, "#768789")
                + beam(22, -9, 0, 16, 20, 68, "#768789")
                + beam(-41, -10, 68, 81, 22, 14, "#a5a396")
                + stamp(50, 32, BRASS)
            )
        return svg(body, "#a99571", "#c9af84")
    if n in ("track", "cable", "cable_lit", "glass_pane", "iron_bars", "item_frame", "mirror", "grave"):
        if n == "track":
            body = "".join(beam(-38, y, 0, 76, 12, 7, WOOD) for y in [-36, -5, 26]) + "".join(
                beam(x, -40, 7, 6, 80, 6, STEEL) for x in [-25, 22]
            )
        elif n.startswith("cable"):
            body = motif("cable", "#b9774d", BRASS)
            if n == "cable_lit":
                body += stamp(66, 22, "#ffe8a0")
        elif n in ("glass_pane", "mirror"):
            body = path("M23 25L75 10L77 72L24 89Z", coat) + line("M31 58L59 28M48 59L67 39", CREAM, 3)
        elif n == "iron_bars":
            body = "".join(beam(x, 0, 0, 5, 6, 83, STEEL) for x in [-40, -15, 10, 35]) + "".join(
                beam(-40, 0, z, 80, 5, 5, STEEL) for z in (16, 61)
            )
        elif n == "grave":
            body = (
                path("M20 81L24 35Q26 15 50 13Q69 15 73 31L75 74Z", coat)
                + line("M34 39L59 34M37 48L58 44", darken(STEEL), 3)
                + beam(-41, -25, 0, 82, 50, 8, STEEL)
            )
        else:
            body = path("M14 26L72 9L87 69L29 89Z M25 32L36 76L75 63L64 22Z", wood)
        return svg(body, "#98b8bf" if n == "glass_pane" else STEEL)
    if n in ("windmill", "windmill_turning", "water_wheel", "water_wheel_turning"):
        turn = n.endswith("_turning")
        if n.startswith("water"):
            body = motif("wheel", "#a68358")
        else:
            # The Wind Turbine (once the Windmill), drawn as the world and the
            # dropped picture draw it (`turbine_art`): a tall slim pale mast on a
            # dark steel foot, a short nacelle, a steel collar round a warm boss and
            # three long blades with a straight leading edge, a broad root and red
            # tips. Turning, the blades are a turn on, with a wake behind each tip.
            pale = "#fffbe6"
            body = beam(-15, -11, 0, 30, 22, 7, "#70717c")
            body += path("M45.6 88L48 38L52 38L54.4 88Z", coat)
            body += box(43.5, 30.5, 13, 7, mix(STEEL, pale, 0.45), 2.5)
            spin = 20 if turn else 0
            for k in range(3):
                body += group(
                    path("M48.4 29Q48.2 14 49 3.2Q50.4 1.4 51.6 3.6Q53.4 15 55.4 25Q55 29.5 51.8 30Z", pale)
                    + path("M48.9 11.2L49 3.2Q50.4 1.4 51.6 3.6L52.9 11.2Z", "#bd4625", "#6e2a18", 1.0),
                    f"rotate({k * 120 + spin} 50 34)",
                )
            body += oval(50, 34, 5.6, 5.6, "#d3dad7")
            body += oval(50, 34, 2.4, 2.4, "#fff0c9", INK, 1.0)
            if turn:
                body += line("M70 6Q80 12 83 23M17 58Q10 50 10 39", "#7fc4e6", 3)
            return svg(body, mix(STEEL, pale, 0.55))
        if turn:
            body += line("M11 35Q12 24 21 18M79 73L87 61", BRASS, 3)
        return svg(body, "#d6c6a4")
    return machine(n)


def machine(n):
    # The silhouette is the casing, the attachment is the working part.
    recipes = {
        "crafting_table": ("bench", WOOD, "grid"),
        "drafting_table": ("bench", "#b49a73", "plan"),
        "repair_bench": ("bench", "#916d50", "hammer"),
        "sawmill": ("bench", WOOD, "saw"),
        "stone_mill": ("bench", "#85938e", "millstone"),
        "mill": ("bench", "#a99570", "millstone"),
        "furnace": ("tower", "#7b8687", "oven"),
        "furnace_lit": ("tower", "#8b8c83", "firebox"),
        "oven": ("tower", "#af8067", "oven"),
        "bloomery": ("tower", "#896e62", "bellows"),
        "steam_generator": ("tower", "#768582", "pipes"),
        "steam_generator_lit": ("tower", "#8c8270", "hotpipes"),
        "vendor_block": ("case", "#99754e", "coin"),
        "auction_block": ("bench", "#906c4a", "gavel"),
        "bazaar_block": ("case", "#96865a", "awning"),
        "tip_jar": ("bench", "#af875c", "jar"),
        "salt_lamp": ("case", "#b9a399", "light"),
        "electric_lamp": ("case", "#657477", "bulb"),
        "electric_lamp_lit": ("case", "#8b8769", "light"),
        "signal_lamp": ("tower", "#586f70", "signal"),
        "gas_works": ("tower", "#8d989c", "pipes"),
        "bee_hive": ("case", "#bd9b59", "hive"),
        "hand_crank": ("case", "#87908a", "crank"),
        "lever": ("bench", "#74817b", "lever"),
        "battery": ("case", "#77887b", "charge"),
        "beam_sensor": ("case", "#778e92", "beam"),
        "motion_sensor": ("case", "#82918d", "eye"),
        "logic_gate": ("bench", "#6e8980", "circuit"),
        "composter": ("case", "#8b7852", "leaves"),
        "blasting_keg": ("case", "#a87656", "fuse"),
        "plunger_detonator": ("case", "#9d7456", "plunger"),
        "hopper": ("bench", "#768587", "funnel"),
        "piston": ("case", "#9b9484", "piston"),
        "piston_head": ("bench", "#a18e70", "piston"),
        "sticky_piston": ("case", "#7c9072", "piston"),
        "dispenser": ("case", "#939890", "shoot"),
        "dropper": ("case", "#82928f", "drop"),
        "commons_stone": ("tower", "#88928c", "commons"),
    }
    base, c, part = recipes[n]
    body = furniture(base, c, "")
    if part in ("oven", "firebox", "bellows"):
        body += path("M26 69L27 50Q36 39 48 53L48 77Z", INK)
        if part == "firebox" or part == "bellows":
            body += path("M31 66L34 55L39 61L43 54L44 70Z", "#edac52")
        if part == "bellows":
            body += inset(motif("bottle", WOOD), 57, 42, 0.35)
    elif part in ("grid", "plan"):
        body += (
            inset(motif("map", c, CREAM), 25, 22, 0.55)
            if part == "plan"
            else line("M24 46L53 32M38 53L66 39M32 32L69 46", darken(c), 2.5)
        )
    elif part in ("saw", "millstone"):
        body += (
            cog(54, 38, 22, steel)
            if part == "saw"
            else oval(52, 40, 29, 12, steel) + oval(52, 36, 28, 10, "#bdc0b0") + oval(52, 36, 5, 3, INK)
        )
    elif part in ("lever", "crank", "plunger", "hammer", "gavel"):
        body += line("M45 52L57 25", INK, 7) + line("M46 51L57 26", BRASS, 4)
        if part in ("gavel", "hammer", "plunger"):
            body += group(box(37, 16, 35, 12, wood if part != "hammer" else steel), "rotate(16 55 24)")
        else:
            body += oval(60, 24, 8, 6, wood)
    elif part in ("light", "bulb", "signal", "eye", "beam"):
        tone = {
            "light": "#f4c873",
            "signal": "#d78f54",
            "bulb": "#81969a",
            "eye": "#8eafa4",
            "beam": "#a1c3ca",
        }[part]
        body += oval(40, 54, 14, 12, INK) + oval(40, 53, 10, 9, tone) + oval(37, 49, 3, 2, CREAM)
        if part == "signal":
            body += beam(-20, -15, 83, 40, 30, 7, "#526165")
    elif part in ("jar", "leaves", "hive"):
        if part == "jar":
            body += inset(motif("jar", "#aab599", BRASS), 28, 5, 0.55)
        elif part == "leaves":
            body += leaf(46, 40, -32, 0.8, "#72975c") + leaf(51, 40, 32, 0.75, "#83a064")
        else:
            body += line("M24 48L50 57M25 56L49 65", darken(c), 3) + oval(38, 65, 5, 4, INK)
    elif part == "funnel":
        body += path("M17 27L70 18L87 30L57 61L48 76L39 72L38 53Z", steel) + oval(52, 27, 33, 9, INK)
    elif part in ("piston", "pipes", "hotpipes", "fuse", "charge"):
        if part == "piston":
            body += beam(-16, -16, 57, 32, 32, 17, STEEL) + beam(-38, -32, 74, 76, 64, 9, c)
        elif part in ("pipes", "hotpipes"):
            body += line("M26 46L26 22L43 19L43 36", INK, 8) + line("M26 45L26 22L43 20L43 36", BRASS, 5)
            if part == "hotpipes":
                body += stamp(43, 62, "#edb46e")
        elif part == "charge":
            body += (
                beam(-25, -19, 57, 13, 14, 9, BRASS)
                + beam(17, 15, 57, 13, 14, 9, STEEL)
                + path("M43 49L31 65L39 64L37 76L49 58L42 59Z", CREAM)
            )
        else:
            body += line("M53 38Q37 16 58 12", INK, 4) + line("M23 54L52 65L82 48", BRASS, 5)
    elif part in ("drop", "shoot"):
        body += oval(39, 58, 12, 11, INK) + path(
            "M32 53L45 56L40 65Z" if part == "drop" else "M34 59L43 52L45 63Z", "#b2baae"
        )
    elif part == "awning":
        body += beam(-46, -43, 58, 92, 86, 7, "#638576") + line("M19 40L49 50L78 39", CREAM, 4)
    elif part == "coin":
        body += oval(40, 58, 10, 12, BRASS) + line("M40 52L40 65", CREAM, 2)
    elif part == "commons":
        body += path("M28 64L38 50L44 58L49 55L53 70Z", BRASS)
    elif part == "circuit":
        body += (
            line("M25 52L40 44L54 49L71 39", BRASS, 3) + oval(38, 40, 5, 4, INK) + oval(66, 39, 4, 4, BRASS)
        )
    return svg(body, c)
