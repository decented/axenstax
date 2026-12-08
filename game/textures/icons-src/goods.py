"""Material and equipment recipes. Unknown subjects need an authored recipe."""

import re
from drawing import (
    BRASS,
    CREAM,
    INK,
    STEEL,
    WOOD,
    box,
    coat,
    group,
    leaf,
    line,
    mix,
    oval,
    path,
    stamp,
    steel,
    svg,
    trim,
    wood,
)
from motifs import motif
import blocks


def snake(n):
    return re.sub(r"(?<!^)(?=[A-Z])", "_", n).lower()


def utility(k, c):
    if k == "bow":
        return (
            path("M15 88Q55 68 68 44Q78 27 78 9Q84 20 78 41Q68 70 25 87Z", wood)
            + line("M17 88L78 10", "#bab79f", 2)
            + line("M52 65L62 54", BRASS, 5)
        )
    if k == "fishing_rod":
        return (
            path("M17 91L12 86Q42 43 77 9L82 11Q49 51 22 90Z", wood)
            + line("M80 12Q82 32 76 56", STEEL, 1.8)
            + oval(76, 59, 4, 6, "#c56c4a")
            + oval(32, 75, 8, 8, steel)
            + oval(32, 75, 3, 3, INK)
        )
    if k == "slingshot":
        return (
            path("M36 89L31 85L39 52Q34 45 21 30L21 19L30 17L46 38L67 13L76 19L62 43L49 53L44 86Z", wood)
            + line("M25 22Q50 57 72 18", darkleather, 5)
            + line("M44 47L55 43", BRASS, 5)
        )
    if k == "shears":
        return (
            path("M35 65L79 9L75 31L46 71Z", steel)
            + path("M57 69L25 12L29 38L48 73Z", steel)
            + oval(32, 75, 11, 14, wood)
            + oval(32, 75, 6, 9, INK)
            + oval(60, 78, 11, 13, wood)
            + oval(60, 78, 6, 8, INK)
            + oval(46, 54, 4, 4, BRASS)
        )
    if k == "flint_and_steel":
        return (
            path("M13 59L26 39L45 41L47 54L31 67L59 78L77 62L80 72L62 89L29 78Z", steel)
            + path("M40 21L63 10L82 22L73 41L44 44L35 34Z", coat)
            + line("M42 26L59 17", CREAM, 2)
        )
    if k == "eraser":
        return (
            path("M9 58L59 19L85 29L93 43L43 84L16 76Z", coat)
            + path("M27 44L47 30L75 51L57 68Z", trim)
            + line("M14 59L41 73L88 38", mix(c, CREAM, 0.38), 2)
        )
    if k == "drafting_stamp":
        return (
            path("M15 65L63 45L86 58L85 73L39 92L14 79Z", wood)
            + path("M43 53L43 37Q31 33 37 21Q49 4 63 14Q73 25 58 37L61 52L53 60Z", coat)
            + line("M20 74L39 81L81 65", BRASS, 3)
        )
    if k == "shield":
        return (
            path("M17 24L50 9L84 21L78 60Q70 79 50 93Q28 80 20 63Z", steel)
            + path("M24 29L50 17L76 26L71 58Q66 75 50 85Q32 72 27 58Z", wood)
            + line("M38 27L41 71M59 24L58 73", darkleather, 2)
            + oval(50, 48, 11, 12, steel)
            + oval(47, 44, 3, 3, CREAM)
        )
    if k == "spyglass":
        return group(
            box(14, 42, 65, 18, trim, 3)
            + box(54, 37, 30, 28, coat, 3)
            + box(11, 44, 17, 15, wood)
            + oval(83, 50, 7, 15, trim)
            + oval(84, 50, 4, 11, "#79bec8")
            + line("M32 46L51 46", CREAM, 2),
            "rotate(-34 50 50)",
        )
    if k == "grappling_hook":
        # Tier 3 S8g: a steel three-prong hook on a shank, a coil of rope and a brass reel.
        return (
            line("M30 72Q14 60 22 44Q30 30 46 38Q58 46 50 58Q42 68 30 62", "#b59a6a", 5)
            + line("M30 72Q14 60 22 44Q30 30 46 38", "#8c7148", 1.6)
            + oval(62, 70, 15, 15, trim)
            + oval(62, 70, 7, 7, BRASS)
            + path("M60 56L70 20L76 21L66 57Z", steel)
            + line("M73 22Q86 20 86 34", "#c0ced0", 5)
            + line("M73 22Q60 13 54 24", "#c0ced0", 5)
            + line("M73 22L74 6", "#c0ced0", 5)
            + oval(73, 22, 4, 4, INK)
        )
    if k == "hoe":
        return (
            path("M15 92L9 86L62 25L69 29Z", wood)
            + path("M47 23L58 13Q69 19 83 25L85 43L77 50L75 34L58 28Z", coat)
            + line("M52 22L60 17L78 27", CREAM, 2.2)
            + oval(63, 26, 3, 3, BRASS)
        )
    if k == "bellows":
        return (
            path("M9 83L24 53Q29 29 60 21L76 13L82 19L73 34Q67 63 37 72L17 90Z", wood)
            + path("M25 62Q28 39 58 28L68 35Q57 58 34 66Z", coat)
            + line("M33 54L48 59M40 43L57 47M48 34L63 39", darkleather, 2)
        )
    if k == "cart":
        return (
            path("M7 37L61 23L91 36L84 64L38 78L15 64Z", coat)
            + path("M12 37L62 26L84 36L38 52Z", darkleather)
            + line("M14 39L38 56L85 39", CREAM, 2.5)
            + oval(29, 72, 8, 9, steel)
            + oval(72, 67, 8, 9, steel)
        )
    if k == "whistle":
        return (
            path("M11 61L49 26L71 23Q92 26 88 47L65 66Q51 75 40 62L22 78Z", trim)
            + path("M46 34L58 28L68 32L55 42Z", INK)
            + oval(72, 47, 6, 8, darken(c))
        )
    raise KeyError(k)


