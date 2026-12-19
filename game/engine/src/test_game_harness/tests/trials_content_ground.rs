//! P0-3 confirm step: does a trial that names no world shape get ground under
//! its arena on five fresh random worlds? (Launched the way the gallery's Play
//! launches it: a lobby `PlayScenario`.) The campfire in First Light must have
//! a solid block under it, and each Raiders at the Gate brigand's cell must be
//! air with ground under its feet. It prints the numbers it saw.
use super::*;

fn play_from_lobby(hg: &mut HeadlessGame, def: crate::scenario::ScenarioDef) {
    hg.state.pending_menu_action =
        Some((crate::menu::MenuAction::PlayScenario { def: Box::new(def) }, web_time::Instant::now()));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
    loop {
        hg.state.update_and_render();
        if matches!(hg.state.mode, GameMode::Playing) && hg.state.pending_menu_action.is_none() {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "never reached Playing");
    }
    // The arena is laid on the first play tick (ticks are wall-clock paced).
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    hg.state.arena_spawn = None;
    while hg.state.arena_spawn.is_none() {
        hg.frames(5);
        assert!(std::time::Instant::now() < deadline, "the arena was never laid");
    }
    // Let the arena's chunks settle.
    hg.frames(5);
}

/// Block ids down a column from two cells above `y` to three below, top first.
fn column(w: &crate::world::World, x: i32, y: i32, z: i32) -> Vec<u16> {
    (-3..=2).rev().map(|dy| w.get_block(x, y + dy, z)).collect()
}

fn solid_ground(id: u16) -> bool {
    id != crate::block::AIR && !crate::block::is_fluid(id)
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_arena_trials_have_ground_on_five_seeds() {
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world("harness-ground-home");
    let mut bad = Vec::new();
    for run in 0..5 {
        assert!(hg.state.leave_world(crate::world_exit::SaveChoice::Save, crate::world_exit::ExitTo::Lobby));
        // First Light: the campfire is arena cell [6,-1,1]; its ground is [6,-2,1].
        play_from_lobby(&mut hg, crate::scenario::named_builtin_def("onboarding").unwrap());
        let sp = hg.state.arena_spawn.expect("arena laid");
        let o = (sp.x.floor() as i32, sp.y.floor() as i32, sp.z.floor() as i32);
        let w = &hg.state.world;
        let fire = w.get_block(o.0 + 6, o.1 - 1, o.2 + 1);
        let under = w.get_block(o.0 + 6, o.1 - 2, o.2 + 1);
        let spawn_ground = w.get_block(o.0, o.1 - 1, o.2);
        let fire_is_fire = fire == crate::block::CAMPFIRE || fire == crate::block::CAMPFIRE_UNLIT;
        eprintln!(
            "GROUND onboarding run {run}: spawn y {} (block under spawn {spawn_ground}); campfire cell {fire} ({fire_is_fire}), under it {under} (solid {}); column at the fire, top first {:?}",
            o.1,
            solid_ground(under),
            column(w, o.0 + 6, o.1 - 1, o.2 + 1)
        );
        if !(fire_is_fire && solid_ground(under)) {
            bad.push(format!("onboarding run {run}: the campfire has no ground under it"));
        }

        assert!(hg.state.leave_world(crate::world_exit::SaveChoice::Save, crate::world_exit::ExitTo::Lobby));
        play_from_lobby(&mut hg, crate::scenario::named_builtin_def("kill").unwrap());
        let sp = hg.state.arena_spawn.expect("arena laid");
        let o = (sp.x.floor() as i32, sp.y.floor() as i32, sp.z.floor() as i32);
        let w = &hg.state.world;
        // The three brigands stand at offsets 5 and 5 and 6 (fanned 0.8 apart), feet at dy 0.
        for dx in [5, 6] {
            let (x, y, z) = (o.0 + dx, o.1, o.2);
            let (cell, head, ground) = (w.get_block(x, y, z), w.get_block(x, y + 1, z), w.get_block(x, y - 1, z));
            eprintln!(
                "GROUND kill run {run}: spawn y {} brigand column x+{dx}: feet {cell}, head {head}, ground {ground}; column top first {:?}",
                o.1,
                column(w, x, y, z)
            );
            if cell != crate::block::AIR || head != crate::block::AIR || !solid_ground(ground) {
                bad.push(format!("kill run {run} x+{dx}: feet {cell}, head {head}, ground {ground}"));
            }
        }
    }
    eprintln!("GROUND problems: {}", bad.len());
    for b in &bad {
        eprintln!("GROUND   {b}");
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
