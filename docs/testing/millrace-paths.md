# Which way did they go home?

Start two fresh [Millrace Crossings](../player-guide/millrace-crossing.md)
in Survival. Leave both the high bridge and the low pier broken. Take a
different bank in each world. The same dry walk works with the mill still
or turning. Leave the flowers, grass and supplies as you find them.

## The walk

Walk down from the grassy brow and stand beside the bothy fire. Turn at
the far fork on the grass immediately south of the pale board on the
landing side of the railway. Come back the way you went.

* **West through the grove.** Go through the low door, turn towards the
  water, then follow the pale stones left. Walk straight between dark oak
  and birch. Pass the pool steps, climb the next grassy tread and turn
  right under the blue-trimmed roof. Cross the strip of sand beside the
  sleepers and climb up to the fork.
* **East past the quarry.** Leave through the open side near the box.
  Cross the track just before the bridge and follow the pale stones past
  the blue flowers. Bear left between the broken uprights. Go under the
  slate roof, up onto the loading ledge and left along the grass beside
  the rails. Step down to the fork.

Walking both ways over the same grass reaches 24 entries in twelve
round trips. Only grounded entries count. Jump where the bank rises and
try to follow the same line over the flat parts. A turn on the same block
counts once. Standing still, the passage of time and a closed world
cannot finish a path. Do the repeated walk in one session. Partial
counts disappear when the world closes.

Save, close and reopen. Let someone who missed the walk look round
without telling them which way you took. Can they point out the old way
on **each** bank, in sunshine and rain, and follow it back to the fire?
Try with sound off on a phone and a 4:3 display. The dirt should make a
line along the grass and stop at stone, timber or sand. A dirt block
alone looks the same. A path gives no information about who walked
there, when or in which direction. Keep observations about the terrain
only.

## Repeatable checks

Run one command at a time from `game/engine` through the local build
wrapper where present. The second needs a GPU, stock textures and a
**new** private output directory.

```sh
cargo test --lib millrace::tests::paths -- --test-threads=1
AXENSTAX_PATH_SHOTS="$HOME/millrace-paths" cargo test --lib game_harness_millrace_path_shots -- --ignored --nocapture
```

The CPU test uses the generated site, Survival movement and the normal
use phase. It checks the last pass on grass, the change on the way home,
the unworn turn, safe footing, ownership and work, and Bloom on a path
and its grassy verge. It saves each world, drops the host and starts a
fresh authority. A new visitor joins over in-process channels. The test
checks the loaded ground on both routes, walks the visitor from the
actual join spawn with normal movement packets and checks the sightline
from their eyes. No live path edit, external server or account is needed.

The optional test drives forward and jump through full single-player
ticks on a peaceful, mob-free crossing. The controller suppresses false
double-tap sprints from the accelerated run. It sets the inspection
camera before the walk, starts the player at the brow, walks every trip,
saves through the normal exit and loads a fresh game from the menu.
There are 16 matching views. In `grove-return-quarry-rain` the first
word is the walk taken and the third is the view. Compare that image
with `grove-before-quarry-rain` and `quarry-return-quarry-rain`.
Only the last should show a dirt strip there. Repeat for the other
view and for daylight. The test samples the colour of a tread in each
picture. The whole line still needs a human eye.

### Exact waypoints

These are local Millrace coordinates in blocks, east, up and north,
at the feet. Start at `(1,3,-2)`, walk to `(1,1,0)` then `(-4,1,0)`.
From there take one row, turn at `(1,1,12)` and reverse that row to the
fire. The test repeats this twelve times.

| Walk | Turns from the fire to the fork |
| --- | --- |
| Grove | `(-9,1,0) (-9,1,2) (-12,1,2) (-12,1,7) (-12,0,9) (-12,1,10) (-12,0,12) (-6,0,12) (-2,0,12) (-1,1,12)` |
| Quarry | `(1,1,0) (1,1,2) (8,1,2) (8,1,3) (11,1,3) (13,1,5) (13,1,9) (12,1,10) (12,2,12) (6,2,12) (5,1,12)` |

Stand at `(-12,1,2)` looking north between the trees or at `(6,2,12)`
looking east towards the loading bay. In the used world look for four
consecutive dirt tops starting two steps ahead in either view.
