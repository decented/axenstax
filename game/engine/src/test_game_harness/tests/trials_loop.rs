//! The loop round a Trial through the real game (`trials_loop`): "Try again"
//! gives a fresh arena (from the end card and from the pause menu), "Keep
//! playing" closes the card and leaves the run in place, and "Next" launches
//! the next trial the gallery would show.
use super::*;
use crate::mob::MobType;
use crate::scenario::{named_builtin_def, ChallengeEvent, ScenarioDef};

/// Queue a lobby Play of `def` and pump frames until its world is in play.
fn play_from_lobby(hg: &mut HeadlessGame, def: ScenarioDef) {
    hg.state.pending_menu_action =
        Some((crate::menu::MenuAction::PlayScenario { def: Box::new(def) }, web_time::Instant::now()));
    pump_until_playing(hg);
}

fn pump_until_playing(hg: &mut HeadlessGame) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
    loop {
        hg.state.update_and_render();
        if matches!(hg.state.mode, GameMode::Playing)
            && hg.state.pending_menu_action.is_none()
            && hg.state.pending_scenario_launch.is_none()
            && hg.state.scenario.is_some()
        {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "never reached Playing");
    }
}

/// A fresh player in the lobby (nothing done, no card seen).
fn boot_in_lobby(tag: &str) -> HeadlessGame {
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world(tag);
    hg.state.graphics.controls_card_seen = true;
    hg.state.trial_bests = crate::trials::TrialBests::default();
    assert!(hg.state.leave_world(crate::world_exit::SaveChoice::Save, crate::world_exit::ExitTo::Lobby));
    hg
}

fn mobs(hg: &HeadlessGame, kind: MobType) -> Vec<hecs::Entity> {
    hg.state.ecs.query::<&crate::entity::MobKind>().iter().filter(|(_, k)| k.0 == kind).map(|(e, _)| e).collect()
}

/// Every stack player 0 holds, in slot order.
fn held(hg: &HeadlessGame) -> Vec<crate::item::ItemStack> {
    (0..36).filter_map(|i| hg.state.players[0].inventory.slot(i).cloned()).collect()
}

fn kit(def: &ScenarioDef) -> Vec<crate::item::ItemStack> {
    def.kit
        .iter()
        .map(|k| crate::commands::builtins::give::resolve_item(&k.name, k.count).expect("a kit item"))
        .collect()
}

/// Finish a one-event Action trial by firing its event `n` times, then draw
/// a few frames so the end card shows (marked done, Next worked out).
fn finish(hg: &mut HeadlessGame, ev: ChallengeEvent, n: u32) {
    for _ in 0..n {
        hg.state.fire_challenge(ev.clone());
    }
    assert!(hg.state.scenario.as_ref().is_some_and(|s| s.is_ended()), "the trial ended");
    hg.frames(3);
    assert!(hg.state.scenario_end_card_up(), "the end card is up");
}