darkleather = "#654b3a"


def darken(c):
    return mix(c, INK, 0.4)


def material(n):
    stations = {
        "BountyBoardItem": "bounty_board",
        "TipJarItem": "tip_jar",
        "RepairBenchItem": "repair_bench",
        "PlotMarkerItem": "plot_marker",
        "MarketBellItem": "market_bell",
        "AuctionBlockItem": "auction_block",
        "BazaarBlockItem": "bazaar_block",
    }
    if n in stations:
        return blocks.art(stations[n])
    if n == "PurpleBanner":
        return blocks.banner("banner", blocks.DYES["purple"])
    if n.endswith("Dye"):
        c = blocks.DYES[snake(n[:-3])]
        return svg(motif("dye", c, c), "#baa37b", c)
    if n.endswith("Sapling"):
        return blocks.art("sapling_" + snake(n[:-7]))
    if n.endswith("Seeds"):
        colours = {
            "Wheat": "#b29a51",
            "Corn": "#d9aa43",
            "Cotton": "#d4c4a6",
            "Hemp": "#739354",
            "SugarBeet": "#d5bf95",
            "Beetroot": "#aa7380",
            "Cornflower": "#7498bb",
            "FieldPoppy": "#b36652",
            "Buttercup": "#d8b352",
        }
        c = colours[n[:-5]]
        return svg(motif("seeds", c, c), "#aa9270", c)
    if n.startswith(("Seasoned", "SaltCured")) and n != "SeasonedLog":
        cured = n.startswith("SaltCured")
        base = n.removeprefix("Seasoned").removeprefix("SaltCured")
        if cured:
            base = "Raw" + base
        if base == "Bread":
            body = motif("pancakes", "#be824c")
            col = "#bc8248"
        else:
            col, k = food_profile(base)
            body = motif(k, col, "#dfb88e")
        detail = (
            stamp(71, 70, CREAM) + stamp(78, 62, CREAM) + stamp(65, 77, CREAM)
            if cured
            else leaf(66, 73, 24, 0.48, "#85a05c") + leaf(69, 74, 62, 0.42, "#719050")
        )
        return svg(body + detail, col, "#a1825a")
    if n.startswith(("Raw", "Cooked", "Baked")) and n != "RawIron":
        c, k = food_profile(n)
        return svg(motif(k, c, "#ddb995"), c)
    if n.endswith("Cart"):
        c = {"WoodCart": WOOD, "IronCart": STEEL, "DiamondCart": "#61b9b6"}[n]
        return svg(utility("cart", c), c)
    if n == "Bellows":
        return svg(utility("bellows", "#a07050"), "#986544")
    if n == "RecallWhistle":
        return svg(utility("whistle", BRASS), BRASS)
    if n in ("BrigandChieftainTrophy", "MagnesiumFirestarter"):
        if n == "MagnesiumFirestarter":
            return svg(utility("flint_and_steel", STEEL), STEEL)
        return svg(
            path("M12 71L21 34L37 48L50 16L62 47L81 31L87 65L48 84Z", coat)
            + line("M19 64L48 74L81 60", CREAM, 3)
            + stamp(50, 54, "#a8614d"),
            BRASS,
        )
    if n in ("Wheat", "Corn", "Cotton", "PapyrusReed", "HempFibre"):
        k, c = {
            "Wheat": ("grain", "#c8a44e"),
            "Corn": ("corn", "#d3a94b"),
            "Cotton": ("cotton", "#e4ded1"),
            "PapyrusReed": ("reed", "#94a16b"),
            "HempFibre": ("fibre", "#b8a37e"),
        }[n]
        return svg(motif(k, c, "#a58748"), c)
    if n == "PumpkinFood":
        return blocks.special("pumpkin")
    if n == "Pancakes":
        return svg(motif("pancakes", "#c99857"), "#c99857", "#b47b45")
    if n in (
        "Stew",
        "BeetrootSoup",
        "NostrichCustard",
        "NostrichOmelette",
        "RoyalPavlova",
        "BerryPie",
        "PumpkinPie",
        "Cake",
        "Cookie",
        "SweetBread",
        "LoadedBakedPotato",
    ):
        k, c, a = {
            "Stew": ("stew", "#b27a4f", "#a38561"),
            "BeetrootSoup": ("stew", "#af5265", "#8a6453"),
            "NostrichCustard": ("custard", "#debe79", "#97a0a7"),
            "NostrichOmelette": ("omelette", "#dab75c", "#7f9859"),
            "RoyalPavlova": ("cake", "#dfd4ba", "#9a669a"),
            "BerryPie": ("pie", "#ac6174", "#d2a364"),
            "PumpkinPie": ("pie", "#c88345", "#dbb678"),
            "Cake": ("cake", "#d2ac83", "#f0dec1"),
            "Cookie": ("cookie", "#bc8b54", "#6e513d"),
            "SweetBread": ("pancakes", "#c99459", "#dfbf83"),
            "LoadedBakedPotato": ("potato", "#bf955e", "#759654"),
        }[n]
        extra = (leaf(65, 54, 28, 0.45, "#84a05e") + stamp(53, 51, CREAM)) if n == "LoadedBakedPotato" else ""
        return svg(motif(k, c, a) + extra, c, a)
    k, c, a = PROFILES[n]
    return svg(motif(k, c, a), c, a)


