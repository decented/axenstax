//! A save cut short at each step, then a load: a matching pair of `world.dat`
//! and sidecars, with no item duplicated or lost.

use super::*;
use crate::background_save::{Job, Running};
use crate::chest::ChestData;
use crate::item::ItemStack;
use crate::joiner_save::JoinerSave;
use crate::player_slot::PlayerSlot;
use crate::save::{world_dir, WorldsRootGuard};
use crate::server::GameServer;
use crate::world::World;
use crate::world_open::{open_world, AutosavePolicy, OpenedWorld};
use sha2::{Digest, Sha256};
use std::fs;

const NAME: &str = "stage";
const CHEST: (i32, i32, i32) = (1, 70, 1);
/// The stone in the world, whoever holds it.
const STONE: u8 = 60;
const KEYS: [[u8; 32]; 2] = [[1; 32], [2; 32]];

fn stack(n: u8) -> Option<ItemStack> {
    (n > 0).then(|| ItemStack::new_block(crate::block::STONE, n))
}

/// Two joiners and a chest holding all the stone.
fn rig() -> GameServer {
    let mut s = GameServer::new(2, NAME.into(), 42);
    for (sp, key) in s.players.iter_mut().zip(KEYS) {
        sp.server_simulated = true;
        sp.verified_pubkey = Some(key);
        sp.enter_world();
    }
    s.world.insert_chest(CHEST, ChestData::default());
    hold(&mut s, 0);
    s
}

/// Each joiner holds `each`; the chest holds the rest.
fn hold(s: &mut GameServer, each: u8) {
    s.world.chest_at_mut(CHEST).unwrap().slots[0] = stack(STONE - 2 * each);
    for sp in &mut s.players {
        sp.inventory.set_slot(0, stack(each));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Route {
    /// `GameServer::try_save`: a dedicated server, `--keep-world`, a role cut.
    Server,
    /// A host's own save (`GameState::save_live_world`).
    HostSave,
    /// A host's autosave, written on the game thread: a world too large to copy.
    HostAutosave,
    /// A host's autosave as it usually is, on a thread of its own.
    Background,
    /// The dedicated server's periodic save, on a thread of its own.
    Dedicated,
}

fn save_by(route: Route, s: &GameServer) -> Result<(), String> {
    let slot = PlayerSlot::new(0, glam::Vec3::new(0.0, 70.0, 0.0), 1.0);
    let seats = std::slice::from_ref(&slot);
    // The preflight the game passes (`GameState::save_live_world`, the game loop's autosave).
    let preflight = || crate::save::check_world_save_size(&s.world, seats, 42, &[], &[], None, None);
    match route {
        Route::Server => s.try_save(),
        Route::HostSave => s.save_with_joiners(preflight, |hook: &mut crate::save::BeforeCommit<'_>| {
            crate::save::save_world_superseding_autosave_with(NAME, &s.world, seats, 42, &[], &[], None, None, hook)
        }),
        Route::HostAutosave => s.save_with_joiners(preflight, |hook: &mut crate::save::BeforeCommit<'_>| {
            crate::save::autosave_world_with(NAME, &s.world, seats, 42, &[], &[], None, None, hook)
        }),
        Route::Background => {
            // A cut belongs to one thread, so carry this one's across.
            let at = CUT.get();
            crate::background_save::tests::first_on_the_save_thread(move || CUT.set(at));
            let done = Running::start(taken(s))?.finish();
            done.tell(s);
            done.saved.map(|_| ())
        }
        Route::Dedicated => {
            let at = CUT.get();
            crate::background_save::tests::first_on_the_save_thread(move || CUT.set(at));
            assert!(s.start_background_save()?, "a small world that has been saved is copied");
            s.join_background_save().expect("one under way")
        }
    }
}

/// This moment of the host's world, its joiners' records included.
fn taken(s: &GameServer) -> Job {
    let slot = PlayerSlot::new(0, glam::Vec3::new(0.0, 70.0, 0.0), 1.0);
    let parts = crate::background_save::tests::parts();
    crate::background_save::take(NAME, &s.world, std::slice::from_ref(&slot), 42, &parts, Some(s))
        .unwrap()
        .expect("a small world is copied")
}

fn saved_stone(key: [u8; 32]) -> u8 {
    let path = crate::handover::live::personal_adapter::path(&world_dir(NAME), key);
    match fs::read(&path) {
        Ok(bytes) => {
            let saved = JoinerSave::decode(&bytes).expect("a whole sidecar");
            saved.window().unwrap().inv.slot(0).map_or(0, |s| s.count)
        }
        Err(_) => 0,
    }
}

