# Colour in the west grove

Use the stock textures. Run these from `game/engine`, one at a time through
the local build wrapper where present. The first command needs no GPU.
The second needs a GPU and a **new** output directory under a private
location. It creates its own disposable Millrace Crossing.

```sh
cargo test --lib canopy -- --test-threads=1
AXENSTAX_CANOPY_SHOTS="$HOME/millrace-grove" cargo test --lib game_harness_millrace_canopy_shots -- --ignored --nocapture
```

The CPU checks cover every tick of a cycle, visitors, edited and animated
tiles, Workshop designs, both leaf meshes, the baseline shader validator and
a placed hedge through eviction, a wire round trip and a real save and reopen.

## What to compare

The 24 images share a fixed 1280 × 720 view across the landing. Only the
visual fixture advances world age between a pair. The sun and weather stay
fixed and reduced motion is on. For both `high` and `low` do the following.

1. Compare `day-summer` with `day-autumn`. The dark oak catches copper
   towards the light, with green in the shade. Check the bark, water and
   grass for colour leaks. Look for holes and bright outlines against water.
2. Look at `day-winter` and `day-spring`. The trees should keep their
   silhouettes and texture. Check for a cool, quiet winter and a brighter
   spring without glowing leaves.
3. Compare the summer and autumn pairs at `dusk`, `night` and in `rain`.
   Keep deep shadow legible, with the same light direction, cloud cover
   and rain across each pair. The two detail settings have different
   cut-outs and lighting, so judge the pairs within each setting.
4. Compare `placed-summer` and `placed-autumn` against the daylight pair.
   The same dark oak block facing the camera now carries the placed bit.
   It should stay green while its neighbours turn. The test counts warmer
   samples on that face, allowing changing leaves behind transparent holes.

For a live check, pass a hedge and a natural crown on a slow turn. Look
through a doorway as well as beside the tree. Colour should stay on the
leaves as the eye moves. Revisit in split screen or with a guest, then
change a leaf tile in a pack and check that only the untouched stock
species continue to turn. The stills cannot test motion or device cost.
