//! Drive the real hosted save, published joiners, recovery and discard paths.
use super::*;

fn host() -> GameServer {
    let mut s = rig();
    hold(&mut s, 3);
    save_by(Route::HostSave, &s).unwrap();
    hold(&mut s, 12);
    save_by(Route::HostAutosave, &s).unwrap();
    hold(&mut s, 20);
    s
}

fn prefer_autosave() {
    let root = world_dir(NAME);
    let newer = fs::metadata(root.join("world.dat"))
        .unwrap()
        .modified()
        .unwrap()
        + std::time::Duration::from_secs(2);
    fs::OpenOptions::new()
        .write(true)
        .open(root.join("autosave/world.dat"))
        .unwrap()
        .set_modified(newer)
        .unwrap();
}

#[test]
fn damaged_autosave_restores_the_original_manual_records_even_mid_publish() {
    for cut in [
        None,
        Some(Cut::AfterCommit),
        Some(Cut::DuringPublish(1)),
        Some(Cut::BeforeRemoval),
    ] {
        let _root = WorldsRootGuard::new("published-auto");
        let s = host();
        match cut {
            Some(cut) => cut_short(cut, || save_by(Route::HostAutosave, &s)),
            None => save_by(Route::HostAutosave, &s).unwrap(),
        }
        drop(s);
        prefer_autosave();
        fs::create_dir_all(world_dir(NAME).join("autosave/chunks/9_9_9.chunk")).unwrap();
        for _ in 0..2 {
            assert_pair(
                load(AutosavePolicy::Prefer),
                3,
                "manual records and chest after fallback",
            );
        }
        assert!(!staging().exists());
        assert!(!crate::save::has_autosave(NAME));
    }
}

#[test]
fn an_interrupted_switch_can_be_retried_in_either_direction() {
    for policy in [AutosavePolicy::Prefer, AutosavePolicy::Ignore] {
        let _root = WorldsRootGuard::new("published-interrupted");
        let s = host();
        save_by(Route::HostAutosave, &s).unwrap();
        prefer_autosave();
        CUT.set(Some(Cut::DuringRestore(1)));
        let opening = open_world(NAME, &mut World::new(), AutosavePolicy::Ignore);
        CUT.set(None);
        assert!(opening.is_err());
        assert_pair(
            load(policy),
            if policy == AutosavePolicy::Ignore {
                3
            } else {
                20
            },
            "retry",
        );
        assert_pair(load(AutosavePolicy::Ignore), 3, "dedicated server");
        assert_pair(load(AutosavePolicy::Prefer), 20, "client");
        crate::save::clear_autosave(NAME);
        assert!(!crate::save::has_autosave(NAME));
        assert_pair(load(AutosavePolicy::Prefer), 3, "explicit discard");
    }
}

#[test]
fn independent_leave_write_refuses_a_switch_without_changing_any_player() {
    let _root = WorldsRootGuard::new("published-independent");
    let mut s = host();
    save_by(Route::HostAutosave, &s).unwrap();
    s.players[1].inventory.set_slot(0, stack(7));
    s.save_joiner(1).unwrap();
    let before = tree();
    assert!(open_world(NAME, &mut World::new(), AutosavePolicy::Ignore).is_err());
    crate::save::clear_autosave(NAME);
    assert_eq!(tree(), before);
    assert_eq!(KEYS.map(saved_stone), [20, 7]);
}

#[test]
fn only_the_matched_generation_may_replace_a_joiner() {
    let _root = WorldsRootGuard::new("published-wrong-generation");
    let s = host();
    save_by(Route::HostAutosave, &s).unwrap();
    let dir = world_dir(NAME);
    fs::copy(dir.join("autosave/world.dat"), dir.join("world.dat")).unwrap();
    prefer_autosave();
    let before = tree();
    assert!(open_world(NAME, &mut World::new(), AutosavePolicy::Ignore).is_err());
    assert_eq!(tree(), before);
}