/// What a load finds: the chest, and each joiner's sidecar.
fn load(policy: AutosavePolicy) -> (u8, [u8; 2]) {
    let mut world = World::new();
    let opened = open_world(NAME, &mut world, policy).expect("the world opens");
    let chest = match opened {
        OpenedWorld::New => STONE,
        OpenedWorld::Loaded { .. } => world.chest_at(CHEST).expect("a chest").slots[0].as_ref().map_or(0, |s| s.count),
    };
    (chest, KEYS.map(saved_stone))
}

/// `(chest, each joiner)` is the state of one save, whole.
fn assert_pair(found: (u8, [u8; 2]), each: u8, why: &str) {
    assert_eq!(found, (STONE - 2 * each, [each, each]), "{why}");
}

fn cut_short(at: Cut, save: impl FnOnce() -> Result<(), String>) {
    CUT.with(|c| c.set(Some(at)));
    let saved = save();
    CUT.with(|c| c.set(None));
    assert!(saved.as_ref().is_err_and(|e| e.contains("cut short")), "{at:?}: the save stopped there: {saved:?}");
}

fn staging() -> std::path::PathBuf {
    world_dir(NAME).join(STAGED_JOINERS)
}

/// The cut, then the load. Before the commit the world is the old save whole;
/// from the commit on, the new one.
fn crash_at(route: Route, at: Cut, policy: AutosavePolicy, before: u8, after: u8) {
    let _root = WorldsRootGuard::new(&format!("stage-{route:?}-{at:?}"));
    let mut s = rig();
    hold(&mut s, before);
    if matches!(route, Route::HostAutosave | Route::Background) {
        save_by(Route::HostSave, &s).expect("the last save");
        // Model a filesystem that reports the last manual save at the
        // same time or later than the autosave we are about to write.
        let data = world_dir(NAME).join("world.dat");
        fs::File::options().write(true).open(data).unwrap()
            .set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(30))
            .unwrap();
    } else {
        s.try_save().expect("the last save");
    }
    assert_pair(load(policy), before, "the fixture");
    hold(&mut s, after);
    cut_short(at, || save_by(route, &s));
    drop(s);
    let expect = if at == Cut::BeforeCommit { before } else { after };
    assert_pair(load(policy), expect, &format!("{route:?} cut at {at:?}"));
    assert!(!staging().exists(), "{route:?} {at:?}: recovery leaves no stage");
}

const CUTS: [Cut; 4] = [Cut::BeforeCommit, Cut::AfterCommit, Cut::DuringPublish(1), Cut::BeforeRemoval];

#[test]
fn a_server_save_cut_short_anywhere_loads_as_a_matching_pair() {
    for at in CUTS {
        for route in [Route::Server, Route::Dedicated] {
            crash_at(route, at, AutosavePolicy::Ignore, 0, 20); // taken out of the chest
            crash_at(route, at, AutosavePolicy::Ignore, 20, 5); // put back
        }
    }
}

#[test]
fn a_hosts_save_cut_short_anywhere_loads_as_a_matching_pair() {
    for at in CUTS {
        crash_at(Route::HostSave, at, AutosavePolicy::Prefer, 0, 20);
        crash_at(Route::HostSave, at, AutosavePolicy::Prefer, 20, 5);
    }
}

#[test]
fn a_hosts_autosave_cut_short_anywhere_loads_as_a_matching_pair() {
    for route in [Route::HostAutosave, Route::Background] {
        for at in CUTS {
            crash_at(route, at, AutosavePolicy::Prefer, 0, 20);
            crash_at(route, at, AutosavePolicy::Prefer, 20, 5);
        }
    }
}

/// Joiners go on moving stone, and one of them leaves, while the autosave writes.
/// It holds the bags and the chest as they were taken, and the next holds the rest.
#[test]
fn what_joiners_do_during_a_background_save_is_whole_in_the_next() {
    let _root = WorldsRootGuard::new("stage-background-play");
    let mut s = rig();
    hold(&mut s, 3);
    save_by(Route::HostSave, &s).unwrap();
    hold(&mut s, 20);
    let (job, waits) = crate::fsync::tests::count_syncs(|| taken(&s));
    assert_eq!(waits, 0, "the game thread waits for no disk");
    let (running, held) = crate::background_save::tests::start_held(job);
    hold(&mut s, 5);
    s.retain_departure(0).unwrap();
    s.players[0].connected = false;
    held.release();
    let done = running.finish();
    done.tell(&s);
    done.saved.unwrap();
    assert!(s.departures.waiting(KEYS[0]), "left after the save was taken");
    let name = s.joiner_path(KEYS[0]).file_name().unwrap().to_str().unwrap().to_owned();
    let on_disk: [u8; 32] = Sha256::digest(fs::read(s.joiner_path(KEYS[0])).unwrap()).into();
    assert_eq!(s.stored_records.joiner_digest(&name), Some(on_disk), "the server knows what landed");
    assert_pair(load(AutosavePolicy::Prefer), 20, "the moment it was taken");
    save_by(Route::Background, &s).unwrap();
    assert!(!s.departures.waiting(KEYS[0]), "and saved now");
    assert_pair(load(AutosavePolicy::Prefer), 5, "the next save");
}