/// P0-1: Raiders at the Gate, won, then "Try again": a fresh arena with its
/// three raiders back and the kit handed out once, and a trial launched from
/// the island still knows its way back.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_try_again_gives_a_fresh_arena() {
    let mut hg = boot_in_lobby("harness-loop-kill");
    let def = named_builtin_def("kill").expect("Raiders at the Gate is bundled");
    play_from_lobby(&mut hg, def.clone());
    hg.ticks(2);
    let world = hg.state.world_name.clone();
    assert_eq!(mobs(&hg, MobType::Brigand).len(), 3, "the arena lays three raiders");
    assert_eq!(held(&hg), kit(&def), "the kit: one stone sword and three bread");
    // As if launched from the island's doorway.
    hg.state.island_return = Some(crate::trials_island_flow::IslandReturn {
        token: "kill".into(),
        trial_folder: crate::trials_island_flow::trial_folder(&def),
    });

    // The raiders fall, and the player has eaten a bread on the way.
    for raider in mobs(&hg, MobType::Brigand) {
        hg.state.ecs.despawn(raider).unwrap();
    }
    let bread = crate::commands::builtins::give::resolve_item("bread", 1).unwrap();
    let inv = &mut hg.state.players[0].inventory;
    let slot = (0..36).find(|&i| inv.slot(i).is_some_and(|s| s.item == bread.item)).expect("bread in the kit");
    let mut left = inv.slot(slot).cloned().unwrap();
    left.count -= 1;
    inv.set_slot(slot, Some(left));
    assert_ne!(held(&hg), kit(&def), "a bread eaten");
    finish(&mut hg, ChallengeEvent::KillMob, 3);

    hg.state.scenario_try_again();
    pump_until_playing(&mut hg);
    hg.ticks(2);
    assert_eq!(hg.state.world_name, world, "the same arena folder, made fresh");
    assert!(hg.state.scenario_fresh_arena);
    assert!(!hg.state.scenario.as_ref().unwrap().is_ended(), "a new run");
    assert!(!hg.state.scenario_end_card_up());
    assert_eq!(mobs(&hg, MobType::Brigand).len(), 3, "three raiders again");
    assert_eq!(held(&hg), kit(&def), "exactly one stone sword and three bread");
    assert_eq!(
        hg.state.island_return.as_ref().map(|r| r.token.as_str()),
        Some("kill"),
        "Back to Trials still goes to the island's doorway"
    );
}

/// Review 2026-12-19 #9: a couch on Raiders at the Gate, Player 1 on a
/// controller, then "Try again": the lobby frame that fires the relaunch had
/// no press to read, so Player 1 fell back to the keyboard and the second seat
/// was gone. Now both carry over, and both seats get the kit.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_try_again_keeps_the_couch_and_player_ones_controller() {
    let mut hg = boot_in_lobby("harness-loop-couch");
    let def = named_builtin_def("kill").unwrap();
    play_from_lobby(&mut hg, def.clone());
    hg.ticks(2);
    hg.state.p1_gamepad = Some(0);
    let spawn = crate::local_join::seat_spawn(hg.state.players[0].player.pos, 1);
    hg.state.seat_local_player(spawn);
    assert_eq!(hg.state.players.len(), 2);
    finish(&mut hg, ChallengeEvent::KillMob, 3);

    hg.state.scenario_try_again();
    pump_until_playing(&mut hg);
    hg.ticks(2);
    assert!(!hg.state.scenario.as_ref().unwrap().is_ended(), "a new run");
    assert_eq!(hg.state.p1_gamepad, Some(0), "Player 1 keeps the controller");
    assert_eq!(hg.state.players.len(), 2, "the second seat is sat again");
    assert_eq!(hg.state.screens.len(), 2, "split-screen again");
    assert!(hg.state.relaunch_seats.is_none(), "used once");
    let seat2: Vec<_> = (0..36).filter_map(|i| hg.state.players[1].inventory.slot(i).cloned()).collect();
    assert_eq!(seat2, kit(&def), "the second seat has the kit too");
}

/// P0-1 (finding A): the pause menu's "Try Again" in the Grey Quarry used to
/// restart in place and lose the arena's tempo, so the quarry could never
/// come back. It now relaunches a fresh arena like the end card's.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_pause_try_again_can_still_finish_the_grey_quarry() {
    let mut hg = boot_in_lobby("harness-loop-quarry");
    let def = named_builtin_def("grey-quarry").expect("the Grey Quarry is bundled");
    play_from_lobby(&mut hg, def);
    hg.ticks(2);
    assert!(hg.state.scenario_fresh_arena);
    assert_eq!(hg.state.bloom_time_scale_now(), 12.0);

    hg.state.mode = GameMode::Paused { confirm_quit: false, confirm_creative: false };
    hg.state.pause_try_again();
    pump_until_playing(&mut hg);
    hg.ticks(2);
    assert!(hg.state.scenario_fresh_arena, "a fresh arena again");
    assert_eq!(hg.state.bloom_time_scale_now(), 12.0, "with the trial's tempo");
    let probe = crate::place_trial::probe_id(0);
    for _ in 0..200 {
        hg.ticks(1);
        if hg.state.bloom.probe(probe).is_some_and(|p| p.scanned) {
            break;
        }
    }
    let p = hg.state.bloom.probe(probe).expect("the probe is on the field");
    assert!(p.level < 0.1, "the quarry starts grey again: {}", p.level);
}

