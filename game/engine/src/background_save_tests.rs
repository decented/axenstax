//! The autosave's own thread: the game thread waits for no disk, play goes on
//! while it writes, and what opens afterwards is always one whole moment.
//! The cuts are in `joiner_stage_tests.rs` and below.
use super::*;
use crate::{
    block,
    fsync::tests::{count_syncs, fail_batched_sync, fail_directory_on_match},
    item::ItemStack,
    player_slot::PlayerSlot,
    save::WorldsRootGuard,
    save_fence::hold::{Hold, hold},
    save_transaction::{CUT, Cut, pending},
    world_open::{AutosavePolicy, OpenedWorld, open_world},
};
use std::cell::{Cell, RefCell};
use std::sync::Arc;

type First = Box<dyn FnOnce() + Send>;

thread_local! {
    static FIRST: RefCell<Option<First>> = const { RefCell::new(None) };
    /// The next threads are refused, as when a device has no more.
    pub(super) static REFUSE_THREAD: Cell<bool> = const { Cell::new(false) };
    /// Another bound than `MOST_SECTIONS`.
    pub(super) static MOST: Cell<Option<usize>> = const { Cell::new(None) };
}

/// Run `f` first on the next save thread started from this one. Every fault
/// hook belongs to one thread, so this is how a test arms one over there.
pub(crate) fn first_on_the_save_thread(f: impl FnOnce() + Send + 'static) {
    FIRST.set(Some(Box::new(f)));
}

/// Run `f` as if no world larger than `most` sections were copied.
pub(crate) fn with_most_sections<T>(most: usize, f: impl FnOnce() -> T) -> T {
    let before = MOST.replace(Some(most));
    let out = f();
    MOST.set(before);
    out
}

/// `job`'s writing, with this thread's test worlds folder and its stages timed.
pub(super) fn on_the_save_thread(job: Job) -> impl FnOnce() -> Done + Send + 'static {
    let first = FIRST.take();
    let worlds = save::worlds_root();
    move || {
        save::with_worlds_root(&worlds, || {
            if let Some(first) = first {
                first();
            }
            let (mut done, mut stages) = save_transaction::rehearsal_timing::frame(|| job.write());
            for stage in &mut stages {
                let name = format!("save thread: {}", stage["stage"].as_str().unwrap_or_default());
                stage["stage"] = name.into();
            }
            done.stages = stages;
            done
        })
    }
}

/// A session with nothing beside its world and players.
pub(crate) fn parts() -> LiveParts {
    LiveParts {
        quest_world: None,
        clock: crate::sim_clock::SavedClock {
            tick_counter: 0,
            world_time: 0,
            rain_until: 0,
            storm_until: 0,
            clear_until: 0,
            weather_lock_applied: None,
            nights: 0,
            was_night: None,
            calendar_id: [7; 16],
            day_remainder: 0,
            day_last_tick: None,
        },
        pets: Vec::new(),
        carts: Vec::new(),
    }
}

/// `held` at its first change to the folder, on a thread of its own.
pub(crate) fn start_held(job: Job) -> (Running, Arc<Hold>) {
    let held = hold(&job.ready.root);
    let running = Running::start(job).unwrap();
    assert!(held.wait_arrived(), "the save never reached its first change");
    (running, held)
}

const NAME: &str = "w";
type At = (i32, i32, i32);
const CHEST: At = (1, 65, 1);
/// Each in a section of its own, two to a column.
const FIRST_FLOOR: At = (5, 197, 5);
const LOFT: At = (5, 213, 5);
const SHED: At = (25, 197, 5);
const TOWER: At = (25, 213, 5);
/// All the planks there are, wherever they go.
const PLANKS: u8 = 9;

fn planks(n: u8) -> Option<ItemStack> {
    (n > 0).then(|| ItemStack::new_block(block::OAK_PLANKS, n))
}

/// Where every plank is, and when.
#[derive(Debug, PartialEq)]
struct Moment {
    built: Vec<At>,
    chest: u8,
    bag: u8,
    ticks: u64,
}