/// The same on a dedicated server, whose players are never asked to wait. A save that
/// must land now waits for the one under way, and knows every file it wrote.
#[test]
fn what_players_do_during_a_dedicated_save_is_whole_in_the_next() {
    let _root = WorldsRootGuard::new("stage-dedicated-play");
    let dir = world_dir(NAME);
    let mut s = rig();
    hold(&mut s, 3);
    assert!(s.save_in_background(), "a first save is written there and then");
    assert!(s.background_save.borrow().is_none());
    assert_pair(load(AutosavePolicy::Ignore), 3, "the first save");

    // One more block, in a section with no file yet.
    let shed = (40, 197, 40);
    s.world.set_block(shed.0, shed.1, shed.2, crate::block::OAK_PLANKS);
    hold(&mut s, 20);
    let held = crate::save_fence::hold::hold(&dir);
    let (started, waits) = crate::fsync::tests::count_syncs(|| s.save_in_background());
    assert!(started);
    assert_eq!(waits, 0, "the server's thread waits for no disk");
    assert!(held.wait_arrived());
    hold(&mut s, 5);
    s.world.set_block(shed.0, shed.1, shed.2, crate::block::AIR);
    s.retain_departure(0).unwrap();
    s.players[0].connected = false;
    assert!(!s.save_in_background(), "one at a time");
    let released = crate::save_busy::tests::release_once_waited(&dir, held);
    s.finish_background_save();
    assert!(released.join().unwrap());
    assert!(s.departures.waiting(KEYS[0]), "left after the save was taken");
    assert_pair(load(AutosavePolicy::Ignore), 20, "the moment it was taken");

    assert!(s.save_in_background());
    s.try_save().unwrap();
    assert!(s.background_save.borrow().is_none());
    assert!(!s.departures.waiting(KEYS[0]), "and saved now");
    assert_pair(load(AutosavePolicy::Ignore), 5, "the next save");
    let mut world = World::new();
    open_world(NAME, &mut world, AutosavePolicy::Ignore).unwrap();
    assert_eq!(world.get_block(shed.0, shed.1, shed.2), crate::block::AIR, "mined out while it saved");
}

/// A save that fails, or lands and then can't publish the bags, lets nobody go.
#[test]
fn a_background_save_cut_short_keeps_departed_players_for_the_next() {
    for (route, last, policy) in [
        (Route::Background, Route::HostSave, AutosavePolicy::Prefer),
        (Route::Dedicated, Route::Server, AutosavePolicy::Ignore),
    ] {
        for at in CUTS {
            let _root = WorldsRootGuard::new("stage-background-kept");
            let mut s = rig();
            hold(&mut s, 3);
            save_by(last, &s).unwrap();
            hold(&mut s, 20);
            s.retain_departure(0).unwrap();
            s.players[0].connected = false;
            cut_short(at, || save_by(route, &s));
            assert!(s.departures.waiting(KEYS[0]), "{route:?} {at:?}");
            save_by(route, &s).unwrap();
            assert!(!s.departures.pending(), "{route:?} {at:?}");
            assert_pair(load(policy), 20, &format!("{route:?} after {at:?}"));
        }
    }
}

/// A loader that skips the autosave reads the older save, so the autosave's
/// stage is for a commit it isn't reading.
#[test]
fn a_stage_for_the_autosave_is_dropped_by_a_load_of_world_dat() {
    let _root = WorldsRootGuard::new("stage-autosave-ignored");
    let mut s = rig();
    hold(&mut s, 3);
    save_by(Route::HostSave, &s).unwrap();
    hold(&mut s, 20);
    cut_short(Cut::AfterCommit, || save_by(Route::HostAutosave, &s));
    drop(s);
    assert_pair(load(AutosavePolicy::Ignore), 3, "the older save, whole");
    assert!(!staging().exists());
}

/// An autosave that fails to load falls back to the older save, so its stage
/// must not have published on the way past.
#[test]
fn a_stage_for_an_autosave_that_fails_to_load_is_dropped_with_it() {
    let _root = WorldsRootGuard::new("stage-autosave-torn");
    let dir = world_dir(NAME);
    let mut s = rig();
    s.world.set_block(1, 70, 1, crate::block::STONE);
    hold(&mut s, 3);
    save_by(Route::HostSave, &s).unwrap();
    hold(&mut s, 20);
    cut_short(Cut::AfterCommit, || save_by(Route::HostAutosave, &s));
    drop(s);
    // Its chunks can't be read, so the load fails after its world.dat decodes.
    let chunks = dir.join("autosave/chunks");
    fs::create_dir_all(chunks.join("9_9_9.chunk")).unwrap();
    assert_pair(load(AutosavePolicy::Prefer), 3, "the older save, whole");
    assert!(!staging().exists());
}

