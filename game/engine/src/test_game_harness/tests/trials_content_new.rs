//! The act-two trials that need no engine code, through the real game: each is
//! launched the way the gallery's Play launches it and its arena checked, then
//! the real rule behind its objective is used (the Feast Table, the Commons
//! Stone) and the trial is seen to end.
use super::*;

fn play_from_lobby(hg: &mut HeadlessGame, token: &str) {
    let def = crate::scenario::named_builtin_def(token).unwrap();
    hg.state.arena_spawn = None;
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
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while hg.state.arena_spawn.is_none() && hg.state.scenario.as_ref().is_none_or(|s| s.def().arena.is_some()) {
        hg.frames(5);
        assert!(std::time::Instant::now() < deadline, "the trial never started");
    }
    hg.frames(5);
}

use super::trials_events::assert_trial_world;

/// The cell the arena was laid round.
fn spawn_cell(hg: &HeadlessGame) -> [i32; 3] {
    let s = hg.state.arena_spawn.expect("the arena was laid").floor().as_ivec3();
    [s.x, s.y, s.z]
}

fn select_item(hg: &mut HeadlessGame, want: impl Fn(&crate::item::ItemStack) -> bool) {
    let slot = (0..9)
        .find(|i| hg.state.players[0].inventory.hotbar_slot(*i).is_some_and(&want))
        .expect("the kit put it on the hotbar");
    hg.state.players[0].hotbar_slot = slot;
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_the_long_table_feasts_the_arena_villagers_and_ends() {
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world("harness-long-table-home");
    assert!(hg.state.leave_world(crate::world_exit::SaveChoice::Save, crate::world_exit::ExitTo::Lobby));
    play_from_lobby(&mut hg, "long-table");
    assert_trial_world(&hg, "long-table", spawn_cell(&hg));
    assert!(!hg.state.scenario.as_ref().unwrap().is_ended());
    let p = hg.state.players[0].player.pos;
    let table = [p.x.floor() as i32 + 2, p.y.floor() as i32, p.z.floor() as i32];
    // Place the table as a player would (the kit's one Feast Table), then hold the bread.
    select_item(&mut hg, |s| s.item.as_block() == Some(crate::block::FEAST_TABLE));
    hg.state.world.set_block(table[0], table[1], table[2], crate::block::FEAST_TABLE);
    hg.state.fire_challenge(crate::scenario::ChallengeEvent::PlaceBlock { block: Some(crate::block::FEAST_TABLE) });
    assert!(!hg.state.scenario.as_ref().unwrap().is_ended(), "the feast is still to come");
    select_item(&mut hg, |s| matches!(s.item, crate::item::Item::Material(crate::item::MaterialId::Bread)));
    assert!(hg.state.use_feast_table(0, table), "the arena villagers are guests, so the feast is held");
    hg.state.fire_challenge(crate::scenario::ChallengeEvent::HoldFeast);
    assert!(hg.state.scenario.as_ref().unwrap().is_ended(), "the trial ends on the feast");
    assert_eq!(hg.state.world.get_block(table[0], table[1], table[2]), crate::block::FEAST_MARKER);
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_common_ground_and_the_bookbinder_launch_and_end() {
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world("harness-act-two-home");
    for token in ["common-ground", "bookbinder"] {
        assert!(hg.state.leave_world(crate::world_exit::SaveChoice::Save, crate::world_exit::ExitTo::Lobby));
        play_from_lobby(&mut hg, token);
        assert_trial_world(&hg, token, spawn_cell(&hg));
        let def = hg.state.scenario.as_ref().unwrap().def().clone();
        // The kit is on the hotbar.
        for k in &def.kit {
            let want = crate::commands::builtins::give::resolve_item(&k.name, 1).unwrap().item;
            assert!(
                (0..9).any(|i| hg.state.players[0].inventory.hotbar_slot(i).is_some_and(|s| s.item == want)),
                "{token}: {} is on the hotbar",
                k.name
            );
        }
        let events: Vec<crate::scenario::ChallengeEvent> = if token == "common-ground" {
            let mut v = vec![crate::scenario::ChallengeEvent::ClaimCommons];
            v.extend(std::iter::repeat_n(crate::scenario::ChallengeEvent::PlaceBlock { block: None }, 8));
            v
        } else {
            vec![
                crate::scenario::ChallengeEvent::CraftItem {
                    item: Some(crate::item_kind::ItemKind::Material(crate::item::MaterialId::Book)),
                },
                crate::scenario::ChallengeEvent::CraftItem { item: Some(crate::item_kind::ItemKind::Book) },
            ]
        };
        for ev in events {
            assert!(!hg.state.scenario.as_ref().unwrap().is_ended(), "{token} ended early");
            hg.state.fire_challenge(ev);
        }
        assert!(hg.state.scenario.as_ref().unwrap().is_ended(), "{token} ends");
    }
}
