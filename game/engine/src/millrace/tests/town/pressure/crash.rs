//! Process loss, distinct from a returned I/O error or physical power loss.
//! Only the disposable child can arm a cut. All inspection between processes
//! is read-only, preserving the exact directory the next opener will see.
use super::*;
use crate::background_save;
use crate::player_slot::PlayerSlot;
use crate::save_transaction::{Cut, PROCESS_LOSS};
use crate::world_open::{self, AutosavePolicy, OpenedFrom, OpenedWorld};

const STOPPED: i32 = 86;
const CUTS: [(&str, Cut); 7] = [
    ("pinned", Cut::Pinned),
    ("prepared", Cut::Prepared),
    ("deleted", Cut::Deleted),
    ("section", Cut::Replaced),
    ("record", Cut::Data),
    ("meta", Cut::Meta),
    ("commit", Cut::Committed),
];

// Three otherwise empty sections over the paid bank. The earlier autosave
// already mined EARLY. The attempted save moves LATE to a brand new section.
const EARLY: Cell = (0, 80, 6);
const LATE: Cell = (0, 96, 6);
const NEW: Cell = (0, 112, 6);
const BEFORE: Cell = (1, 1, 8);
const AFTER: Cell = (1, 1, 7);
const OLD_TICKS: u64 = 900;

fn stop() -> ! {
    // SAFETY: Linux _exit takes an integer status only. No PID or signal.
    // The private worker skips unwinding, Rust destructors and exit handlers.
    unsafe { libc::_exit(STOPPED) }
}

// The client uses a different save policy from the server. Adapt this one
// local seat to its real writers, retaining the authority clock and Plan rows.
fn seat(h: &TestHost) -> PlayerSlot {
    let player = &h.server.players[0];
    let mut slot = PlayerSlot::new(0, player.player.pos, 1.0);
    slot.inventory = player.inventory.clone();
    slot.hotbar_slot = player.hotbar_slot;
    slot.combat.health = player.combat.health;
    slot.combat.hunger = player.combat.hunger;
    slot
}

fn write(h: &TestHost, manual: bool) {
    let s = &h.server;
    let slot = seat(h);
    let quests = crate::quest_npcs::capture(s.world.quest_scope, &s.ecs).unwrap();
    let writer = if manual { save::save_world_superseding_autosave } else { save::autosave_world };
    writer(FOLDER, &s.world, &[slot], SEED, &[], &[], quests.as_ref(), Some(&s.saved_clock())).unwrap();
}

/// The autosave as the game runs it: one moment taken, then written on a thread
/// of its own, which loses the process at `cut`. This thread plays on until then,
/// and nothing it does may be found afterwards.
fn autosave_while_playing(h: &mut TestHost, cut: Cut) {
    let s = &h.server;
    let mut parts = background_save::tests::parts();
    parts.quest_world = crate::quest_npcs::capture(s.world.quest_scope, &s.ecs).unwrap();
    parts.clock = s.saved_clock();
    let job = background_save::take(FOLDER, &s.world, &[seat(h)], SEED, &parts, None).unwrap().expect("a small world");
    background_save::tests::first_on_the_save_thread(move || PROCESS_LOSS.set(Some((cut, stop))));
    let running = background_save::Running::start(job).unwrap();
    let cells = [EARLY, LATE, NEW].map(cell);
    for turn in 0.. {
        for (x, y, z) in cells {
            let block = if turn % 2 == 0 { block::OAK_PLANKS } else { block::AIR };
            h.server.world.set_block(x, y, z, block);
            h.server.world.set_placed(x, y, z, block != block::AIR);
        }
        h.server.world.total_ticks += 1;
        if running.is_over() {
            break;
        }
    }
    let _ = running.finish();
}

fn baseline() {
    let mut h = seed();
    for at in [EARLY, LATE] {
        let (x, y, z) = cell(at);
        h.server.world.place_player_block_as(x, y, z, block::OAK_PLANKS, Some(&DESIGNER));
    }
    h.teleport_player(0, feet(START));
    write(&h, true);
    // Give the older, still valid manual save an unambiguous date even on
    // filesystems with a coarse clock. Never adjust a timestamp after a cut.
    fs::File::open(save::world_dir(FOLDER).join("world.dat"))
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(946_684_800))
        .unwrap();
    h.teleport_player(0, feet(BEFORE));
    assert_eq!(h.break_held(cell(EARLY)).drops, [ItemStack::new_block(block::OAK_PLANKS, 1)]);
    let bag = &mut h.server.players[0].inventory;
    assert!(bag.slot(7).is_none());
    let plank = bag.take_slot(0).unwrap();
    assert_eq!(plank, ItemStack::new_block(block::OAK_PLANKS, 1));
    bag.set_slot(7, Some(plank));
    h.server.world.total_ticks = OLD_TICKS;
    write(&h, false);
}

