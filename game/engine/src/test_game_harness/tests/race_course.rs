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
    // Try again and a repeat `/trial` in the player's own world (review 2, N1):
    // the beacon is found, never grown.
    hg.state.trial_try_again("sprint");
    hg.ticks(10);
    hg.state.start_trial("sprint");
    hg.ticks(10);
    assert_eq!(lanterns_at(&hg, fx, fz), 3, "a retry plants no more lanterns");
    assert_eq!(hg.state.active_trial.as_ref().unwrap().finish, finish, "the finish stays on its ground");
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
    assert!(
        matches!(hg.state.postcard, crate::postcard_flow::PostcardFlow::Idle),
        "a practice run takes no postcard for the race's album page"
    );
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

fn count_at(hg: &HeadlessGame, x: i32, z: i32, b: crate::block::BlockId) -> usize {
    (0..crate::world::WORLD_HEIGHT).filter(|&y| hg.state.world.get_block(x, y, z) == b).count()
}

/// On a race's own arena (Trials art review M3): a painted line across the
/// course in front of the runner with a red flag at each end, and at the finish
/// a gate of seven lanterns over the same line, laid once.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_race_arena_has_its_start_line_and_finish_gate() {
    use crate::trials::race_marks::{axes, line_centre, AHEAD_TRIES, HALF, LINE, POST};
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world("harness-race-marks");
    assert!(hg.state.leave_world(crate::world_exit::SaveChoice::Abandon, crate::world_exit::ExitTo::Lobby));
    super::trial_start_views::launch(&mut hg, crate::trials_loop::def_for("sprint").expect("the sprint"));
    hg.ticks(40);
    let at = hg.state.active_trial.as_ref().expect("the race started");
    assert!(at.canonical, "the sprint's own arena");
    let p = hg.state.players[0].player.pos;
    let start = [p.x.floor() as i32, p.z.floor() as i32];
    let finish = [at.finish[0].floor() as i32, at.finish[2].floor() as i32];
    assert!(at.beacon_base.is_some(), "the sprint's finish is in the loaded area at the start");
    let (_, across) = axes(start, finish);
    let cell = |c: [i32; 2], k: i32| (c[0] + across[0] * k, c[1] + across[1] * k);
    let painted = |hg: &HeadlessGame, c: [i32; 2]| {
        (-HALF..=HALF)
            .filter(|&k| {
                let (x, z) = cell(c, k);
                LINE.iter().any(|&b| count_at(hg, x, z, b) > 0)
            })
            .count()
    };
    let flags = |hg: &HeadlessGame, c: [i32; 2]| {
        [-POST, POST].iter().all(|&k| {
            let (x, z) = cell(c, k);
            count_at(hg, x, z, crate::block::BANNER_RED) == 1
        })
    };
    let line = AHEAD_TRIES
        .iter()
        .map(|&ahead| line_centre(start, finish, ahead))
        .find(|&c| flags(&hg, c))
        .expect("a flag at each end of a line in front of the runner");
    assert!(painted(&hg, line) >= 4, "the start line is painted across the course");
    assert!(painted(&hg, finish) >= 4, "the finish line is painted");
    let lanterns = |hg: &HeadlessGame| {
        (-POST..=POST).map(|k| cell(finish, k)).map(|(x, z)| count_at(hg, x, z, crate::block::PAPER_LANTERN_YELLOW)).sum::<usize>()
    };
    assert_eq!(lanterns(&hg), 7, "a lintel of seven lanterns");
    hg.ticks(40);
    assert_eq!(lanterns(&hg), 7, "laid once, never more");
    // Try again (review 2, N1): the gate and the flags are found, not stacked.
    let posts = |hg: &HeadlessGame| {
        [-POST, POST].iter().map(|&k| cell(finish, k)).map(|(x, z)| count_at(hg, x, z, crate::block::FENCE_POST)).sum::<usize>()
    };
    let (posts_before, finish_y) = (posts(&hg), hg.state.active_trial.as_ref().unwrap().finish[1]);
    for _ in 0..2 {
        hg.state.trial_try_again("sprint");
        hg.ticks(20);
        assert_eq!(lanterns(&hg), 7, "a retry lays no second lintel");
        assert_eq!(posts(&hg), posts_before, "a retry stands no new posts");
        assert!(flags(&hg, line), "the start flags stand where they stood");
        for k in [-POST, POST] {
            let (x, z) = cell(line, k);
            assert_eq!(count_at(&hg, x, z, crate::block::FENCE_POST), 2, "one two-post flag pole at {k}");
        }
        assert_eq!(hg.state.active_trial.as_ref().unwrap().finish[1], finish_y, "the finish stays on its ground");
    }
}

/// Satoshi's introduction opens at the top of Steps on touch as with a keyboard,
/// and the first Steps to close ends it: it never comes back as a card over play.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_the_introduction_is_read_in_steps_and_goes_when_they_close() {
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world("harness-race-intro");
    hg.state.graphics.controls_card_seen = true;
    hg.frames(5);
    for touch in [true, false] {
        crate::touch_input::set_touch_device(touch);
        hg.state.start_trial("sprint");
        assert!(hg.state.show_objective, "touch {touch}: Steps open as the race starts");
        assert!(hg.state.satoshi_brief.is_some(), "touch {touch}: the introduction is there to read");
        hg.frames(3);
        assert!(hg.state.satoshi_brief.is_some(), "touch {touch}: kept while Steps are open");
        // Closed some other way than the Steps key (which clears it itself).
        hg.state.show_objective = false;
        hg.frames(3);
        assert!(hg.state.satoshi_brief.is_none(), "touch {touch}: gone once Steps close");
    }
    crate::touch_input::set_touch_device(false);
}
