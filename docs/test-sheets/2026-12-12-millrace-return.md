# Millrace Return

Use this optional save for the second act of [the town test](../roadmap.md#3-make-plenty-interesting). Run the fresh start and the full journey separately.

## Prepare a copy

Run the native library tests from `game/engine`, one command at a time, through the local build wrapper where installed. The second command is optional. Give it an unused absolute path in an existing directory. It refuses to overwrite a file.

```sh
cargo test --lib millrace::tests::town -- --test-threads=1
AXENSTAX_MILLRACE_RETURN="$HOME/Millrace-Return.axeworld" cargo test --lib export_millrace_return_for_playtesting -- --ignored
```

Import the file as a new world. This is a staged Survival save on Steady, in daylight with mobs and commands off. A previous builder has left a walkable lane, a Hearth, the current running and a sample of the mill's cobble by the fire. The builder is absent. The test supplies earlier progress, Life, elapsed time and most of the stock. The mill makes the sample and the last block in the full output chest. Its last production is already too old to count on its own. Stone needs one more active step to restore Town. There is no need to empty the mill.

## Observe first

Let a newcomer explore without these instructions. Can they show where building costs change, find a use for the mill and decide what to make next? Offer the high road or the sheltered landing only if they want an idea. For a second visit, import a separate copy and try the other route. Keep only anonymous group totals from voluntary in-person observation. No recordings.

## Check the boundary

1. Take the stone pick and cobble from the chest beside the fire. Count the stack. Walk north on the uninterrupted lane and pause on the far side of the two holes immediately to its left.
2. Fill the northern hole first. The stack should hold steady. Filling the neighbouring southern hole should cost one. The target cells are `(199, 67, -209)` and `(199, 67, -208)` respectively.
3. Save, close and reopen. Lift both with the pick. The northern tile returns nothing and the southern one restores the original count.

The automated signed guest uses a private synthetic world over in-process channels. It checks the absent builder's protected board and the guest's saved bag on a dedicated server restart. File export removes authors and membership, so the shared copy cannot demonstrate that protection. The paired local test also cuts a cable before entry and checks that the same full store loses capacity. These checks do not measure discoverability, long-term balance, device controls or live networking.
