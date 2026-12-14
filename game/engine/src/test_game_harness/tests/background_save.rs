//! Saving and leaving while the autosave's own thread is still writing, through
//! the real game (local GPU; Spec 02 §8.4).
use super::*;
use crate::background_save::tests::first_on_the_save_thread;
use crate::save::{self, WorldsRootGuard};
use crate::world_exit::{ExitTo, SaveChoice};
use std::thread::JoinHandle;

/// Start the game's autosave and stop it where it first changes the folder. It
/// goes on once the game waits for it, and the thread returned says if it did.
pub(super) fn held_autosave(game: &mut HeadlessGame) -> JoinHandle<bool> {
    let dir = save::world_dir(&game.state.world_name);
    let held = crate::save_fence::hold::hold(&dir);
    game.state.autosave_live_world();
    assert!(held.wait_arrived(), "the autosave never began: {:?}", game.state.toast.as_ref().map(|t| &t.0));
    crate::save_busy::tests::release_once_waited(&dir, held)
}

/// Where player one stands, and the planks they carry, in the copy that opens.
fn opened(name: &str) -> (f32, u32) {
    let mut world = crate::world::World::new();
    let policy = crate::world_open::AutosavePolicy::PreferKeepStale;
    let crate::world_open::OpenedWorld::Loaded { save: record, .. } =
        crate::world_open::open_world(name, &mut world, policy).expect("it opens")
    else {
        panic!("no world")
    };
    let mut inventory = crate::inventory::Inventory::new();
    save::restore_inventory(&mut inventory, &record.players[0].inventory);
    let planks = crate::item::ItemStack::new_block(crate::block::OAK_PLANKS, 1).item;
    let carried = inventory.slots_iter().flatten().filter(|s| s.item == planks).map(|s| u32::from(s.count)).sum();
    (record.players[0].x, carried)
}

fn assert_no_journal(name: &str) {
    for left in [".save-undo", ".save-preparing"] {
        assert!(!save::world_dir(name).join(left).exists(), "{left}");
    }
}

fn failing_disk() {
    first_on_the_save_thread(|| {
        crate::fsync::tests::fail_batched_sync(Some(1));
    });
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas — run: cargo test -- --ignored game_harness"]
fn game_harness_every_way_out_waits_for_an_autosave_under_way() {
    #[derive(Debug, PartialEq)]
    enum Way {
        Save,
        SaveAndQuit,
        QuitWithoutSaving,
        Close,
    }
    let _worlds = WorldsRootGuard::new("background-ways");
    for (i, way) in [Way::Save, Way::SaveAndQuit, Way::QuitWithoutSaving, Way::Close].into_iter().enumerate() {
        let name = format!("way{i}");
        let mut game = HeadlessGame::boot_into_world(&name);
        game.state.save_live_world().unwrap();
        let saved = opened(&name).0;
        // The autosave takes one place, and the player moves on while it writes.
        game.state.players[0].player.pos.x = saved + 1.0;
        let released = held_autosave(&mut game);
        game.state.players[0].player.pos.x = saved + 2.0;
        game.state.toast = None;
        match way {
            Way::Save => game.state.pause_save(),
            Way::SaveAndQuit => assert!(game.state.leave_world(SaveChoice::Save, ExitTo::Lobby)),
            Way::QuitWithoutSaving => assert!(game.state.leave_world(SaveChoice::Discard, ExitTo::Lobby)),
            Way::Close => assert!(game.state.close_window()),
        }
        assert!(released.join().unwrap(), "{way:?} went ahead during the autosave");
        assert!(game.state.background_save.is_none(), "{way:?}");
        assert!(!save::has_autosave(&name), "{way:?}: superseded, or discarded");
        assert_no_journal(&name);
        let expected = if way == Way::QuitWithoutSaving { saved } else { saved + 2.0 };
        assert_eq!(opened(&name).0, expected, "{way:?}");
        if way == Way::Save {
            assert!(game.state.toast.is_none(), "nothing went wrong");
        }
    }
}

/// One autosave landed, the next fails while the player leaves without saving.
/// The failure is heard before deciding, so the good autosave is kept.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas — run: cargo test -- --ignored game_harness"]
fn game_harness_leaving_during_an_autosave_that_fails_keeps_the_one_before() {
    let _worlds = WorldsRootGuard::new("background-leave-fails");
    let name = "leave";
    let mut game = HeadlessGame::boot_into_world(name);
    game.state.save_live_world().unwrap();
    game.state.players[0].player.pos.x += 1.0;
    let kept = game.state.players[0].player.pos.x;
    game.state.autosave_live_world();
    game.state.finish_background_save();
    game.state.players[0].player.pos.x += 1.0;
    failing_disk();
    let released = held_autosave(&mut game);
    assert!(game.state.leave_world(SaveChoice::Discard, ExitTo::Lobby));
    assert!(released.join().unwrap());
    assert!(save::has_autosave(name));
    assert_eq!(opened(name).0, kept);
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas — run: cargo test -- --ignored game_harness"]
fn game_harness_a_failed_autosave_is_told_once_and_the_next_one_lands() {
    let _worlds = WorldsRootGuard::new("background-told");
    let name = "told";
    let mut game = HeadlessGame::boot_into_world(name);
    clear_pad(&mut game, None); // so there is a section to copy
    game.state.save_live_world().unwrap();
    failing_disk();
    game.state.toast = None;
    game.state.autosave_live_world();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while game.state.background_save.is_some() {
        assert!(std::time::Instant::now() < deadline, "no frame settled it");
        game.frames(1);
    }
    let (toast, _) = game.state.toast.take().expect("the player is told");
    assert!(toast.starts_with("Couldn't save: ") && toast.ends_with("Your last save is safe."), "{toast}");
    game.frames(3);
    let again = game.state.toast.as_ref().is_some_and(|t| t.0.starts_with("Couldn't save"));
    assert!(!again, "told twice");
    assert!(game.state.session_saves.keeps_autosave());

    // Too large to copy: saved before the call returns, as a manual save is.
    crate::background_save::tests::with_most_sections(0, || game.state.autosave_live_world());
    assert!(game.state.background_save.is_none());
    assert!(save::has_autosave(name));
}

/// Capturing a build asks for a save at the next tick. Asked for during one, it
/// waits its turn, and what was captured is in the save that follows.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas — run: cargo test -- --ignored game_harness"]
fn game_harness_a_save_asked_for_during_one_follows_it() {
    let _worlds = WorldsRootGuard::new("background-follows");
    let name = "follows";
    let mut game = HeadlessGame::boot_into_world(name);
    clear_pad(&mut game, None);
    game.state.save_live_world().unwrap();
    let dir = save::world_dir(name);
    let held = crate::save_fence::hold::hold(&dir);
    game.state.autosave_counter = 5999;
    game.ticks(1);
    assert_eq!(game.state.autosave_counter, 0);
    assert!(held.wait_arrived());

    game.state.players[0]
        .inventory
        .set_slot(5, Some(crate::item::ItemStack::new_block(crate::block::OAK_PLANKS, 3)));
    game.state.autosave_counter = 6000;
    game.ticks(2);
    assert!(game.state.autosave_counter >= 6000, "still asked for");
    held.release();
    game.state.finish_background_save();
    assert_eq!(opened(name).1, 0, "the first took its moment before");

    game.ticks(1);
    assert_eq!(game.state.autosave_counter, 0);
    game.state.finish_background_save();
    assert_eq!(opened(name).1, 3);
}