#[test]
fn a_first_save_cut_short_anywhere_loads_as_a_matching_pair() {
    for at in CUTS {
        let _root = WorldsRootGuard::new(&format!("stage-first-{at:?}"));
        let mut s = rig();
        hold(&mut s, 20);
        cut_short(at, || s.try_save());
        drop(s);
        // Before the commit there is no saved world: no chest, no sidecars.
        let expect = if at == Cut::BeforeCommit { 0 } else { 20 };
        assert_pair(load(AutosavePolicy::Ignore), expect, &format!("first save cut at {at:?}"));
        if at == Cut::BeforeCommit {
            // Still a new world, so no load ran: the next save drops the stage.
            assert!(staging().exists());
            settle(&world_dir(NAME), Commit::Either, &mut |_, _| {}).unwrap();
        }
        assert!(!staging().exists());
    }
}

#[test]
fn a_stale_stage_is_discarded() {
    let _root = WorldsRootGuard::new("stage-stale");
    let dir = world_dir(NAME);
    let mut s = rig();
    hold(&mut s, 3);
    s.try_save().unwrap();
    let on_disk = fs::read(crate::handover::live::personal_adapter::path(&dir, KEYS[0])).unwrap();

    // For a world.dat that never committed.
    let later = Row { name: format!("{}.dat", crate::hosted_server::pubkey_to_npub(&KEYS[0])), bytes: b"later".to_vec() };
    stage(&dir, &[later], b"a world.dat that never committed").unwrap();
    assert!(staging().join(MARKER).is_file(), "the fixture staged");
    assert_pair(load(AutosavePolicy::Ignore), 3, "the old sidecars stand");
    assert!(!staging().exists(), "and the stage is gone");

    // Cut short before its marker: nothing says what it belongs to.
    fs::create_dir(staging()).unwrap();
    fs::write(staging().join("npub1half.dat"), b"half").unwrap();
    assert_pair(load(AutosavePolicy::Ignore), 3, "the old sidecars stand");
    assert!(!staging().exists());
    assert!(!dir.join("joiners/npub1half.dat").exists());
    assert_eq!(fs::read(crate::handover::live::personal_adapter::path(&dir, KEYS[0])).unwrap(), on_disk);

    // A marker that isn't one.
    fs::create_dir(staging()).unwrap();
    fs::write(staging().join(MARKER), b"not a digest").unwrap();
    fs::write(staging().join("npub1half.dat"), b"half").unwrap();
    assert_pair(load(AutosavePolicy::Ignore), 3, "the old sidecars stand");
    assert!(!dir.join("joiners/npub1half.dat").exists());
}

#[test]
fn an_unreadable_stage_marker_preserves_a_committed_deposit_until_repair() {
    for at in [Cut::AfterCommit, Cut::DuringPublish(1)] {
        let _root = WorldsRootGuard::new("stage-marker-read");
        let mut s = rig();
        s.world.set_block(CHEST.0, CHEST.1, CHEST.2, crate::block::CHEST);
        hold(&mut s, 20);
        save_by(Route::HostSave, &s).unwrap();
        hold(&mut s, 3);
        cut_short(at, || save_by(Route::HostSave, &s));
        drop(s);

        // On Unix opening a directory as a file succeeds but reading it fails.
        // This used to discard the remaining debits and reopen the credited chest.
        let marker = staging().join(MARKER);
        let aside = world_dir(NAME).join("held-marker");
        fs::rename(&marker, &aside).unwrap();
        fs::create_dir(&marker).unwrap();
        let before = tree();
        let refused = open_world(NAME, &mut World::new(), AutosavePolicy::Prefer).unwrap_err();
        assert!(refused.contains(MARKER), "{refused}");
        assert_eq!(tree(), before);
        fs::remove_dir(&marker).unwrap();
        fs::rename(aside, marker).unwrap();
        assert_pair(load(AutosavePolicy::Prefer), 3, "the committed deposit");
        assert!(!staging().exists());
    }
}

/// Every file under the world, with its bytes.
fn tree() -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    let mut stack = vec![world_dir(NAME)];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                found.push((path.clone(), Vec::new()));
                stack.push(path);
            } else {
                let bytes = fs::read(&path).unwrap();
                found.push((path, bytes));
            }
        }
    }
    found.sort();
    found
}

