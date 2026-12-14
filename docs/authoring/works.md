# Authoring a Great Work

A Great Work is a large shared build that a Place raises in stages and that gives the Place a lasting gift. Each
Work is data: one JSON definition plus a bundled Plan for each stage that is built. This guide is the checklist for
adding one. It is written so a careful reader (or a weaker model) can add a Work without reading the engine.

Four Works exist: **the Lighthouse** (id 1), **the Station** (2), **the Library** (3) and **the Aqueduct** (4). The design is
Spec W (`docs/superpowers/specs/2026-11-15-living-world-tier3-works-and-blimp.md`, §3 and §4); this guide follows
the code where the two differ.

**What a definition can and cannot change.** A definition chooses the name, the site's height and clear ring, the
footprint, the stages and their Plans, the four step kinds in any order the lint allows, the socket, lamp and plaque
cells, and the two gift sizes. It cannot add a new kind of step, a new kind of site, a new gift or a new block: each
of those is Rust code, a spec change and its own tests. The gifts are `QuietNights` (the Lighthouse's),
`Junction` (the Station's), `Shelf` (the Library's) and `Irrigation` (the Aqueduct's). The only site kind is `HighGround`.

## 1. The annotated definition

The Lighthouse, `game/engine/assets/works/lighthouse.json`:

```
{
  "id": 1,                                   // u8, append-only, never reused. 1 to 4 are taken. Joiners are told of
                                             // ids 1 to 4 only (PlaceView.works has four slots, id - 1), so a
                                             // fifth Work needs a wider view and a protocol bump.
  "name": "The Lighthouse",                  // player text: no money word, never "safe" (works_lint)
  "needs_stage": "Town",                     // the only value: a Work is begun in a Town
  "site": { "kind": "HighGround",            // the only site kind
            "min_height_above_sea": 12,      // the stone's layer at least this far above sea level
            "clear_radius": 6 },             // the ring of columns round the footprint that must be clear
                                             // ("needs_always_on": true, the Library's alone: begun only in a world
                                             // that stays on without its owner, on a Keep or a dedicated
                                             // server. It gates the choice, never a Work already there.)
  "footprint": [13, 13],                     // x and z, centred on the stone
  "height": 40,                              // layers from the stone's own layer up that must be clear
  "stages": [                                // in order; one is under way at a time
    { "name": "Footing",                     // player text; the thanks part reads "the footing"
      "plan": "lighthouse_footing",          // a name in STAGE_PLAN_SOURCES (section 3)
      "offset": [-6, 0, -6],                 // where the Plan's (0,0,0) cell stands, relative to the stone
      "steps": [{ "kind": "Build" }] },      // a stage with a Plan has exactly one Build step
    { "name": "Tower", "plan": "lighthouse_tower", "offset": [-6, 8, -6],
      "steps": [ { "kind": "Build" },
                 { "kind": "Keystones", "count": 4,                       // a Work has at most one Keystones step
                   "sockets": [[0,19,-4],[4,19,0],[0,19,4],[-4,19,0]] } ] },   // AIR in the Plan, distinct, at most 8
    { "name": "Garden",                      // a stage with no Plan and no Build step
      "steps": [{ "kind": "Grown", "kinds": 3, "cells": 24 }] },   // living kinds over ring columns
    { "name": "Lamp room", "plan": "lighthouse_lamp", "offset": [-6, 32, -6],
      "steps": [{ "kind": "Build" }, { "kind": "Raise", "hands": 4 }] }   // hands 1 to 8
  ],
  "lamp": [0, 34, 0],                        // the cell the Raise writes a Lantern into: AIR in every stage Plan,
                                             // with a solid block under it in the finished Plans
  "plaque": [0, 1, 4],                       // the cell the Raise writes the Work Plaque into: the same rules
  "gift_lesser": { "kind": "QuietNights", "extra_chunks": 3, "beam_blocks": 128 },
  "gift_full":   { "kind": "QuietNights", "extra_chunks": 6, "beam_blocks": 256 }
}
```

Every cell (`offset`, `sockets`, `lamp`, `plaque`) is relative to the Foundation Stone: x and z across the
footprint, y up from the stone's own layer. JSON has no comments: the comments above are for this page only.

**The four step kinds**, as built:

| Step | Completes when | Who counts |
|---|---|---|
| `Build` | the stage's Plan stands cell for cell, however the cells got there (a stage build started at the Cornerstone, or by hand) | "Laid the <stage>": a participant who laid at least 32 of its cells, or who started the stage build |
| `Keystones` | `count` sockets hold a Keystone, each set by a different person, or by a villager's hand once someone has set one | "Set a keystone": each person who set one |
| `Grown` | at least `kinds` living kinds over at least `cells` ring columns, grown since the step began (growth only: a placed leaf does not count) | "Grew the garden": a planter of at least 4 counted columns |
| `Raise` | people holding Use on the Cornerstone within 12 blocks, plus ready villager hands, reach `hands`, with at least one person holding | "At the raising": each holder who is one of the place's people |

**Two sizes.** A Work raised with fewer than two different people among the Keystone setters and the Raise holders,
or with more than half of either step in villager hands, is the **lesser** Work and gets `gift_lesser`; otherwise it
is the **full** Work and gets `gift_full`. Villager hands come one per living day of the place, never the last one a
step needs.

**The gift.** Each kind reads its own numbers and the lint refuses any other: `QuietNights` `extra_chunks` and
`beam_blocks`, `Junction` `extra_arches`, `Irrigation` `reach_chunks`, `Shelf` `drawings` (16 then 64). A gift stops when
the place goes quiet (`raise::live_gift`). The Library's only narrows, so it is read with `works::library::standing`,
which gives the room and whether the place is alive.

For the Lighthouse, `extra_chunks` is how far past the place's edge quiet nights reach (full 6: 21 x 21 chunk columns with
the 9 x 9 place; lesser 3: 15 x 15). `beam_blocks` caps the night signal in the Lighthouse glass (full 256 blocks,
lesser 128), subject to ordinary fog, draw distance and sight lines. The signal draws on the exposed outer
faces of the lamp room Plan around `lamp`. If you change the glazing or move the lamp, check the four
approaches in `lighthouse_light::tests` and adjust the panes in `lighthouse_light.rs` to match. Other Works
do not get a light by setting this field.

## 2. The places to touch, in order

1. **The definition** (REQUIRED). `game/engine/assets/works/<name>.json`, as in section 1. A field the build does not
   know fails `works_lint` (a round trip through `WorkDef` must keep every key); do not add one hoping it is read.
2. **`WORK_SOURCES`** (REQUIRED). One line in `game/engine/src/works/def.rs`:
   `("<name>", include_str!("../../assets/works/<name>.json"))`. A file not listed here is never loaded.
3. **The stage Plans** (REQUIRED for every stage with a `plan`). `game/engine/assets/works/<name>_<stage>.plan.json`,
   in the bundled Plan form (`plan_registry::BundledPlan`, the same JSON as `assets/registered_plans/`), listed in
   `STAGE_PLAN_SOURCES` in `works/def.rs`. **Never** list them in the village registry: village procgen would
   sample a Work stage. Each Plan is at most 32 on every side. Sockets, the lamp and the plaque are AIR in every
   stage Plan. The Lighthouse's Plans are made by a committed generator (`works::lighthouse_gen`, the ignored test
   `regenerate_lighthouse_plans`) and pinned by `the_lighthouse_plans_match_their_generator`; a hand-written Plan
   is fine, but if you add a generator, pin it the same way.
