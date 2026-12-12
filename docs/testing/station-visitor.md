# A first visit to the Station

Use a disposable native test world with an already raised [Station](../player-guide/great-works.md#the-station)
and an agreed test rider who did not build it. Give the world's first line a
different destination. Put the rider's line in the lively town, with its own
Signal Lamp at a plain end of track near the hall. Follow the usual
[railway checks](../player-guide/the-railway.md) on both sides.

1. Arrive by cart, let it stop and jump out. With the designer silent, can
   the visitor find the Station, explain its benefit and find their cart again?
   Try once on a short phone and once on a 4:3 tablet. Check the guidance with
   colour turned down. Start with no hints about the stone or plaque.
2. Use the Cornerstone and Work Plaque from opposite directions. Check the
   bearing changes with the view. Scroll to the end of the deed list. Check
   **Done** remains clear of the camera cut-out and gesture bar.
3. Have the host clear the rider's line while the plaque is open. The bearing
   should disappear. Restore the line and follow the cue. Use an empty hand
   on the parked cart at the lamp and ride home. Check no route names or
   other visitors appeared in **Boarding**.
4. In a quiet place check the extra lines rest and the world's first line can
   still work. At a shared lamp check for general guidance only.

Keep notes on confusing directions, unreadable text and whether help was
needed. Leave out identities, contacts, locations and journeys.

## Offline regression

From `game/engine`, use the checkout's build wrapper where present.

```sh
cargo test --lib works_ui::station::tests
cargo test --lib game_harness_station_first_visitor_boards_a_second_line_from_the_lamp -- --ignored --test-threads=1
```

The second test needs an adapter that holds the block atlas. It uses a
synthetic rider and in-memory transport. It sets up the town, three stage
Plans and raised Work, dismounts the rider and positions them for the two
windows and the cart. The Use presses, signal changes and ride home exercise
the game. Finding the hall, walking the route unaided, real touch input and
travel between physical machines still need the playtest.