#[test]
fn recovery_run_twice_is_the_same() {
    for commit in [Commit::WorldDat, Commit::Either] {
        for at in [Cut::AfterCommit, Cut::DuringPublish(1), Cut::BeforeRemoval] {
            let _root = WorldsRootGuard::new(&format!("stage-twice-{commit:?}-{at:?}"));
            let dir = world_dir(NAME);
            let mut s = rig();
            s.try_save().unwrap();
            hold(&mut s, 20);
            cut_short(at, || s.try_save());
            drop(s);
            settle(&dir, commit, &mut |_, _| {}).unwrap();
            let once = tree();
            settle(&dir, commit, &mut |_, _| {}).unwrap();
            assert_eq!(tree(), once, "{at:?}");
            assert_pair(load(AutosavePolicy::Ignore), 20, "and it holds the new save");
        }
    }
}

/// A recovery cut short is recovered in its turn.
#[test]
fn a_recovery_cut_short_finishes_on_the_next_one() {
    for first in [Cut::AfterCommit, Cut::DuringPublish(1), Cut::BeforeRemoval] {
        for second in [Cut::AfterCommit, Cut::DuringPublish(1), Cut::BeforeRemoval] {
            let _root = WorldsRootGuard::new(&format!("stage-again-{first:?}-{second:?}"));
            let mut s = rig();
            s.try_save().unwrap();
            hold(&mut s, 20);
            cut_short(first, || s.try_save());
            drop(s);
            // What is left may hold too few sidecars to reach the second cut.
            CUT.with(|c| c.set(Some(second)));
            let again = settle(&world_dir(NAME), Commit::WorldDat, &mut |_, _| {});
            CUT.with(|c| c.set(None));
            drop(again);
            assert_pair(load(AutosavePolicy::Ignore), 20, &format!("{first:?} then {second:?}"));
            assert!(!staging().exists());
        }
    }
}

/// The load of a save from before staging, or one with nothing to stage.
#[test]
fn a_legacy_save_with_no_stage_loads_unchanged() {
    let _root = WorldsRootGuard::new("stage-legacy");
    let dir = world_dir(NAME);
    let mut s = rig();
    hold(&mut s, 3);
    s.try_save().unwrap();
    drop(s);
    assert!(!staging().exists());
    let before = tree();
    assert_pair(load(AutosavePolicy::Ignore), 3, "the sidecars and the world");
    settle(&dir, Commit::Either, &mut |_, _| {}).unwrap();
    assert_eq!(tree(), before, "the load wrote nothing");
    assert!(!staging().exists());
}

#[test]
fn a_save_with_no_joiner_stages_nothing() {
    let _root = WorldsRootGuard::new("stage-none");
    let s = GameServer::new(0, NAME.into(), 42);
    // No stage means no cut at the stage: it runs to the end.
    CUT.with(|c| c.set(Some(Cut::BeforeCommit)));
    let saved = s.try_save();
    CUT.with(|c| c.set(None));
    saved.unwrap();
    assert!(!staging().exists());
    assert!(!world_dir(NAME).join("joiners").exists());
}

/// One joiner's record can't be written: a server's save refuses, as it always
/// has, and now publishes nobody else's either.
#[test]
fn a_refused_joiner_stops_a_server_save_with_nothing_published() {
    let _root = WorldsRootGuard::new("stage-refused-server");
    let mut s = rig();
    hold(&mut s, 3);
    s.try_save().unwrap();
    hold(&mut s, 20);
    s.players[1].personal_read_failed = true;
    assert!(s.try_save().is_err());
    assert!(!staging().exists());
    drop(s);
    assert_pair(load(AutosavePolicy::Ignore), 3, "the old save, whole");
}

/// A host cannot advance the chest without every affected inventory.
#[test]
fn a_refused_joiner_stops_the_whole_host_save_until_retry() {
    let _root = WorldsRootGuard::new("stage-refused-host");
    let mut s = rig();
    hold(&mut s, 3);
    save_by(Route::HostSave, &s).unwrap();
    hold(&mut s, 20);
    s.players[1].personal_read_failed = true;
    assert!(save_by(Route::HostSave, &s).is_err(), "the refusal is reported");
    assert!(!staging().exists());
    assert_pair(load(AutosavePolicy::Prefer), 3, "the old save, whole");
    s.players[1].personal_read_failed = false;
    save_by(Route::HostSave, &s).unwrap();
    drop(s);
    assert_pair(load(AutosavePolicy::Prefer), 20, "the retry, whole");
}

/// A failed publish settles before a pending departure can land. Its older
/// record can never replace the newer record at the following world save.
#[test]
fn a_leave_after_a_failed_publish_keeps_the_newer_record() {
    let _root = WorldsRootGuard::new("stage-leave");
    let mut s = rig();
    s.try_save().unwrap();
    hold(&mut s, 20);
    cut_short(Cut::AfterCommit, || s.try_save());
    s.players[0].inventory.set_slot(0, stack(7));
    s.world.chest_at_mut(CHEST).unwrap().slots[0] = stack(STONE - 27);
    s.retain_departure(0).unwrap();
    s.players[0].connected = false;
    assert!(staging().exists(), "a departure publishes nothing");
    s.settle_joiner_stage().unwrap();
    assert_eq!(saved_stone(KEYS[0]), 20, "the previous commit publishes first");
    s.try_save().unwrap();
    assert_eq!(saved_stone(KEYS[0]), 7, "the next complete save holds the departure");
    assert!(!staging().exists());
    assert_eq!(saved_stone(KEYS[1]), 20, "the other joiner's record was published");
}

fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

/// What the checkpoint manifest says of a sidecar is what's on disk after every
/// step that can move it: never ahead of a publish that hasn't happened.
#[test]
fn the_manifests_digests_only_move_with_the_publish() {
    let _root = WorldsRootGuard::new("stage-manifest");
    let dir = world_dir(NAME);
    let path = crate::handover::live::personal_adapter::path(&dir, KEYS[0]);
    let name = path.file_name().unwrap().to_str().unwrap().to_string();
    let on_disk = || sha256(&fs::read(&path).unwrap());

    let mut s = rig();
    hold(&mut s, 3);
    s.try_save().unwrap();
    assert_eq!(s.stored_records.joiner_digest(&name), Some(on_disk()), "straight after a commit");

    hold(&mut s, 20);
    cut_short(Cut::BeforeCommit, || s.try_save());
    assert_eq!(s.stored_records.joiner_digest(&name), Some(on_disk()), "staged only");
    s.settle_joiner_stage().unwrap();

    cut_short(Cut::AfterCommit, || s.try_save());
    assert_eq!(s.stored_records.joiner_digest(&name), Some(on_disk()), "committed, not published");
    s.settle_joiner_stage().unwrap();
    assert_eq!(saved_stone(KEYS[0]), 20);
    assert_eq!(s.stored_records.joiner_digest(&name), Some(on_disk()), "published by a later settle");
    s.try_save().unwrap();
    assert_eq!(s.stored_records.joiner_digest(&name), Some(on_disk()), "straight after the next commit");

    // A server that restarts into a cut-short save reads its records after
    // the recovery, so its manifest is true of the disk too.
    hold(&mut s, 5);
    cut_short(Cut::DuringPublish(1), || s.try_save());
    drop(s);
    let mut back = GameServer::new(0, NAME.into(), 42);
    back.initial_load_generating(false).expect("loads");
    assert!(!staging().exists());
    assert_eq!(saved_stone(KEYS[0]), 5);
    assert_eq!(back.stored_records.joiner_digest(&name), Some(on_disk()), "after the recovery");
}

/// Only regular files with a sidecar's name are published.
#[cfg(unix)]
#[test]
fn a_stage_publishes_only_regular_sidecars() {
    let _root = WorldsRootGuard::new("stage-odd");
    let dir = world_dir(NAME);
    let s = rig();
    s.try_save().unwrap();
    drop(s);
    let world_dat = fs::read(dir.join("world.dat")).unwrap();
    stage(&dir, &[Row { name: "npub1good.dat".into(), bytes: b"good".to_vec() }], &world_dat).unwrap();
    let outside = dir.join("outside");
    fs::write(&outside, b"outside").unwrap();
    std::os::unix::fs::symlink(&outside, staging().join("npub1link.dat")).unwrap();
    fs::write(staging().join("other.txt"), b"other").unwrap();
    settle(&dir, Commit::WorldDat, &mut |_, _| {}).unwrap();
    assert_eq!(fs::read(dir.join("joiners/npub1good.dat")).unwrap(), b"good");
    assert!(fs::symlink_metadata(dir.join("joiners/npub1link.dat")).is_err());
    assert!(!dir.join("joiners/other.txt").exists());
    assert!(!staging().exists());
    assert_eq!(fs::read(&outside).unwrap(), b"outside");
}

/// A bound record only in the stage still stops a generic copy of the world.
#[test]
fn a_bound_record_in_the_stage_still_counts_as_bound() {
    use crate::handover::live::personal_adapter::generic_copy_guard;
    use crate::progression::{GameplayBinding, WorldPlayer};
    let _root = WorldsRootGuard::new("stage-bound");
    let dir = world_dir(NAME);
    let scope = [7; 16];
    let mut s = rig();
    let binding = GameplayBinding::WorldLocal { scope, player: WorldPlayer::Npub(KEYS[0]) };
    s.players[0].personal = Some(crate::joiner_save::BoundPersonal::fresh(binding).unwrap());
    let saved = JoinerSave::capture(&s.players[0], s.calendar_id);
    let row = Row { name: format!("{}.dat", crate::hosted_server::pubkey_to_npub(&KEYS[0])), bytes: saved.encode().unwrap() };
    fs::create_dir_all(&dir).unwrap();
    assert!(generic_copy_guard(&dir).is_ok(), "nothing bound yet");
    stage(&dir, &[row], b"a world.dat").unwrap();
    assert!(generic_copy_guard(&dir).is_err(), "the stage's record counts");
}

