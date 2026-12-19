//! Races in the real game: the finish beacon settles once, a race away from its
//! own arena is practice, and a retry after a long course lands the runner on
//! the regenerated start ground.
use super::*;

fn lanterns_at(hg: &HeadlessGame, x: i32, z: i32) -> usize {
    (0..crate::world::WORLD_HEIGHT)
        .filter(|&y| hg.state.world.get_block(x, y, z) == crate::block::PAPER_LANTERN_YELLOW)
        .count()
}

/// The beacon is three lanterns, planted once: later ticks never stack more on top.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_the_finish_beacon_settles_once() {
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world("harness-race-beacon");
    hg.frames(5);
    hg.state.start_trial("sprint");
    let finish = hg.state.active_trial.as_ref().expect("the race started").finish;
    let (fx, fz) = (finish[0].floor() as i32, finish[2].floor() as i32);
    hg.ticks(40);
    assert!(hg.state.active_trial.as_ref().is_some_and(|at| at.beacon_base.is_some()), "the beacon is planted");
    assert_eq!(lanterns_at(&hg, fx, fz), 3, "three lanterns, never more");
}

/// `/trial sprint` in a world that is not the sprint's arena: run and timed, but
/// no best is kept or beaten and no ghost runs, and the card says so.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_race_away_from_its_arena_is_practice() {
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world("harness-race-practice");
    hg.frames(5);
    let kept = crate::trials::TrialBest { ticks: 999_999, ghost: crate::trials::GhostRecording::default() };
    hg.state.trial_bests.bests.insert("sprint".to_string(), kept.clone());
    hg.state.start_trial("sprint");
    let at = hg.state.active_trial.as_ref().expect("the race started");
    assert!(!at.canonical, "not the sprint's own arena");
    assert!(at.chase.is_none() && at.rival.is_none(), "no ghost from another course");
    let finish = at.finish;
    hg.state.players[0].player.pos = glam::Vec3::from(finish);
    hg.ticks(2);
    let card = hg.state.trial_outcome.as_ref().expect("the run ends at the beacon");
    assert!(!card.is_best);
    assert!(card.headline.contains(crate::trials::PRACTICE_LINE), "{}", card.headline);
    assert_eq!(hg.state.trial_bests.best("sprint"), Some(&kept), "a faster practice time is not a best");
}

/// Try Again after the start column streamed out (a long course): the start is
/// read from the column brought back, not from the empty fallback.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_retry_lands_on_the_start_ground() {
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world("harness-race-retry");
    hg.frames(5);
    hg.state.start_trial("marathon");
    let start = hg.state.players[0].player.pos;
    let (sx, sz) = (start.x.floor() as i32, start.z.floor() as i32);
    let col = crate::chunk_stream::column_of_block(sx, sz);
    // The start column streams out while the runner is far away.
    crate::chunk_stream::unload_column_blocks(&mut hg.state.world, col.0, col.1);
    hg.state.loaded_columns.remove(&col);
    hg.state.trial_try_again("marathon");
    let pos = hg.state.players[0].player.pos;
    let feet = pos.y.floor() as i32;
    assert!(hg.state.loaded_columns.contains(&col), "the start column is back");
    assert_ne!(hg.state.world.get_block(sx, feet - 1, sz), crate::block::AIR, "standing on ground");
    assert_eq!(pos.y, start.y, "the same start as the first run");
}