impl Moment {
    fn of(world: &World, player: &PlayerSlot, ticks: u64) -> Self {
        let built: Vec<_> = [FIRST_FLOOR, LOFT, SHED, TOWER]
            .into_iter()
            .filter(|&(x, y, z)| world.get_block(x, y, z) == block::OAK_PLANKS)
            .collect();
        let chest = world.chest_at(CHEST).expect("the chest").slots[0].as_ref().map_or(0, |s| s.count);
        let bag = player.inventory.slots_iter().flatten().map(|s| s.count).sum();
        let moment = Self { built, chest, bag, ticks };
        assert_eq!(moment.built.len() as u8 + chest + bag, PLANKS, "a plank twice or not at all: {moment:?}");
        moment
    }
}

/// What the world opens as, as the game opens it.
fn opened() -> Moment {
    let mut world = World::new();
    let OpenedWorld::Loaded { save: record, .. } = open_world(NAME, &mut world, AutosavePolicy::Prefer).expect("it opens")
    else {
        panic!("no world")
    };
    let mut player = seat();
    save::restore_inventory(&mut player.inventory, &record.players[0].inventory);
    Moment::of(&world, &player, save::load_world_meta(NAME).total_ticks)
}

fn seat() -> PlayerSlot {
    PlayerSlot::new(0, glam::Vec3::new(0.0, 70.0, 0.0), 1.0)
}

struct Play {
    world: World,
    player: PlayerSlot,
    _worlds: WorldsRootGuard,
}

impl Play {
    /// Two planks built, the rest in the chest, saved by hand.
    fn new(tag: &str) -> Self {
        let _worlds = WorldsRootGuard::new(tag);
        let mut play = Self { world: World::new(), player: seat(), _worlds };
        let (x, y, z) = CHEST;
        play.world.set_block(x, y, z, block::CHEST);
        let mut chest = crate::chest::ChestData::new();
        chest.slots[0] = planks(PLANKS);
        play.world.insert_chest(CHEST, chest);
        play.take_out(2);
        play.place(FIRST_FLOOR);
        play.place(LOFT);
        save::save_world(NAME, &play.world, play.players(), 51, &[], &[], None, None).unwrap();
        play
    }

    fn players(&self) -> &[PlayerSlot] {
        std::slice::from_ref(&self.player)
    }

    fn bag(&self) -> u8 {
        self.player.inventory.slot(0).map_or(0, |s| s.count)
    }

    fn carry(&mut self, n: u8) {
        self.player.inventory.set_slot(0, planks(n));
        self.world.total_ticks += 1;
    }

    fn mine(&mut self, (x, y, z): At) {
        assert_eq!(self.world.get_block(x, y, z), block::OAK_PLANKS);
        self.world.set_block(x, y, z, block::AIR);
        self.world.set_placed(x, y, z, false);
        self.carry(self.bag() + 1);
    }

    fn place(&mut self, (x, y, z): At) {
        self.carry(self.bag().checked_sub(1).expect("a plank to place"));
        self.world.place_player_block_as_deciding(x, y, z, block::OAK_PLANKS, None, false);
    }

    fn take_out(&mut self, n: u8) {
        let chest = &mut self.world.chest_at_mut(CHEST).unwrap().slots[0];
        let left = chest.as_ref().map_or(0, |s| s.count).checked_sub(n).unwrap();
        *chest = planks(left);
        self.carry(self.bag() + n);
    }

    /// Change every kind of place a plank can be, in sections old and new.
    fn build(&mut self) {
        self.take_out(2);
        self.mine(FIRST_FLOOR);
        self.place(SHED);
        self.place(TOWER);
    }

    /// Undo some of it and go further.
    fn play_on(&mut self) {
        self.mine(TOWER);
        self.mine(LOFT);
        self.take_out(1);
        self.place(FIRST_FLOOR);
    }

    fn now(&self) -> Moment {
        Moment::of(&self.world, &self.player, self.world.total_ticks)
    }

    fn take(&self) -> Result<Option<Job>, String> {
        take(NAME, &self.world, self.players(), 51, &parts(), None)
    }

    fn job(&self) -> Job {
        self.take().unwrap().expect("a small world is copied")
    }

    fn autosave(&self) -> Result<u64, String> {
        Running::start(self.job())?.finish().saved
    }
}