/// A fence up before the save: nothing staged, nothing published.
#[test]
fn a_fenced_world_stages_nothing() {
    let _root = WorldsRootGuard::new("stage-fenced");
    let dir = world_dir(NAME);
    let mut s = rig();
    hold(&mut s, 3);
    s.try_save().unwrap();
    hold(&mut s, 20);
    crate::save_fence::raise(&dir);
    assert!(s.try_save().is_err());
    assert!(!staging().exists());
    crate::save_fence::lift(&dir);
    drop(s);
    assert_pair(load(AutosavePolicy::Ignore), 3, "the old save, whole");
}

/// A fence that rises between the commit and the publish holds the records in
/// the stage, and a handover refuses until they are settled.
#[test]
fn a_fence_between_the_commit_and_the_publish_holds_the_stage_and_refuses_a_handover() {
    use crate::handover::live::eligibility::saved_record_keys;
    let _root = WorldsRootGuard::new("stage-fence-mid");
    let dir = world_dir(NAME);
    let mut s = rig();
    hold(&mut s, 3);
    s.try_save().unwrap();
    hold(&mut s, 20);
    cut_short(Cut::AfterCommit, || s.try_save());
    assert_eq!(saved_stone(KEYS[0]), 3, "committed, not published");
    assert_eq!(saved_record_keys(&dir).map(|keys| keys.len()).map_err(|r| r.0), Err("A saved player record here is unfinished or unrecognised. Nothing was changed."));

    crate::save_fence::raise(&dir);
    assert!(s.settle_joiner_stage().is_err(), "the fence refuses the publish");
    assert!(staging().join(MARKER).is_file(), "and the stage stands");
    assert_eq!(saved_stone(KEYS[0]), 3);

    crate::save_fence::lift(&dir);
    s.settle_joiner_stage().unwrap();
    assert_eq!(saved_stone(KEYS[0]), 20);
    assert_eq!(saved_record_keys(&dir).map(|keys| keys.len()).map_err(|r| r.0), Ok(2));
}

/// A player who joins while the world saves waits for it, then gets the record
/// that save published. Finding the save's lock held used to refuse them.
#[test]
fn a_player_joining_during_a_save_is_admitted_with_what_it_saved() {
    let _root = WorldsRootGuard::new("stage-join");
    let mut s = rig();
    hold(&mut s, 3);
    save_by(Route::HostSave, &s).unwrap();
    let newer = || {
        let mut s = rig();
        hold(&mut s, 20);
        save_by(Route::HostAutosave, &s)
    };
    let (joined, saved) = crate::save_busy::tests::during_a_save(NAME, newer, || s.load_joiner(0));
    saved.unwrap();
    assert!(!s.players[0].personal_read_failed);
    let held = joined.expect("the player's record").window().unwrap().inv.slot(0).map_or(0, |s| s.count);
    assert_eq!(held, 20);
    assert!(!staging().exists());
}

/// The commit's directory is made durable before any record is renamed into
/// place: a publish that became durable ahead of the `world.dat` it depends on
/// would leave records ahead of the world after a power cut.
#[test]
fn a_publish_makes_the_commits_directory_durable_before_the_first_rename() {
    for route in [Route::HostAutosave, Route::Background, Route::HostSave] {
        let _root = WorldsRootGuard::new(&format!("stage-dirsync-{route:?}"));
        let mut s = rig();
        hold(&mut s, 3);
        save_by(Route::HostSave, &s).unwrap();
        hold(&mut s, 20);
        cut_short(Cut::AfterCommit, || save_by(route, &s));
        let dir = if matches!(route, Route::HostAutosave | Route::Background) { world_dir(NAME).join("autosave") } else { world_dir(NAME) };
        {
            let fault = crate::fsync::tests::fail_directory_on_match(&dir, 1);
            let settled = s.settle_joiner_stage();
            assert!(settled.is_err(), "{route:?}: the commit's directory was flushed first, and that failed");
            assert_eq!(fault.failures(), 1, "{route:?}: {} was flushed", dir.display());
            assert_eq!(saved_stone(KEYS[0]), 3, "{route:?}: nothing was renamed in yet");
            assert!(staging().exists(), "{route:?}: the stage waits for the next settle");
        }
        s.settle_joiner_stage().unwrap();
        drop(s);
        assert_pair(load(AutosavePolicy::Prefer), 20, &format!("{route:?}: the next settle publishes"));
    }
}

