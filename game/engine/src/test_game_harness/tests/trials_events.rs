//! The trials that end on the spot you reach (`ChallengeEvent::StandOn`) and the
//! hook trial (`ChallengeEvent::GrappleHook`), played through the real game: each
//! is launched the way the gallery's Play launches it, then moved through with the
//! real input, ride and tick paths until it ends (Trials audit P1-5, P1-9, T7).
use super::*;
use crate::block::AMETHYST_BLOCK;
use crate::mob::MobType;
use crate::scenario::{named_builtin_def, ChallengeEvent};
use winit::keyboard::KeyCode;

fn play(tag: &str, token: &str) -> (HeadlessGame, [i32; 3]) {
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world(tag);
    hg.state.graphics.controls_card_seen = true;
    assert!(hg.state.leave_world(crate::world_exit::SaveChoice::Save, crate::world_exit::ExitTo::Lobby));
    let def = named_builtin_def(token).unwrap();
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
            && hg.state.arena_spawn.is_some()
        {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "{token}: never reached Playing");
    }
    hg.frames(3);
    let s = hg.state.arena_spawn.unwrap().floor().as_ivec3();
    assert_trial_world(&hg, token, [s.x, s.y, s.z]);
    hg.state.input.cursor_captured = true;
    (hg, [s.x, s.y, s.z])
}

/// The launched world is the one the trial's definition asks for: flat only
/// when its `world_type` says so, and on a natural world its pad's floor under
/// the spawn (review 2026-12-19, #20: the arenas moved to normal worlds).
pub(super) fn assert_trial_world(hg: &HeadlessGame, token: &str, spawn: [i32; 3]) {
    let def = hg.state.scenario.as_ref().expect("a trial runs").def().clone();
    let flat = def.world_type.as_deref() == Some("flat");
    assert_eq!(hg.state.world.has_flat_floor(), flat, "{token}: world type {:?}", def.world_type);
    if let Some(pad) = def.arena.as_ref().and_then(|a| a.pad.as_ref()) {
        let floor = crate::commands::builtins::give::resolve_item(&pad.floor, 1)
            .ok()
            .and_then(|s| s.item.as_block())
            .expect("the pad's floor is a block");
        assert_eq!(hg.state.world.get_block(spawn[0], spawn[1] - 1, spawn[2]), floor, "{token}: the pad's floor under the spawn");
    }
}

fn ended(hg: &HeadlessGame) -> bool {
    hg.state.scenario.as_ref().is_some_and(|s| s.is_ended())
}

fn step(hg: &HeadlessGame) -> Option<usize> {
    hg.state.scenario.as_ref().and_then(|s| s.current_step())
}

/// Frames (each with a short sleep so the fixed tick runs) until `done`, calling
/// `each` before every frame; panics with `what` after `secs`.
fn frames_until(hg: &mut HeadlessGame, what: &str, secs: u64, mut each: impl FnMut(&mut HeadlessGame), done: impl Fn(&HeadlessGame) -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(secs);
    while !done(hg) {
        each(hg);
        hg.frames(1);
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert!(std::time::Instant::now() < deadline, "never reached: {what}");
    }
}

/// Point seat 0's camera at `target` (yaw 0 looks along -z).
fn aim(hg: &mut HeadlessGame, target: glam::Vec3) {
    let d = target - hg.state.players[0].player.eye_pos();
    let cam = &mut hg.state.players[0].camera;
    cam.yaw = (-d.x).atan2(-d.z);
    cam.pitch = d.y.atan2(d.x.hypot(d.z));
}

fn cell_centre(s: [i32; 3], d: [i32; 3]) -> glam::Vec3 {
    glam::Vec3::new((s[0] + d[0]) as f32 + 0.5, (s[1] + d[1]) as f32, (s[2] + d[2]) as f32 + 0.5)
}

fn mount(hg: &mut HeadlessGame, e: hecs::Entity) {
    crate::riding::mount(&mut hg.state.ecs, e, &mut hg.state.players[0].ride);
    hg.state.players[0].riding = Some(e);
    hg.state.fire_challenge(ChallengeEvent::RideEntity);
}

fn first_mob(hg: &HeadlessGame, kind: MobType) -> hecs::Entity {
    hg.state
        .ecs
        .query::<&crate::entity::MobKind>()
        .iter()
        .find(|(_, k)| k.0 == kind)
        .map(|(e, _)| e)
        .expect("the arena has it")
}

fn mob_pos(hg: &HeadlessGame, e: hecs::Entity) -> glam::Vec3 {
    hg.state.ecs.get::<&crate::entity::Position>(e).unwrap().0
}

