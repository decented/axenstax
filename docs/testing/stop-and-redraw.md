# Change the landing after a restart

Use a disposable Survival world at [Millrace Crossing](../player-guide/millrace-crossing.md).
Try the left landing below the blue and white bunting. Leave the rails, the
mill and its stores alone. Bring two developed Plans, a long build that would
block the walk to the water and a smaller open arch for the route around it.
Use a flat, clear site you can build on. Prepare one ordinary chest full of
unrelated blocks and another with room for the entire return, both within reach.

1. Use **Auto** on the first Plan. Note its site and the quoted count for
   each material. Include two paid materials. If Stone is plentiful here,
   include stone too and check it costs nothing.
2. Once the first courses stand, try [Stop Auto](../player-guide/plan-copies.md#stopping-an-auto-build)
   at the full chest. Check the message is clear, the chest stays unchanged
   and work continues. If someone else is playing, check they can open the
   chest without seeing your job.
3. Open the other chest and stop the same site. Reopen it. Look for one
   return and no second Stop, plaque or loose blocks. With supplies stable,
   each paid count on the quote should equal the number placed plus the
   number returned. Free placements should add nothing to the chest.
4. Save, shut down the host and reopen the same world as the same builder.
   Check both chests, the bag and the unfinished pier. Try the arch over
   the pier, then move it to clear ground. Check its price. Collect the
   returned blocks, pay for the arch and walk to the water beside the pier.

Record whether you could find Stop in time and recognise the right site.
If the build finished first, its leftovers belong on the ground. Try a
larger design. Keep notes about the route and counts only.

## Offline regression

From `game/engine`, use the checkout’s build wrapper where present. Expect one test.

```sh
cargo test --lib stop_a_blocked_pier_once_and_reuse_only_the_paid_remainder_after_restart
```

This uses a small village on a temporary dedicated host with channel clients.
It sets a stocked chest in the way after the build starts and dispatches Stop
and withdrawals between beats. The first Plan costs eight granite and eight
glass. One granite and two glass stand beside two free stones. The seven
granite and six glass left over must pay for the arch after a fresh host
opens the save. The drill skips rendering, human timing and the Crossing’s
terrain. It needs no network, personal account or existing world.