/// Tier 3 S6b-2 (§R.2 b, matrix row C13) — a joined build debited joiner 0's copy (its 2 stone moved to the world:
/// the chest stands for the anchor) and its record cannot be captured at the next host save: the save stops before
/// its commit, so reopening finds the previous world and the previous record, nothing duplicated. Once a record
/// lands the flag clears and a later refusal is reported past the commit, as before.
#[test]
fn c13_a_capture_error_on_a_lock_unsaved_seat_stops_the_host_save_before_its_commit() {
    for route in [Route::HostSave, Route::HostAutosave] {
        let _root = WorldsRootGuard::new(&format!("stage-c13-{route:?}"));
        let mut s = rig();
        hold(&mut s, 2);
        save_by(route, &s).expect("the first save");
        assert_pair(load(AutosavePolicy::Prefer), 2, "saved");
        // The commit: joiner 0's two stone leave its copy for the world, and its record is not saved yet.
        s.players[0].inventory.set_slot(0, None);
        s.world.chest_at_mut(CHEST).unwrap().slots[0] = stack(STONE - 2);
        s.players[0].lock_unsaved.set(true);
        s.players[0].personal_read_failed = true; // the capture error
        let saved = save_by(route, &s);
        assert!(saved.is_err(), "{route:?}: the save stopped");
        assert_pair(load(AutosavePolicy::Prefer), 2, "the previous world and record whole: nothing duplicated");
        // The record is readable again: the save commits and clears the flag.
        s.players[0].personal_read_failed = false;
        save_by(route, &s).expect("a save with the record");
        assert!(!s.players[0].lock_unsaved.get(), "{route:?}: a published record clears the flag");
        let (chest, joiners) = load(AutosavePolicy::Prefer);
        assert_eq!((chest, joiners), (STONE - 2, [0, 2]), "{route:?}: the debit and the world landed together");
    }
}

/// The save guard (Spec 02 §8.4): a host's save or autosave of a world too big to save,
/// with a joiner stage pending from a save cut short after its commit (a stage cut
/// before its commit is dropped by that same save's settle, so none is left),
/// leaves that stage and every sidecar as they were. Through the real hosted save
/// (`GameServer::save_with_joiners`), not the size check alone.
#[test]
fn a_host_save_too_big_to_save_leaves_a_pending_stage_untouched() {
    for route in [Route::HostSave, Route::HostAutosave] {
        for at in [Cut::AfterCommit, Cut::DuringPublish(1), Cut::BeforeRemoval] {
            let _root = WorldsRootGuard::new(&format!("stage-too-big-{route:?}-{at:?}"));
            let mut s = rig();
            hold(&mut s, 3);
            save_by(route, &s).unwrap();
            hold(&mut s, 20);
            cut_short(at, || save_by(route, &s));
            assert!(staging().exists(), "{route:?} {at:?}: a stage is pending");
            hold(&mut s, 5);
            let before = tree();
            let refused = crate::save_format::with_world_dat_cap(16, || save_by(route, &s));
            let why = refused.expect_err("too big to save");
            assert!(why.starts_with(crate::save_format::TOO_BIG_TO_SAVE), "{route:?} {at:?}: {why}");
            assert_eq!(tree(), before, "{route:?} {at:?}: the stage and the sidecars are untouched");
            save_by(route, &s).expect("under the bound it saves");
            assert!(!staging().exists(), "{route:?} {at:?}: and then settles");
        }
    }
}

#[path = "joiner_stage/copy_tests.rs"]
mod copy_tests;

#[test]
fn disconnected_rows_survive_refusal_and_retry_in_every_world_writer() {
    for route in [Route::Server, Route::HostSave, Route::HostAutosave] {
        let _root = WorldsRootGuard::new("stage-departure");
        let mut s = rig();
        hold(&mut s, 3);
        save_by(Route::HostSave, &s).unwrap();
        // Order the generations even on a filesystem with coarse timestamps.
        fs::OpenOptions::new().write(true).open(world_dir(NAME).join("world.dat")).unwrap()
            .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000)).unwrap();
        hold(&mut s, 20);
        s.retain_departure(0).unwrap();
        s.players[0].connected = false;
        // Reuse the released slot for a guest, who has no persistent row.
        s.players[0] = crate::server::ServerPlayer::new(glam::Vec3::ZERO);
        s.players[0].server_simulated = true;
        s.players[0].enter_world();
        assert_eq!(s.joiner_rows_in_memory().unwrap().len(), 2);
        cut_short(Cut::BeforeCommit, || save_by(route, &s));
        assert_pair(load(AutosavePolicy::Prefer), 3, "the failed commit published neither change");
        assert!(s.departures.pending());
        save_by(route, &s).unwrap();
        assert!(!s.departures.pending());
        drop(s);
        assert_pair(load(AutosavePolicy::Prefer), 20, "the retry saved both records");
        if route == Route::HostAutosave {
            assert_pair(load(AutosavePolicy::Ignore), 3, "the manual baseline still owns both previous rows");
        }
    }
}

#[path = "joiner_stage/custody_tests.rs"]
mod custody_tests;