def food_profile(n):
    t = n.removeprefix("Cooked").removeprefix("Raw").removeprefix("Baked")
    c, k = {
        "Beef": ("#a85a55", "steak"),
        "Porkchop": ("#cb8a7e", "chop"),
        "Chicken": ("#ceaa8b", "poultry"),
        "Mutton": ("#a96e6c", "chop"),
        "Rabbit": ("#b78e7d", "rabbit"),
        "NostrichMeat": ("#945d75", "steak"),
        "Fish": ("#76a0a3", "fish"),
        "Corn": ("#d5a04b", "corn"),
        "Potato": ("#b89467", "potato"),
        "Carrot": ("#cc8449", "root"),
    }[t]
    if n.startswith(("Cooked", "Baked")):
        c = mix(c, "#ad7846", 0.62)
    return c, k


PROFILES = {}


def recipe(kind, rows, accent=BRASS):
    for name, colour in rows.items():
        PROFILES[name] = (kind, colour, accent)


recipe("twig", dict(Stick=WOOD))
recipe("hide", dict(Leather="#ad7950", RabbitHide="#c8ad87", Rubber="#735744"))
recipe("feather", dict(Feather="#c5c8b9", NostrichFeather="#a77bb3"))
recipe("ball", dict(Wool="#d4d1c3", RubberBall="#aa6d55", Dough="#d5b486", CatTreat="#b58b59"))
recipe("bone", dict(Bone="#d9cbb1"))
recipe("string", dict(String="#cdc8ae"))
recipe(
    "powder",
    dict(
        Bonemeal="#c6c7b1",
        Sugar="#e0dccc",
        Flour="#d8c6a2",
        Salt="#e1ded0",
        Saltpetre="#b6beb0",
        BlackPowder="#565657",
        Fertiliser="#a38d6a",
        Compost="#827255",
    ),
)
recipe(
    "nugget",
    dict(
        Coal="#484d4c",
        RawIron="#a18877",
        Diamond="#60b9b9",
        Flint="#667579",
        Copper="#b77953",
        Tin="#a0ada9",
        Sulphur="#cab259",
        Amethyst="#9074a8",
        Magnesium="#a9b6af",
    ),
)
recipe("ingot", dict(CopperIngot="#b97e56", TinIngot="#b8c5c2", BronzeIngot="#ac9064"))
recipe("arrow", dict(Arrow="#a5afb2", NostrichArrow="#a481b4"))
recipe("root", dict(Carrot="#d78a48"))
recipe("potato", dict(Potato="#bd9a6c"))
recipe("sheet", dict(PapyrusSheet="#d2c294"))
recipe("bucket", dict(Bucket="#71868a", MilkBucket="#f0e8cc", WaterBucket="#74aab7", LavaBucket="#e49b45"))
recipe("egg", dict(Egg="#dfcfac", NostrichEgg="#9a87aa"))
recipe("bottle", dict(Cream="#e4d2a6", HoneyBottle="#d9ad52", InkSac="#504a64", GlowInk="#77b6b6"))
recipe("butter", dict(Butter="#dcb96c"))
recipe("cheese", dict(Cheese="#d4a75b"))
recipe("bowl", dict(Bowl="#976e4b"), WOOD)
recipe("beet", dict(SugarBeet="#d8bc9d", Beetroot="#a46578"))
recipe("berry", dict(Berries="#a05368", GlowBerry="#e6ae55"))
recipe("honeycomb", dict(Honeycomb="#d3a44a"))
recipe("jar", dict(Honey="#d1a44e"))
recipe("stinger", dict(BeeStinger="#996c40"))
recipe("cable", dict(CopperCable="#c58c65"))
recipe("rope", dict(Rope="#ba9d6a"))
recipe("sparkler", dict(Sparkler="#b3b9a9"), "#e9c476")
recipe("flare", dict(Flare="#b86c56"))
recipe("lead", dict(Lead="#a78260"))
recipe("cloth", dict(Cloth="#99a5a1"))
recipe("canvas", dict(Canvas="#c5b695"))
recipe("envelope", dict(BlimpEnvelope="#e4dcc4"))
recipe("tooth", dict(SharkTooth="#d9c8a7"))
recipe("claw", dict(CrabClaw="#bc7654", ReachClaw="#84a4ad"))