#[test]
fn the_game_thread_takes_a_whole_moment_and_waits_for_no_disk() {
    let mut play = Play::new("background-take");
    play.build();
    let (running, waits) = count_syncs(|| Running::start(play.job()).unwrap());
    let bytes = running.finish().saved.unwrap();
    assert_eq!(waits, 0);
    assert_eq!(bytes, std::fs::metadata(save::world_dir(NAME).join("autosave/world.dat")).unwrap().len());
    assert_eq!(opened(), play.now());
}

/// A section written by a save it overlapped is one the next save can record as
/// mined out. Not knowing the file was there gave the block back on reload.
#[test]
fn what_is_mined_during_a_save_is_in_the_bag_and_nowhere_else_after_the_next() {
    for away in [false, true] {
        let mut play = Play::new("background-mine");
        play.build();
        let taken = play.now();
        let (running, held) = start_held(play.job());
        play.play_on();
        let after = play.now();
        if away {
            assert!(play.world.evict_column(1, 0));
        }
        held.release();
        running.finish().saved.unwrap();
        assert_eq!(opened(), taken, "the save holds the moment it was taken, whatever came after");
        play.autosave().unwrap();
        assert_eq!(opened(), after);
    }
}

/// The same when the save lands and then fails its last wait for the disk.
#[test]
fn a_save_that_fails_after_it_landed_still_leaves_one_of_everything() {
    let mut play = Play::new("background-last-sync");
    play.build();
    let root = save::world_dir(NAME);
    let at = root.clone();
    first_on_the_save_thread(move || {
        // The journal, the live files, then the commit. Left armed: the thread ends with it.
        std::mem::forget(fail_directory_on_match(&at, 3));
    });
    let (running, held) = start_held(play.job());
    play.play_on();
    held.release();
    let why = running.finish().saved.unwrap_err();
    assert!(why.contains("directory sync failure"), "{why}");
    assert!(play.world.knows_disk_chunk((1, 13, 0)), "the file is there, so the next save must know");
    play.autosave().unwrap();
    assert_eq!(opened(), play.now());
}

#[test]
fn a_save_that_fails_keeps_the_last_one_and_leaves_every_change_to_the_next() {
    let mut play = Play::new("background-fails");
    play.autosave().unwrap();
    let before = play.now();
    play.build();
    first_on_the_save_thread(|| {
        fail_batched_sync(Some(1));
    });
    let why = play.autosave().unwrap_err();
    assert!(why.contains("injected file sync failure"), "{why}");
    assert_eq!(opened(), before);
    play.autosave().unwrap();
    assert_eq!(opened(), play.now());
}

const STOPS: [Cut; 9] = [
    Cut::Pinned,
    Cut::Prepared,
    Cut::Deleted,
    Cut::Chunk(1),
    Cut::Chunk(3),
    Cut::Replaced,
    Cut::Data,
    Cut::Meta,
    Cut::Committed,
];

/// The save thread stops at each step while play goes on. Two fresh opens each
/// find the save before it, or all of it, and never anything played since.
#[test]
fn a_stop_anywhere_on_the_save_thread_opens_as_one_whole_moment() {
    for stop in STOPS {
        let mut play = Play::new("background-stop");
        play.autosave().unwrap();
        let before = play.now();
        play.build();
        let taken = play.now();
        first_on_the_save_thread(move || CUT.set(Some(stop)));
        let (running, held) = start_held(play.job());
        play.play_on();
        held.release();
        let why = running.finish().saved.unwrap_err();
        assert!(why.contains("interrupted at"), "{stop:?}: {why}");
        let root = save::world_dir(NAME);
        assert_eq!(pending(&root).unwrap(), !matches!(stop, Cut::Pinned | Cut::Committed), "{stop:?}");
        drop(play.world);
        if pending(&root).unwrap() {
            // And again while that is being undone.
            CUT.set(Some(Cut::Restored(1)));
            let again = save_transaction::recover(&root);
            CUT.set(None);
            assert!(again.is_err(), "{stop:?}");
        }
        let expected = if stop == Cut::Committed { &taken } else { &before };
        for _ in 0..2 {
            assert_eq!(opened(), *expected, "{stop:?}");
            assert!(!pending(&root).unwrap());
        }
    }
}