/// The Floor Is Lava: ten blocks placed is not the end; standing on the
/// purple block on the island is.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_the_floor_is_lava_ends_on_the_purple_block() {
    let (mut hg, s) = play("harness-ev-lava", "lava-floor");
    assert_eq!(hg.state.world.get_block(s[0] + 11, s[1], s[2]), AMETHYST_BLOCK);
    assert_eq!(hg.state.world.get_block(s[0] + 5, s[1] - 1, s[2] + 5), crate::block::LAVA, "a lava sea");
    for _ in 0..10 {
        hg.state.fire_challenge(ChallengeEvent::PlaceBlock { block: Some(crate::block::STONE) });
    }
    hg.ticks(5);
    assert!(!ended(&hg), "the path is built, but the purple block is still to reach");
    let p = &mut hg.state.players[0].player;
    p.flying = false;
    p.pos = cell_centre(s, [11, 1, 0]);
    p.velocity = glam::Vec3::ZERO;
    hg.ticks(3);
    assert!(ended(&hg), "standing on the purple block ends it");
}

/// Saddle Up: mounting is the first step; riding the horse out to the purple
/// patch by the far post, with the real steering, ends it.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_saddle_up_ends_at_the_far_post() {
    let (mut hg, s) = play("harness-ev-ride", "ride");
    let horse = first_mob(&hg, MobType::Horse);
    mount(&mut hg, horse);
    hg.ticks(2);
    assert!(!ended(&hg), "sitting on the horse is only the first step");
    assert_eq!(step(&hg), Some(1));
    let pad = cell_centre(s, [25, 0, 0]);
    hg.state.input.key_pressed(KeyCode::KeyW);
    frames_until(&mut hg, "the horse reaches the far post", 30, |hg| {
        let eye = hg.state.players[0].player.eye_pos();
        aim(hg, glam::Vec3::new(pad.x, eye.y, pad.z));
    }, ended);
    hg.state.input.key_released(KeyCode::KeyW);
    let at = mob_pos(&hg, horse);
    assert!((at.x - pad.x).abs() < 2.5 && (at.z - pad.z).abs() < 2.5, "the horse is on the pad: {at}");
    assert_eq!(hg.state.players[0].riding, Some(horse), "still in the saddle");
}

/// Rail Rider: lay the line to the purple block, sit in a cart at the start,
/// and the cart rolling onto the last rail ends it.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_rail_rider_ends_at_the_end_of_the_line() {
    let (mut hg, s) = play("harness-ev-rail", "rail-rider");
    assert_eq!(hg.state.world.get_block(s[0] + 12, s[1] - 1, s[2]), AMETHYST_BLOCK, "the marker ends the path");
    for dx in 2..=12 {
        hg.state.world.set_block(s[0] + dx, s[1], s[2], crate::rail::TRACK);
        hg.state.fire_challenge(ChallengeEvent::PlaceBlock { block: Some(crate::rail::TRACK) });
    }
    let start = (s[0] + 2, s[1], s[2]);
    crate::cart::spawn_cart(&mut hg.state.ecs, start);
    let cart = crate::cart::dispatch_cart(&mut hg.state.ecs, &mut hg.state.world, start, glam::Vec3::X)
        .expect("the parked cart at the start rolls");
    mount(&mut hg, cart);
    assert!(!ended(&hg));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !ended(&hg) {
        hg.ticks(1);
        assert!(std::time::Instant::now() < deadline, "the cart never reached the end of the line");
    }
    let at = mob_pos(&hg, cart);
    assert!(at.x > (s[0] + 11) as f32, "it ended at the far end: {at}");
}

/// Hook and Swing: the hook starts in the off-hand; a shot at the open sky
/// takes nothing and fires nothing; a hook on the beam takes, and reeling in
/// lands the player over the purple top.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_hook_and_swing_hooks_the_beam_and_lands_on_top() {
    let (mut hg, s) = play("harness-ev-hook", "hook-and-swing");
    assert!(crate::grapple::is_hook(hg.state.players[0].offhand.as_ref().map(|st| &st.item)), "the hook starts in the off-hand");
    hg.state.players[0].player.flying = false;
    hg.ticks(2);
    // A missed shot: straight up at the open sky behind the spawn.
    {
        let cam = &mut hg.state.players[0].camera;
        cam.yaw = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI; // facing -x, away from the tower
        cam.pitch = 1.2;
    }
    hg.state.input.key_pressed(KeyCode::KeyG);
    hg.frames(1);
    hg.state.input.key_released(KeyCode::KeyG);
    hg.ticks(3);
    assert!(hg.state.players[0].player.rope.is_none(), "nothing in reach");
    assert_eq!(step(&hg), Some(0), "a missed shot fires nothing");
    // The beam's underside over the cap.
    aim(&mut hg, glam::Vec3::new((s[0] + 9) as f32 + 0.5, (s[1] + 10) as f32, s[2] as f32 + 0.5));
    hg.state.input.key_pressed(KeyCode::KeyG);
    frames_until(&mut hg, "the hook takes the beam", 10, |_| {}, |hg| hg.state.players[0].player.rope.is_some());
    hg.state.input.key_released(KeyCode::KeyG);
    assert_eq!(hg.state.players[0].player.rope.unwrap().cell.to_array(), [s[0] + 9, s[1] + 10, s[2]]);
    assert_eq!(step(&hg), Some(1), "the hook took: the first step is done");
    hg.state.input.key_pressed(KeyCode::Space);
    frames_until(&mut hg, "reeled up over the purple top", 30, |_| {}, ended);
    hg.state.input.key_released(KeyCode::Space);
    let at = hg.state.players[0].player.pos;
    assert!((8.0..11.0).contains(&(at.x - s[0] as f32)) && at.y >= (s[1] + 6) as f32, "over the cap: {at}");
}