fn reopen(from: OpenedFrom) -> TestHost {
    // The normal refusal check recovers before reading rules and choosing
    // a copy. Ordinary dedicated initial_load would ignore the autosave.
    assert_eq!(save::world_open_refusal(FOLDER), None);
    let meta = save::peek_world_meta(FOLDER).unwrap();
    let mut s = crate::server::GameServer::new(1, FOLDER.into(), SEED);
    s.world.apply_meta_rules(&meta);
    s.world.total_ticks = meta.total_ticks;
    s.world.total_work = meta.total_work;
    let opened = world_open::open_world(FOLDER, &mut s.world, AutosavePolicy::PreferKeepStale).unwrap();
    let OpenedWorld::Loaded { save: data, from: found, .. } = opened else { panic!("lost the town") };
    assert_eq!(found, from);
    assert_eq!(data.players.len(), 1);
    assert_eq!(data.seed, SEED);
    s.restore_saved_clock(data.clock());
    if let Some(quests) = &data.quest_world {
        crate::quest_npcs::restore(&mut s.ecs, quests).unwrap();
    }
    let saved = &data.players[0];
    let player = &mut s.players[0];
    player.player.pos = Vec3::new(saved.x, saved.y, saved.z);
    player.hotbar_slot = saved.hotbar_slot;
    player.combat.health = saved.health;
    player.combat.hunger = saved.hunger;
    save::restore_inventory(&mut player.inventory, &saved.inventory);
    TestHost::adopt(s)
}

fn check_generation(h: &TestHost, new: bool, count: u8) {
    check(h, new, count);
    let player = &h.server.players[0];
    assert_eq!(player.player.pos, feet(if new { AFTER } else { BEFORE }));
    assert_eq!(player.hotbar_slot, if new { 2 } else { 0 });
    assert_eq!(h.world().total_ticks, OLD_TICKS + u64::from(new));
    let plank = ItemStack::new_block(block::OAK_PLANKS, 1);
    assert_eq!(player.inventory.slot(7), Some(&plank));
    assert_eq!(player.inventory.slots_iter().flatten().filter(|stack| stack.item == plank.item).count(), 1);
    let (kept, absent, author) = if new { (NEW, LATE, AuthorKey::Local(0)) } else { (LATE, NEW, DESIGNER) };
    for at in [EARLY, absent] {
        let (x, y, z) = cell(at);
        assert_eq!(read(h.world(), at), block::AIR);
        assert!(!h.world().is_placed(x, y, z));
        assert_eq!(h.world().author_at(x, y, z), None);
    }
    assert_eq!(read(h.world(), kept), block::OAK_PLANKS);
    let (x, y, z) = cell(kept);
    assert_eq!(h.world().author_at(x, y, z), Some(&author));
    assert!(h.world().is_placed(x, y, z) && !h.world().is_free_cell(x, y, z));
}

pub(super) fn exercise(action: &str) {
    if action == "seed" {
        return baseline();
    }
    let (mode, step) = action.split_once('-').unwrap();
    let manual = match mode {
        "manual" => true,
        "automatic" => false,
        _ => panic!("unknown save target"),
    };
    let count = fs::read("sample-count").unwrap()[0];
    let new = matches!(step, "new" | "tidy");
    if step == "restore" {
        PROCESS_LOSS.set(Some((Cut::Restored(1), stop)));
    }
    let mut h = reopen(if new && manual { OpenedFrom::LastSave } else { OpenedFrom::Autosave });
    check_generation(&h, new, count);
    match step {
        "old" => return,
        "new" => return lift_repairs(&mut h, count),
        "tidy" => return write(&h, true),
        "restore" => panic!("recovery did not stop"),
        _ => {}
    }
    let (_, cut) = CUTS.into_iter().find(|(name, _)| *name == step).expect("unknown cut");
    take_and_repair(&mut h, count);
    assert_eq!(h.break_held(cell(LATE)).drops, [ItemStack::new_block(block::OAK_PLANKS, 1)]);
    h.server.players[0].hotbar_slot = 7;
    assert_eq!(h.place_held(Hand::Main, cell(NEW), &AuthorKey::Local(0)), Some((block::OAK_PLANKS, false)));
    h.teleport_player(0, feet(AFTER));
    h.server.players[0].hotbar_slot = 2;
    h.server.world.total_ticks += 1;
    check_generation(&h, true, count);
    if manual {
        PROCESS_LOSS.set(Some((cut, stop)));
        write(&h, true);
    } else {
        autosave_while_playing(&mut h, cut);
    }
    panic!("save did not stop at {step}");
}

fn worker(root: &Path, key: &str, action: &str, abrupt: bool) {
    let step = format!("loss-{action}");
    let out = launch(root, key, &step, None);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let done = stdout.contains(&format!("{DONE} {step}"));
    let ok = if abrupt { out.status.code() == Some(STOPPED) && !done } else { out.status.success() && done };
    assert!(ok, "{action}: {}\n{stdout}\n{}", out.status, String::from_utf8_lossy(&out.stderr));
}

type Files = BTreeMap<PathBuf, Option<[u8; 32]>>;

fn unchanged(world: &Path, expected: &Files) {
    let seen = files(world);
    for (path, bytes) in expected {
        assert_eq!(seen.get(path), Some(bytes), "changed {}", path.display());
    }
    assert_eq!(seen.len(), expected.len(), "unexpected extra file or directory");
}