/// The same stops, but the game never closed: the next autosave has it all.
#[test]
fn the_next_save_recovers_one_that_stopped_and_writes_what_it_missed() {
    for stop in STOPS {
        let mut play = Play::new("background-go-on");
        play.autosave().unwrap();
        play.build();
        first_on_the_save_thread(move || CUT.set(Some(stop)));
        let (running, held) = start_held(play.job());
        play.play_on();
        held.release();
        running.finish().saved.unwrap_err();
        play.autosave().unwrap_or_else(|why| panic!("{stop:?}: {why}"));
        assert_eq!(opened(), play.now(), "{stop:?}");
        for left in [".save-undo", ".save-preparing"] {
            assert!(!save::world_dir(NAME).join(left).exists(), "{stop:?}: {left}");
        }
    }
}

/// The disk refuses each file of the save in turn, then its folder at each wait,
/// while play goes on. Only the last of those comes after the save has landed.
#[test]
fn a_disk_error_anywhere_on_the_save_thread_opens_as_one_whole_moment() {
    let mut files = 1;
    let mut folders = 1;
    while folders <= 3 {
        let mut play = Play::new("background-disk");
        play.autosave().unwrap();
        let before = play.now();
        play.build();
        let taken = play.now();
        let (file, folder) = (files, folders);
        let root = save::world_dir(NAME);
        first_on_the_save_thread(move || {
            if file > 0 {
                fail_batched_sync(Some(file));
            } else {
                std::mem::forget(fail_directory_on_match(&root, folder));
            }
        });
        let (running, held) = start_held(play.job());
        play.play_on();
        held.release();
        let saved = running.finish().saved;
        if files > 0 && saved.is_ok() {
            assert!(files > 5, "each changed section, the record and its metadata wait for the disk");
            files = 0;
            continue;
        }
        let landed = files == 0 && folders == 3;
        assert!(saved.is_err(), "file {files}, folder {folders}");
        assert_eq!(opened(), if landed { taken } else { before }, "file {files}, folder {folders}");
        play.autosave().unwrap();
        assert_eq!(opened(), play.now(), "file {files}, folder {folders}");
        if files > 0 { files += 1 } else { folders += 1 }
    }
}

/// The save thread dies in the middle of its writing.
#[test]
#[cfg(target_os = "linux")]
fn a_save_thread_that_dies_is_one_failed_save_and_the_next_goes_through() {
    fn die() -> ! {
        panic!("the save thread died (test)")
    }
    let mut play = Play::new("background-dies");
    play.autosave().unwrap();
    play.build();
    first_on_the_save_thread(|| crate::save_transaction::PROCESS_LOSS.set(Some((Cut::Data, die))));
    assert_eq!(play.autosave().unwrap_err(), "the save stopped partway");
    assert!(pending(&save::world_dir(NAME)).unwrap(), "what it was doing can be undone");
    save_busy::wait(&save::world_dir(NAME));
    play.autosave().unwrap();
    assert_eq!(opened(), play.now());
}

#[test]
fn a_save_that_cannot_start_changes_nothing_and_holds_nobody_up() {
    let mut play = Play::new("background-no-thread");
    let before = play.now();
    play.build();
    REFUSE_THREAD.set(true);
    let why = play.autosave().unwrap_err();
    REFUSE_THREAD.set(false);
    assert!(why.contains("could not be started"), "{why}");
    save_busy::wait(&save::world_dir(NAME));
    assert_eq!(opened(), before);

    // Too much to copy: nothing is taken, and the caller saves it there and then.
    assert!(with_most_sections(1, || play.take()).unwrap().is_none());
    assert_eq!(opened(), before);

    // Too big to reopen: refused before anything is copied to a thread.
    let why = crate::save_format::with_world_dat_cap(1, || play.take()).err().unwrap();
    assert!(why.starts_with(crate::save_format::TOO_BIG_TO_SAVE), "{why}");
    assert_eq!(opened(), before);

    play.autosave().unwrap();
    assert_eq!(opened(), play.now());
}

/// Closing the game drops this before it lets go of the world.
#[test]
fn dropping_a_save_under_way_waits_for_it() {
    let mut play = Play::new("background-drop");
    play.build();
    let (running, held) = start_held(play.job());
    let dir = save::world_dir(NAME);
    let released = save_busy::tests::release_once_waited(&dir, held);
    drop(running);
    assert!(released.join().unwrap());
    for left in [".save-undo", ".save-preparing"] {
        assert!(!dir.join(left).exists(), "{left}");
    }
    assert_eq!(opened(), play.now());
}
