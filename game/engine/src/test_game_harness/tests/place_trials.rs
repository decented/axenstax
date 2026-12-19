//! The Place trials through the real game (Trials audit P2-3, P2-4): each is
//! launched the way the gallery's Play launches it, so the fresh-arena launch's
//! own paths run: First Hearth's world is made with its pace, a right-click
//! with a Hearth founds a Place through the real placement arm (which fires
//! `FoundPlace`), and the trial's Places tempo and the `PlaceCamp` edge carry a
//! fed place to a Camp and end the run. The Blight's arena is the one trial
//! world where blight runs.
use super::*;
use crate::scenario::ChallengeEvent;
use glam::Vec3;

fn play_from_lobby(hg: &mut HeadlessGame, token: &str) {
    let def = crate::scenario::named_builtin_def(token).unwrap();
    hg.state.arena_spawn = None;
    hg.state.pending_menu_action =
        Some((crate::menu::MenuAction::PlayScenario { def: Box::new(def) }, web_time::Instant::now()));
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
    hg.frames(5);
}

/// Aim seat 0 at the top face of the floor under `cell` (a placement there goes into `cell`).
fn aim_floor(hg: &mut HeadlessGame, cell: [i32; 3]) {
    let at = Vec3::new(cell[0] as f32 + 0.5, cell[1] as f32 - 0.05, cell[2] as f32 + 0.5);
    let d = (at - hg.state.players[0].player.eye_pos()).normalize();
    let cam = &mut hg.state.players[0].camera;
    cam.yaw = (-d.x).atan2(-d.z);
    cam.pitch = d.y.asin();
}

fn step(hg: &HeadlessGame) -> Option<usize> {
    hg.state.scenario.as_ref().and_then(|s| s.current_step())
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_first_hearth_founds_a_place_and_feeds_it_to_a_camp() {
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world("harness-first-hearth-home");
    hg.state.trial_bests = crate::trials::TrialBests::default();
    assert!(hg.state.leave_world(crate::world_exit::SaveChoice::Save, crate::world_exit::ExitTo::Lobby));
    play_from_lobby(&mut hg, "first-hearth");
    // The launch's named path made the world at Sprint, and the meta on disk says so.
    assert_eq!(hg.state.world.pace, 1, "the trial world has a pace");
    let meta = crate::save::peek_world_meta(&hg.state.world_name).expect("the trial world's meta");
    assert_eq!(meta.pace, 1);
    assert!(hg.state.scenario_fresh_arena);
    assert_eq!(hg.state.place_steps_now(), 12, "the trial's Places tempo, in its fresh arena");
    hg.state.set_play_mode(crate::play_mode::PlayMode::Survival);
    // Step 1: the craft (the crafting path is the craft trials' own).
    hg.state.fire_challenge(ChallengeEvent::CraftItem { item: crate::item_kind::ItemKind::from_name("hearth") });
    assert_eq!(step(&hg), Some(1));
    // Step 2: hold a Hearth and right-click the ground two blocks out: the real arm founds.
    let feet = clear_pad(&mut hg, None);
    let cell = [feet[0] + 2, feet[1], feet[2]];
    hg.state.players[0].inventory.set_slot(0, Some(crate::item::ItemStack::new_block(crate::block::HEARTH, 1)));
    hg.state.players[0].hotbar_slot = 0;
    aim_floor(&mut hg, cell);
    right_click(&mut hg);
    assert_eq!(hg.state.world.get_block(cell[0], cell[1], cell[2]), crate::block::HEARTH, "the Hearth stands");
    assert_eq!(hg.state.world.places.places.len(), 1, "it founded a Place");
    assert_eq!(step(&hg), Some(2), "FoundPlace moved the trial on");
    // Feed it: a kitchen (bread in a chest beside a campfire) and a Feast's marker; the
    // pen's cows, sheep and pigs are the arena's.
    let w = &mut hg.state.world;
    w.set_block(feet[0] - 2, feet[1], feet[2] + 2, crate::block::CAMPFIRE);
    w.set_block(feet[0] - 3, feet[1], feet[2] + 2, crate::block::CHEST);
    let mut chest = crate::chest::ChestData::new();
    chest.slots[0] = Some(crate::item::ItemStack::new_material(crate::item::MaterialId::Bread, 8));
    w.insert_chest((feet[0] - 3, feet[1], feet[2] + 2), chest);
    w.set_block(feet[0] - 2, feet[1], feet[2] - 3, crate::block::FEAST_MARKER);
    // Up to ten minutes of play at the trial's tempo.
    let mut ended = false;
    for _ in 0..(10 * 60) {
        hg.ticks(20);
        if hg.state.scenario.as_ref().is_some_and(|s| s.is_ended()) {
            ended = true;
            break;
        }
    }
    let place = hg.state.world.places.places.values().next().expect("the Place");
    assert!(ended, "the place never became a Camp: {:?} rungs {:?} life {}", place.stage(), place.rungs, place.life);
    assert_eq!(place.stage(), crate::places::state::Stage::Camp);
    hg.frames(3);
    assert!(hg.state.scenario_end_card_up(), "the end card is up");
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_blight_runs_only_in_the_blights_arena() {
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world("harness-blight-home");
    for (token, blight) in [("the-blight", true), ("grey-quarry", false), ("after-the-raid", false)] {
        assert!(hg.state.leave_world(crate::world_exit::SaveChoice::Save, crate::world_exit::ExitTo::Lobby));
        play_from_lobby(&mut hg, token);
        hg.ticks(5);
        assert_eq!(hg.state.world.trial_running, !blight, "{token}");
        assert_eq!(hg.state.world.pace, 0, "{token}: no pace, no turn");
        assert_eq!(hg.state.place_steps_now(), 1, "{token}: the world's own Places tempo");
    }
}