/// Up and Away: the arena's blimp starts full, climbs above the tower with
/// Space, steers over the pad and comes down onto it with Crouch.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_up_and_away_flies_the_full_blimp_onto_the_pad() {
    let (mut hg, s) = play("harness-ev-blimp", "up-and-away");
    let blimp = first_mob(&hg, MobType::Blimp);
    assert_eq!(hg.state.ecs.get::<&crate::blimp::BlimpData>(blimp).unwrap().gas, crate::blimp::GAS_FULL, "it starts full");
    mount(&mut hg, blimp);
    hg.ticks(2);
    assert!(!ended(&hg), "climbing in is only the first step");
    let pad = cell_centre(s, [24, 0, 0]);
    let top = (s[1] + 9) as f32; // the pad's upper face
    // Rise clear of the tower first.
    hg.state.input.key_pressed(KeyCode::Space);
    frames_until(&mut hg, "the blimp climbs above the tower", 30, |_| {}, |hg| {
        mob_pos(hg, first_mob(hg, MobType::Blimp)).y > top + 1.5
    });
    hg.state.input.key_released(KeyCode::Space);
    // Steer over the pad.
    hg.state.input.key_pressed(KeyCode::KeyW);
    frames_until(
        &mut hg,
        "the blimp flies over the pad",
        30,
        |hg| {
            let eye = hg.state.players[0].player.eye_pos();
            aim(hg, glam::Vec3::new(pad.x, eye.y, pad.z));
        },
        |hg| {
            let at = mob_pos(hg, first_mob(hg, MobType::Blimp));
            (at.x - pad.x).hypot(at.z - pad.z) < 0.6
        },
    );
    hg.state.input.key_released(KeyCode::KeyW);
    // Come down onto it.
    hg.state.input.key_pressed(KeyCode::ShiftLeft);
    frames_until(&mut hg, "the blimp lands on the pad", 30, |_| {}, ended);
    hg.state.input.key_released(KeyCode::ShiftLeft);
    let at = mob_pos(&hg, blimp);
    assert!(at.y < top + 2.5, "it came down to the pad: {at}");
    assert!(hg.state.ecs.get::<&crate::blimp::BlimpData>(blimp).unwrap().gas < crate::blimp::GAS_FULL, "the ride burned gas");
}

/// Review 2026-12-19 #6: a joined client's body is its prediction of the
/// server's, so arriving on a trial's spot there tells the trial nothing. The
/// spot exists only in the client's copy here, as a prediction that the server
/// never agrees with would.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_joined_client_observes_no_spot_for_a_trial() {
    isolate_saves();
    let (mut hg, mut server, _slot) =
        joined_window_client_mode("ev-joined-spot", crate::action_identity::InventoryMode::Mirror);
    let feet = clear_pad(&mut hg, Some(&mut server));
    let mut def = named_builtin_def("ride").unwrap();
    def.arena = None;
    def.objective = crate::scenario::Objective::Action {
        event: ChallengeEvent::StandOn { block: Some(AMETHYST_BLOCK), mounted: None },
        count: 1,
    };
    hg.state.scenario = Some(crate::scenario::ScenarioState::new(def));
    for _ in 0..4 {
        harness_step(&mut server, &mut hg);
    }
    assert!(!ended(&hg));
    hg.state.world.set_block(feet[0], feet[1] - 1, feet[2], AMETHYST_BLOCK);
    for _ in 0..6 {
        harness_step(&mut server, &mut hg);
    }
    assert!(hg.state.joined(), "still joined");
    assert!(!ended(&hg), "a joined client's arrival is not the trial's");
}
