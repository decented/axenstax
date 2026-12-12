# Study two Plans after the designer leaves

Use a disposable Survival world. Leave two completed buildings with
[Architect Plaques](../player-guide/plan-copies.md) near one another. Try
a short landing and one with a longer deck and a roof. Give both the same
starting corner. Have the designer leave. A second builder needs only
ordinary access to the world and two sheets of Blueprint Paper where Wood
still costs materials.

1. Take a copy at each plaque. Check the price shown before each purchase
   and the paper remaining afterwards. Move one copy to the hotbar.
2. Hold it and use Place while aiming at the ground, clear of walls. Choose
   **Study** in Inspect. Find the added deck and turn both pictures. Switch
   to **Layers** and find the roof. The shorter building should show
   **Empty** above its highest block. Changes count from left to right.
3. Bring a third developed Building Plan. Reopen Inspect. **Previous** and
   **Next** change only the right drawing. Slot numbers start at one in
   the hotbar. A latent print, Art or a missing body cannot be a partner.
4. Go back once to Inspect, then close. Check the bag, paper, marks and
   ground. Nothing should have been spent, placed or renamed by Study.
   With only copies held, a fresh capture of a matching design must not
   offer either as a parent.

Try Tab and Enter, then Escape on a keyboard. On a short phone and a
4:3 tablet try a tap, a drag and Android Back. Check that Back stays
reachable while scrolling. In split screen try two different pairs at
once. Each controller uses X to enter or turn, Y to switch layers, D-pad
left or right to change partner, up or down to change layer and B to
return. Check that Down keeps the Plan in the bag and that the pointer
cannot change the other player's Study. Record only the screen size,
input method and any missed actions.

## Regression checks

From `game/engine`, use the checkout's build wrapper where present.

```sh
cargo test --lib plan_study
cargo test --lib plan_drawing
cargo test --lib touch_capture_can_study
cargo test --lib game_harness_plan_study -- --ignored
```

The first filter includes two paid copies after the plaques have gone,
a marker with its body in private storage, and phone and tablet input.
The last command needs a GPU adapter with room for the block atlas.
It simulates two controllers in the actual game loop. The manual walk
still checks discoverability with a new builder and real devices. Study
does not create a Library, a public catalogue or a new way to acquire Plans.
