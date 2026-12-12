# The walk back from the quarry

Start a fresh [Millrace Crossing](../player-guide/millrace-crossing.md).
Keep the bridge and the old pier broken. Try an evening with a small screen
and sound off. On a separate visit use a 4:3 display in the rain.

1. At spawn, check the river shows through the torn boards. The cart,
   shelter, wheel and steep gable should still draw the eye first.
2. Walk round the west bank, open the spring and collect the mill’s first
   cobblestone. With no directions, can someone find their way home?
3. For a deliberate check, climb out past the loading bay. Walk under the
   slate with the pool on your right. Look for the bothy light before you
   pass the broken pillars. Follow the bend home without jumping again.
4. Go back with a companion. Check there is room to stand side by side
   under cover. Open a hole in one half, save and return. In rain, stand
   beneath each half in turn. The opening should still be there.

The walk is optional. Note any awkward turn, misleading light or place where
the player had to jump. Keep observations about the layout only.

## Repeatable comparisons

Run one command at a time from `game/engine` through the local build wrapper
where installed. The second needs a GPU and an unused private output path.

```sh
cargo test --lib millrace::tests -- --test-threads=1
AXENSTAX_VALLEY_SHOTS="$HOME/millrace-walk" cargo test --lib game_harness_millrace_shots -- --ignored --nocapture
```

Compare `01-arrival` with the previous build. Then compare `07a-quarry-walk`
with `07c-quarry-walk-night` and `07b-bothy-bend` with `07d-bothy-bend-night`.
These are matching 16:9 views with the mill running. The 4:3 checks use
camera projection and rays. The shots leave actual controls, rain transitions
and unprompted navigation to the walk above.

## Sky from the quarry

From `game/engine` with a GPU and a fresh output directory name, run the
following through the local build wrapper where installed.

```sh
AXENSTAX_SKY_SHOTS="$HOME/millrace-sky" cargo test --lib game_harness_millrace_sky_shots -- --ignored --nocapture --test-threads=1
```

Compare the seven views across the river from the limestone by the quarry.
The afternoon sun and late moon should sit above the same trees. Look for
a warm western glow at dusk, steady stars, clear water and legible timber.
Rain should hide every disc. The last frame has Reduce motion on. These
captures cover the world and particles only. Check the weather tint and
rain label during play.

Turn slowly with the spyglass, walk under the roof and look back through
glass. Check that stars stay fixed to the skyline and that no disc appears
through solid stone or underwater. Compare both seats in split screen,
one submerged, then load a world saved during rain.

## Torn Sail

Start a new Crossing. Leave the river bridge and old landing as you found
them. Check on a short phone and at 4:3, with sound off.

1. Come out through the passage by the fire. Look left and follow the
   sleepers. From the steps, can someone tell what happened to the second
   spar? Try the same view from the grass under the dark oak.
2. Take the rod from the bothy and cross the shut hatch. Stand between
   the posts under the remaining beam. Cast straight out to sea. Check
   the line clears the broken timber and the rain stops under the beam.
   Go back over the hatch and climb the steps to the fire.
3. Return with an empty hand. Open the hatch under your feet with **Use**.
   Check for a dry landing without damage. Close it from below. In rain,
   check the lid shelters you and you can still walk out towards the trees.
   Follow the beach with the sea on your left, then climb the limestone
   steps to the grove. All the stock, both gaps and the mill should be as
   you left them.
4. Leave the hatch open, save and return. Check a guest sees it open too.
   Can either walker close it from the pale boards for someone else?
   Reopen an older save to confirm the new structure stays absent there.

For the optional survey and standing views, run these separately from
`game/engine` through the local build wrapper where installed. The survey
reads the generated columns before any site edits. The second command
needs a GPU and an unused private output path.

```sh
cargo test --lib millrace_geography_survey -- --ignored --nocapture
AXENSTAX_VALLEY_SHOTS="$HOME/millrace-shore" cargo test --lib game_harness_millrace_shore_shots -- --ignored --nocapture --test-threads=1
```

Compare `shore-01-grove` and `shore-02-sleepers` for the first view of the
two spars. The same plank frames `shore-03-shut` and `shore-04-open`.
Use `shore-05-cast`, `shore-06-home` and `shore-07-spar` to check the
western horizon, the way back under the oak and the lamp at night.
The captures show the scenery. Test the controls, fishing and guest
interaction on the walk.