/// P0-2: Saddle Up ends when the rider reaches the far post. "Keep
/// playing" closes the card and leaves them in the saddle, with play live.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_keep_playing_leaves_the_rider_mounted() {
    let mut hg = boot_in_lobby("harness-loop-ride");
    play_from_lobby(&mut hg, named_builtin_def("ride").expect("Saddle Up is bundled"));
    hg.ticks(2);
    let horse = *mobs(&hg, MobType::Horse).first().expect("the arena has a horse");
    crate::riding::mount(&mut hg.state.ecs, horse, &mut hg.state.players[0].ride);
    hg.state.players[0].riding = Some(horse);
    hg.state.fire_challenge(ChallengeEvent::RideEntity);
    finish(&mut hg, ChallengeEvent::StandOn { block: Some(crate::block::AMETHYST_BLOCK), mounted: Some(crate::scenario::Mount::Steed) }, 1);
    assert!(hg.state.cursor_must_be_free(), "the card's buttons can be clicked");

    hg.state.keep_playing();
    hg.frames(3);
    assert!(!hg.state.scenario_end_card_up(), "the card is gone");
    assert!(hg.state.scenario.as_ref().unwrap().is_ended(), "the run stays finished");
    assert_eq!(hg.state.players[0].riding, Some(horse), "still in the saddle");
    assert!(!hg.state.cursor_must_be_free(), "the pointer is the game's again");
    assert!(!hg.state.touch_suspended(), "input is live");
    hg.ticks(20);
    assert_eq!(hg.state.players[0].riding, Some(horse), "and stays there");
    assert!(!hg.state.scenario_end_card_up(), "nothing brings the card back");
}

/// P1-2: the end card's Next launches the trial it names, in its own fresh
/// arena, and an island launch's way back follows it to the new doorway.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_next_trial_launches_the_next_one() {
    let mut hg = boot_in_lobby("harness-loop-next");
    let def = named_builtin_def("kill").unwrap();
    play_from_lobby(&mut hg, def.clone());
    hg.ticks(2);
    hg.state.island_return = Some(crate::trials_island_flow::IslandReturn {
        token: "kill".into(),
        trial_folder: crate::trials_island_flow::trial_folder(&def),
    });
    finish(&mut hg, ChallengeEvent::KillMob, 3);
    let next = hg.state.trial_end.settled().and_then(|s| s.next.clone()).expect("the card offers a next trial");
    assert_ne!(next.token, "kill");
    assert!(crate::trials_unlock::gallery_shows(next.token, &hg.state.trial_bests, false));
    let next_def = crate::trials_loop::def_for(next.token).unwrap();

    hg.state.play_next_trial(next.token);
    pump_until_playing(&mut hg);
    hg.ticks(2);
    assert_eq!(hg.state.world_name, crate::scenario::experience_world_slug(&next_def.display_name));
    assert_eq!(hg.state.scenario.as_ref().unwrap().display_name(), next_def.display_name);
    assert!(hg.state.scenario_fresh_arena);
    assert_eq!(hg.state.island_return.as_ref().map(|r| r.token.as_str()), Some(next.token));
    // Review 2026-12-19 #17: "Play again" remembers each trial once it started,
    // the one Next launched included.
    assert_eq!(hg.state.trials_started, vec!["kill", next.token]);
}