#[test]
fn a_dedicated_commit_supersedes_the_old_pair_without_losing_its_own_joiners() {
    let _root = WorldsRootGuard::new("published-dedicated");
    let mut s = host();
    assert_pair(load(AutosavePolicy::Ignore), 3, "the original manual pair");
    hold(&mut s, 15);
    save_by(Route::Server, &s).unwrap();
    assert!(crate::save::has_autosave(NAME));
    assert_pair(load(AutosavePolicy::Ignore), 15, "the dedicated pair");
    assert!(select(&world_dir(NAME), Commit::Autosave).is_err());
    crate::save::clear_autosave(NAME);
    assert!(!crate::save::has_autosave(NAME));
    assert_pair(
        load(AutosavePolicy::Prefer),
        15,
        "discard keeps the server's pair",
    );
}

#[test]
fn an_unreadable_recovery_file_stops_the_switch_and_a_manual_commit_supersedes_it() {
    let _root = WorldsRootGuard::new("published-unreadable");
    let s = host();
    let copies = world_dir(NAME).join("autosave").join(COPIES);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&copies).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    fs::write(copies, b"broken").unwrap();
    assert!(open_world(NAME, &mut World::new(), AutosavePolicy::Ignore).is_err());
    assert_eq!(KEYS.map(saved_stone), [12, 12]);
    save_by(Route::HostSave, &s).unwrap();
    assert_pair(load(AutosavePolicy::Prefer), 20, "superseding save");
}

#[test]
fn the_manual_copy_remembers_a_missing_record_and_a_fork_omits_the_backups() {
    let _root = WorldsRootGuard::new("published-absence");
    let mut s = rig();
    hold(&mut s, 0);
    save_by(Route::HostSave, &s).unwrap();
    let first = s.joiner_path(KEYS[0]);
    fs::remove_file(&first).unwrap();
    hold(&mut s, 12);
    save_by(Route::HostAutosave, &s).unwrap();
    prefer_autosave();
    assert_eq!(saved_stone(KEYS[0]), 12);
    let fork = crate::save::fork_world(NAME, NAME).unwrap();
    assert!(!world_dir(&fork).join("autosave").join(COPIES).exists());
    assert_pair(
        load(AutosavePolicy::Ignore),
        0,
        "before the new player joined",
    );
    assert!(!first.exists());
    assert_pair(load(AutosavePolicy::Prefer), 12, "after joining");
}

#[test]
fn a_personal_record_for_another_player_never_lands_on_a_switch() {
    use crate::progression::{GameplayBinding, WorldPlayer};
    let _root = WorldsRootGuard::new("published-binding");
    let mut s = rig();
    save_by(Route::HostSave, &s).unwrap();
    let wrong = GameplayBinding::WorldLocal {
        scope: [17; 16],
        player: WorldPlayer::Npub(KEYS[0]),
    };
    let mut record = JoinerSave::capture(&s.players[1], s.calendar_id);
    record.personal = Some(crate::joiner_save::BoundPersonal::fresh(wrong).unwrap());
    fs::write(s.joiner_path(KEYS[1]), record.encode().unwrap()).unwrap();
    hold(&mut s, 16);
    save_by(Route::HostAutosave, &s).unwrap();
    let before = tree();
    assert!(open_world(NAME, &mut World::new(), AutosavePolicy::Ignore).is_err());
    assert_eq!(tree(), before, "refuse before changing the first player");
}

#[test]
fn same_world_bytes_never_publish_an_autosave_stage_on_a_manual_open() {
    let _root = WorldsRootGuard::new("published-identical");
    let mut s = rig();
    hold(&mut s, 10);
    save_by(Route::HostSave, &s).unwrap();
    // The stone only moves between joiners. Nothing in world.dat changes.
    s.players[0].inventory.set_slot(0, stack(15));
    s.players[1].inventory.set_slot(0, stack(5));
    cut_short(Cut::AfterCommit, || save_by(Route::HostAutosave, &s));
    let root = world_dir(NAME);
    assert_eq!(
        fs::read(root.join("world.dat")).unwrap(),
        fs::read(root.join("autosave/world.dat")).unwrap()
    );
    prefer_autosave();
    assert_pair(load(AutosavePolicy::Ignore), 10, "manual opening");
    assert_eq!(load(AutosavePolicy::Prefer), (40, [15, 5]));
}