4. **The player guide** (REQUIRED). A section in `docs/player-guide/great-works.md` saying what the Work asks and
   gives, to the code. Never "safe"; say what the gift does ("quiet nights reach further").
5. **Spec W** (REQUIRED). The Work's row in §3.7 and an "As built" note.
6. **The checks** (section 5).

There is no recipe, block or packet to add for a new Work: the Cornerstone lists every definition and field 69 stores a
Work by its `id`. But a released build that does not know the id would drop every Work in the world, so a new id needs a
save layout revision (`save_format::SAVE_LAYOUT_REVISION`) unless the current one is still unreleased.

## 3. What the lint checks

`game/engine/src/test_integration/works_lint.rs` (run by `check.sh` through `cargo test --lib`). Each check has a
`works_lint_fails_*` test that hands it a bad fixture. It fails:

- an unknown field, at any depth;
- an unknown step kind, or a block in a stage Plan that is unknown or never an item (the Work Plaque, the Ribbon);
- a stage whose Build step and Plan do not go together (a Build step exactly when it has a Plan), or a Plan that is
  not bundled, or over 32 on a side;
- `hands` outside 1 to 8; more than 8 sockets; fewer sockets than Keystones; a socket marked twice (in one step or
  two); a second Keystones step; a socket outside its stage's volume or not AIR in its Plan;
- a lamp or plaque cell filled by a stage Plan, or with no support under it in the finished Plans (the Lantern
  would drop at the next support pass, which is why the Lighthouse's lamp room has a cobblestone plinth);
- a missing gift size (both `gift_lesser` and `gift_full` are required), a gift kind on the wrong Work, or a number that
  is not its kind's own;
- `needs_always_on` anywhere but on the Library;
- a money word, or "safe", in the Work's name or a stage name;
- `Stamp::now` or `current_owner_pubkey` named in code under `works/` (a Work reads a persona only through
  `persona_bound::Stamp::at`).

Separately, a saved Work row is refused when it is read (`works::state`'s row check, through
`works::def::fits_world`) if the Work's reach (the stone, every stage Plan and its anchor, the sockets, the lamp,
the plaque and the site with its ring) would fall outside the world's height or `i32` columns; the site rule's
"room above" check refuses such a pick before it is made.

## 4. Rules a definition must respect (the red lines)

- **No number about a person.** A step counts people only to decide the step. The plaque lists deeds as names, with
  no number; the working figures (cells laid, columns planted) are never shown or sent. Do not write a stage name
  or any text that implies a score, a rank or a "most".
- **Nothing convertible.** No money word anywhere; a Work Plaque and a Ribbon are never items.
- **Never "safe".** The gift is "quiet nights reach further".
- **Joiners.** A signed-in joined player does what a player at the host's screen does: place the Foundation Stone, set a
  Keystone, lay cells, hold the Raise and, as one of the place's people, choose the Work and start a stage build. A
  dedicated server raises a Work with no local seat at all, so write player text that never sends anyone to a host's
  screen. A stage's Plan may need at most 32 kinds of block (`works_wire::MAX_QUOTE`, pinned by a test).

## 5. Finish: run the checks

```
cargo test --lib works_lint
cargo test --lib works_
```

Both green before you commit. Then `./check.sh` at the repo root.

## 6. Where to read more

- Spec W §3 (the Work, as built per step), §4 (deeds, the plaque, thanks), §7 (known limits).
- Spec 05 §16.13, the rules at a glance.
- `docs/player-guide/great-works.md`, what a player is told.