// Check the *live* names before even one reader can run. In particular prove
// that the second interruption saw mixed files, with the old world.dat back
// but the new metadata and both new repairs still in place.
fn inspect(world: &Path, before: &Files, manual: bool, cut: Cut) -> Files {
    let after = files(world);
    let target = if manual { Path::new("") } else { Path::new("autosave") };
    let changed = |path: &Path| before.get(path) != after.get(path);
    let inert = matches!(cut, Cut::Pinned | Cut::Committed);
    assert_eq!(world.join(".save-undo/manifest").is_file(), !inert);
    assert_eq!(world.join(".save-preparing/manifest").is_file(), inert);
    if matches!(cut, Cut::Pinned | Cut::Prepared) {
        let journal = if inert { ".save-preparing" } else { ".save-undo" };
        assert!(after.iter().filter(|(path, _)| !path.starts_with(journal)).eq(before.iter()));
    }
    let meta = matches!(cut, Cut::Meta | Cut::Restored(_) | Cut::Committed);
    assert_eq!(changed(Path::new("world_meta.json")), meta);
    assert_eq!(world.join("autosave/world.dat").is_file(), !(manual && meta));
    assert_eq!(changed(&target.join("world.dat")), matches!(cut, Cut::Data | Cut::Meta | Cut::Committed));
    let chunks = target.join("chunks");
    // Sections are staged together, so a stop after the first rename leaves the
    // others beside their live files. `unchanged` then proves recovery swept them.
    let staged = |path: &Path| path.extension().is_some_and(|ext| ext == "tmp");
    let (waiting, written): (Vec<_>, Vec<_>) =
        after.keys().filter(|path| path.starts_with(&chunks) && changed(path)).partition(|path| staged(path));
    let written = written.len();
    // Three sections gain something. A manual save deletes the one LATE emptied,
    // and an autosave writes it as a fourth record.
    let expected = match cut {
        Cut::Replaced if manual => 2,
        Cut::Replaced => 3,
        _ => 0,
    };
    assert_eq!(waiting.len(), expected, "staged sections {waiting:?}");
    // The world record and its metadata are staged with the last sections.
    assert_eq!(after.contains_key(&target.join("world.dat.tmp")), cut == Cut::Replaced);
    assert_eq!(after.contains_key(Path::new("world_meta.json.tmp")), matches!(cut, Cut::Replaced | Cut::Data));
    match cut {
        Cut::Pinned | Cut::Prepared | Cut::Deleted => assert_eq!(written, 0),
        Cut::Replaced => assert_eq!(written, 1),
        _ => {
            for at in [INSIDE, OUTSIDE, NEW] {
                let path = target.join(section(at));
                assert!(changed(&path) && after.contains_key(&path), "missing repair at {at:?}");
            }
            assert!(changed(&target.join(section(LATE))));
        }
    }
    for at in [EARLY, LATE] {
        let present = after.contains_key(&target.join(section(at)));
        assert_eq!(present, !manual || matches!(cut, Cut::Pinned | Cut::Prepared), "section at {at:?}");
    }
    after
}

#[test]
#[ignore = "Linux process loss rehearsal, see docs/testing/storage-pressure.md"]
fn town_survives_process_loss() {
    for mode in ["manual", "automatic"] {
        let manual = mode == "manual";
        let (root, key) = sandbox();
        let world = root.0.join("disposable").join(FOLDER);
        let run = |action: &str, abrupt| worker(&root.0, &key, action, abrupt);
        run("seed", false);
        let before = files(&world);
        let early = section(EARLY);
        assert!(!before.contains_key(&section(NEW)));
        assert!(!before.contains_key(&Path::new("autosave").join(section(NEW))));
        assert_ne!(before[&early], before[&Path::new("autosave").join(&early)]);
        for (label, cut) in CUTS {
            if !manual && cut == Cut::Deleted {
                continue;
            }
            let action = format!("{mode}-{label}");
            run(&action, true);
            let stopped = inspect(&world, &before, manual, cut);
            if cut == Cut::Meta {
                run(&format!("{mode}-restore"), true);
                inspect(&world, &before, manual, Cut::Restored(1));
                println!("{mode}-restore  stopped after restoring the first file");
            }
            let committed = cut == Cut::Committed;
            // Both ends of the save leave inert backups. Only the latter committed.
            let expected = if committed || cut == Cut::Pinned { &stopped } else { &before };
            let generation = if committed { "new" } else { "old" };
            for _ in 0..2 {
                run(&format!("{mode}-{generation}"), false);
                unchanged(&world, expected);
            }
            println!("{action}  {generation} generation on both fresh opens");
        }
        // A durable commit can leave inert backups until the next save.
        // Supersede either generation and check neither mined plank returns.
        run(&format!("{mode}-tidy"), false);
        for path in [".save-preparing", ".save-undo", "autosave"] {
            assert!(!world.join(path).try_exists().unwrap());
        }
        for at in [EARLY, LATE] {
            assert!(!world.join(section(at)).try_exists().unwrap());
        }
        run("manual-new", false);
    }
}
