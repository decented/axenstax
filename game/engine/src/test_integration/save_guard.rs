//! The save guard (Spec 02 §8.4, the save guard): every `world.dat` writer encodes first, checks the
//! exact bytes against the bound its opener reads with
//! (`save_format::check_world_dat_size`, `handover::checkpoint::WORLD_DATA_BYTES`), and
//! refuses a world past it BEFORE it deletes or writes a chunk, stages a sidecar or
//! replaces a file. The bound is lowered per thread (`save_format::with_world_dat_cap`)
//! rather than writing 64 MiB.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use crate::save::{self, WorldsRootGuard, world_dir};
use crate::save_format::{TOO_BIG_TO_SAVE, with_world_dat_cap};
use crate::world::World;

/// Every file under `dir` with its bytes (an absent `dir` is empty).
fn tree(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, at: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        let Ok(entries) = fs::read_dir(at) else { return };
        for e in entries.flatten() {
            let p = e.path();
            // The lock beside a world's folder (`world_session`) stays, empty, and is no part of any world.
            if at == root && e.file_name().to_string_lossy().ends_with(".session") && fs::metadata(&p).unwrap().len() == 0 {
                continue;
            }
            if p.is_dir() {
                // An empty directory still counts: a refused save must not make one.
                out.insert(format!("{}/", p.strip_prefix(root).unwrap().display()), Vec::new());
                walk(root, &p, out);
            } else {
                out.insert(p.strip_prefix(root).unwrap().display().to_string(), fs::read(&p).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

fn slot() -> crate::player_slot::PlayerSlot {
    crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(0.5, 64.0, 0.5), 1.0)
}

/// A cap one byte under what this world encodes to: the save is "too big" by one byte.
fn one_under(world: &World) -> usize {
    let save = save::build_world_save(world, std::slice::from_ref(&slot()), 1, &[], &[], None, None).unwrap();
    crate::save_format::encode_world_save(&save).unwrap().len() - 1
}

fn assert_too_big(result: Result<(), String>, writer: &str) {
    let why = result.expect_err(writer);
    assert!(why.starts_with(TOO_BIG_TO_SAVE), "{writer}: {why}");
    assert!(why.contains("Nothing was written"), "{writer}: {why}");
}

/// A world with a stone chunk already saved, then mined out (so the next save
/// would delete that chunk's file) and a new stone chunk placed (which the next save
/// would write): the refused save must do neither.
fn mined_world(name: &str) -> World {
    let mut world = World::new();
    world.set_block(2, 70, 2, crate::block::STONE);
    save::save_world(name, &world, std::slice::from_ref(&slot()), 1, &[], &[], None, None).expect("first save");
    assert!(world_dir(name).join("chunks").join("0_4_0.chunk").is_file());
    world.set_block(2, 70, 2, crate::block::AIR);
    world.set_block(40, 70, 40, crate::block::STONE);
    world
}

#[test]
fn the_guard_reads_the_openers_bound_and_counts_exact_bytes() {
    assert_eq!(crate::save_format::world_dat_cap(), crate::handover::checkpoint::WORLD_DATA_BYTES);
    assert_eq!(crate::save_format::world_dat_cap(), 64 * 1024 * 1024);
    with_world_dat_cap(10, || {
        assert!(crate::save_format::check_world_dat_size(&[0; 10]).is_ok(), "the bound is inclusive, as the opener's read");
        assert!(crate::save_format::check_world_dat_size(&[0; 11]).is_err());
    });
    let why = crate::save_format::check_world_dat_size(&vec![0; 64 * 1024 * 1024 + 1]).unwrap_err();
    assert!(why.contains("1 byte over the 64 MiB limit"), "{why}");
}

/// A recoverable save error can be resolved entirely inside the world.
#[test]
fn moving_a_marked_plan_to_the_offhand_fits_a_refused_save_without_losing_its_contents() {
    use crate::item::{Item, ItemStack};
    use crate::save_headroom::Notice;
    let _g = WorldsRootGuard::new("guard_offhand");
    let mut world = World::new();
    let mut player = slot();
    // Keep the test independent of any private Plan body store.
    player.inventory = crate::inventory::Inventory::new();
    let paid = ItemStack::new_block(crate::block::STONE, 17);
    player.inventory.set_slot(2, Some(paid.clone()));
    save::save_world("w", &world, std::slice::from_ref(&player), 1, &[], &[], None, None).unwrap();
    save::autosave_world("w", &world, std::slice::from_ref(&player), 1, &[], &[], None, None).unwrap();
    let before = tree(&world_dir("w"));

    let mut plan = crate::plan::PlanData::debug_3x3_stone();
    plan.set_mark(crate::plan_mark::MarkKey([7; 32]));
    let item = ItemStack { item: Item::Plan(plan), count: 1 };
    player.inventory.set_slot(0, Some(item.clone()));
    world.set_block(2, 70, 2, crate::block::STONE);
    let snapshot = save::build_world_save(&world, std::slice::from_ref(&player), 1, &[], &[], None, None).unwrap();
    let cap = crate::save_format::encode_world_save(&snapshot).unwrap().len() - 1;
    with_world_dat_cap(cap, || {
        let write = |player: &crate::player_slot::PlayerSlot| {
            save::save_world_superseding_autosave("w", &world, std::slice::from_ref(player), 1, &[], &[], None, None)
        };
        assert_too_big(write(&player), "the Plan in the pack");
        assert_eq!(tree(&world_dir("w")), before);
        let notice = Notice::refused(std::slice::from_ref(&player));
        let advice = notice.pause_message(std::slice::from_ref(&player));
        assert!(advice.contains("Plan from hotbar slot 1") && advice.contains("off-hand"), "{advice}");
        assert_eq!(player.inventory.slot(0), Some(&item), "the warning itself moves nothing");

        let mut main = player.inventory.take_slot(0);
        assert!(crate::hands::swap(&mut main, &mut player.offhand));
        player.inventory.set_slot(0, main);
        assert!(!notice.pause_message(std::slice::from_ref(&player)).contains("empty off-hand"));
        assert!(!Notice::refused(std::slice::from_ref(&player)).message().contains("empty off-hand"));
        write(&player).expect("the same limit now fits");
    });

    let mut restored = World::new();
    let (saved, _) = save::load_world("w", &mut restored).unwrap();
    assert_eq!(restored.get_block(2, 70, 2), crate::block::STONE);
    let mut pack = crate::inventory::Inventory::new();
    save::restore_inventory(&mut pack, &saved.players[0].inventory);
    assert_eq!(pack.slots_iter().flatten().count(), 1);
    assert_eq!(pack.slot(2), Some(&paid));
    assert_eq!(save::restore_offhand(saved.player_offhands.as_ref(), 0), Some(item));
}

#[test]
fn periodic_warnings_rearm_only_after_room_returns_and_preserve_recovery() {
    use crate::save_headroom::Notice;
    let mut session = crate::world_exit::SessionSaves::opened(true);
    with_world_dat_cap(100, || {
        assert!(session.committed_size(90, true).unwrap().contains("10 bytes left"));
        assert!(session.committed_size(99, true).is_none());
        assert_eq!(session.size_notice, Some(Notice::Near { left: 1, cap: 100 }));
        assert!(session.committed_size(100, true).unwrap().contains("0 bytes left"));
        assert!(session.committed_size(100, true).is_none());
        assert!(session.committed_size(89, true).is_none());
        assert_eq!(session.size_notice, None);
        assert!(session.committed_size(90, true).is_some());
        assert!(session.keeps_autosave());
        assert!(session.committed_size(90, false).is_some());
        assert!(!session.keeps_autosave());
        assert!(session.committed_size(80, false).is_none());
        assert_eq!(session.size_notice, None);
        session.size_notice = Some(Notice::refused(&[]));
        assert!(session.committed_size(80, false).unwrap().contains("fits again"));
        assert_eq!(session.size_notice, None);
    });
}

/// The native folder writer, a later save: the stale-chunk delete, the new chunk and
/// `world.dat` all wait for the guard. And a world exactly at the bound saves.
#[test]
fn native_save_past_the_bound_deletes_and_writes_nothing() {
    let _g = WorldsRootGuard::new("guard_native");
    let world = mined_world("w");
    // A crash-recovery autosave beside it, which the live session's save drops only on commit.
    save::autosave_world("w", &world, std::slice::from_ref(&slot()), 1, &[], &[], None, None).expect("autosave");
    let before = tree(&world_dir("w"));
    assert!(before.contains_key("autosave/world.dat"));
    let cap = one_under(&world);
    with_world_dat_cap(cap, || {
        assert_too_big(
            save::check_world_save_size(&world, std::slice::from_ref(&slot()), 1, &[], &[], None, None),
            "the host's preflight",
        );
        assert_too_big(
            save::save_world("w", &world, std::slice::from_ref(&slot()), 1, &[], &[], None, None),
            "save_world",
        );
        assert_too_big(
            save::save_world_superseding_autosave("w", &world, std::slice::from_ref(&slot()), 1, &[], &[], None, None),
            "the live session's save",
        );
    });
    assert_eq!(tree(&world_dir("w")), before, "the last save is untouched, its mined chunk file included");
    // At exactly the bound it saves as before: the mined chunk goes, the new one lands.
    with_world_dat_cap(cap + 1, || {
        save::save_world("w", &world, std::slice::from_ref(&slot()), 1, &[], &[], None, None).expect("fits exactly")
    });
    assert!(!world_dir("w").join("chunks").join("0_4_0.chunk").exists());
    assert!(world_dir("w").join("chunks").join("2_4_2.chunk").is_file());
    assert!(save::check_world_save_size(&world, std::slice::from_ref(&slot()), 1, &[], &[], None, None).is_ok());
}

/// A first save that committed `world.dat` but was cut short before publishing
/// `chunks.new/`: a refused save must not finish that publish either (review 1).
#[test]
fn refused_save_leaves_a_committed_first_save_unpublished() {
    let _g = WorldsRootGuard::new("guard_staged");
    let cut = |f: &mut dyn FnMut() -> Result<(), String>| {
        save::FIRST_SAVE_CUT.with(|c| c.set(Some(save::FirstSaveCut::BeforePublish)));
        let r = f();
        save::FIRST_SAVE_CUT.with(|c| c.set(None));
        r
    };
    // The native writer.
    let mut world = World::new();
    world.set_block(2, 70, 2, crate::block::STONE);
    cut(&mut || save::save_world("n", &world, std::slice::from_ref(&slot()), 1, &[], &[], None, None))
        .expect_err("cut short before the publish");
    assert!(world_dir("n").join("world.dat").is_file() && world_dir("n").join(save::STAGED_CHUNKS).is_dir());
    world.set_block(40, 70, 40, crate::block::STONE);
    let before = tree(&world_dir("n"));
    with_world_dat_cap(one_under(&world), || {
        assert_too_big(
            save::save_world("n", &world, std::slice::from_ref(&slot()), 1, &[], &[], None, None),
            "save_world over a staged first save",
        );
    });
    assert_eq!(tree(&world_dir("n")), before, "chunks.new/ is still unpublished");

    // The dedicated server.
    let mut server = crate::server::GameServer::new(0, "d".to_string(), 1);
    server.world.set_block(2, 70, 2, crate::block::STONE);
    cut(&mut || server.try_save()).expect_err("cut short before the publish");
    assert!(world_dir("d").join(save::STAGED_CHUNKS).is_dir());
    server.world.set_block(40, 70, 40, crate::block::STONE);
    let before = tree(&world_dir("d"));
    let size = server.encode_world_dat(None, crate::save::tamed_mobs_to_saved(&server.ecs).unwrap()).unwrap().len();
    with_world_dat_cap(size - 1, || assert_too_big(server.try_save(), "the server over a staged first save"));
    assert_eq!(tree(&world_dir("d")), before);
    // Under the bound both finish the publish and save.
    save::save_world("n", &world, std::slice::from_ref(&slot()), 1, &[], &[], None, None).expect("saves");
    server.try_save().expect("saves");
    for name in ["n", "d"] {
        assert!(!world_dir(name).join(save::STAGED_CHUNKS).exists(), "{name}: published");
    }
}

/// A fork re-encodes the saves it carries: one past the bound is not made, and the
/// source is untouched (review 1).
#[test]
fn fork_past_the_bound_is_not_made() {
    let _g = WorldsRootGuard::new("guard_fork");
    let mut world = World::new();
    world.set_block(2, 70, 2, crate::block::STONE);
    save::save_world("src", &world, std::slice::from_ref(&slot()), 1, &[], &[], None, None).expect("saves");
    let before = tree(&save::worlds_root());
    with_world_dat_cap(16, || {
        let why = save::fork_world("src", "Src").expect_err("refused");
        assert!(why.contains(TOO_BIG_TO_SAVE), "{why}");
    });
    assert_eq!(tree(&save::worlds_root()), before, "no fork folder, the source as it was");
    save::fork_world("src", "Src").expect("forks under the bound");
}

/// A source whose `world.dat` fits and whose autosave does not, for the fork tests:
/// the autosave carries thirty seats, the primary one.
fn source_with_a_bigger_autosave() -> (usize, usize) {
    let mut world = World::new();
    world.set_block(2, 70, 2, crate::block::STONE);
    save::save_world("src", &world, std::slice::from_ref(&slot()), 1, &[], &[], None, None).expect("saves");
    let seats: Vec<_> = (0..30).map(|_| slot()).collect();
    let big = save::build_world_save(&world, &seats, 1, &[], &[], None, None).unwrap();
    let big = crate::save_format::encode_world_save(&big).unwrap();
    fs::create_dir_all(world_dir("src").join("autosave")).unwrap();
    fs::write(world_dir("src").join("autosave").join("world.dat"), &big).unwrap();
    (fs::read(world_dir("src").join("world.dat")).unwrap().len(), big.len())
}

/// Another fork picking the same folder name while this one runs (review 2, blocker 1):
/// the hook drops that other fork's file into the folder this fork would pick. A fork
/// refused for its autosave never removes it, and writes nothing of its own.
#[test]
fn a_refused_fork_never_removes_another_forks_folder() {
    let _g = WorldsRootGuard::new("guard_fork_race");
    let (primary, autosave) = source_with_a_bigger_autosave();
    assert!(primary < autosave);
    let name = save::sanitize_folder_name("Src (fork)");
    let other = world_dir(&name).join("other-fork.txt");
    let before = tree(&save::worlds_root());
    let o = other.clone();
    let refused = save::with_fork_read_hook(
        Box::new(move |_| {
            if !o.exists() {
                fs::create_dir_all(o.parent().unwrap()).unwrap();
                fs::write(&o, b"theirs").unwrap();
            }
        }),
        || with_world_dat_cap(primary, || save::fork_world("src", "Src")),
    );
    assert!(refused.expect_err("the autosave is too big").contains(TOO_BIG_TO_SAVE));
    assert_eq!(fs::read(&other).unwrap(), b"theirs", "the other fork's folder is kept");
    let mut after = tree(&save::worlds_root());
    after.remove(&format!("{name}/"));
    after.remove(&format!("{name}/other-fork.txt"));
    assert_eq!(after, before, "nothing of this fork was written");
}

/// The same race on a fork that fits: it takes the next free name, and the other
/// fork's folder holds only what that fork put there.
#[test]
fn a_fork_reserves_its_folder() {
    let _g = WorldsRootGuard::new("guard_fork_reserve");
    source_with_a_bigger_autosave();
    let name = save::sanitize_folder_name("Src (fork)");
    let other = world_dir(&name).join("other-fork.txt");
    let o = other.clone();
    let made = save::with_fork_read_hook(
        Box::new(move |_| {
            if !o.exists() {
                fs::create_dir_all(o.parent().unwrap()).unwrap();
                fs::write(&o, b"theirs").unwrap();
            }
        }),
        || save::fork_world("src", "Src"),
    )
    .expect("forks");
    assert_ne!(made, name, "the fork took another folder");
    let theirs = tree(&world_dir(&name));
    assert_eq!(theirs.keys().collect::<Vec<_>>(), ["other-fork.txt"], "nothing of this fork in theirs");
    assert!(world_dir(&made).join("world.dat").is_file() && world_dir(&made).join("autosave").join("world.dat").is_file());
}

/// An entry refused after the open keeps the stale autosave (review 2, major 2):
/// `PreferKeepStale` leaves it, and `clear_stale_autosave` takes it only when it is
/// older than `world.dat`.
#[test]
fn a_stale_autosave_waits_for_the_entry() {
    let _g = WorldsRootGuard::new("guard_stale_autosave");
    let mut world = World::new();
    world.set_block(2, 70, 2, crate::block::STONE);
    save::autosave_world("w", &world, std::slice::from_ref(&slot()), 1, &[], &[], None, None).expect("autosave");
    std::thread::sleep(std::time::Duration::from_millis(20));
    save::save_world("w", &world, std::slice::from_ref(&slot()), 1, &[], &[], None, None).expect("a newer save");
    let before = tree(&world_dir("w"));
    let opened = crate::world_open::open_world("w", &mut World::new(), crate::world_open::AutosavePolicy::PreferKeepStale)
        .expect("opens");
    assert!(matches!(
        opened,
        crate::world_open::OpenedWorld::Loaded { from: crate::world_open::OpenedFrom::LastSave, .. }
    ));
    assert_eq!(tree(&world_dir("w")), before, "the open leaves the older autosave");
    crate::world_open::clear_stale_autosave("w");
    assert!(!world_dir("w").join("autosave").join("world.dat").exists(), "the entry's clear takes it");
    // A newer autosave is never taken by it.
    std::thread::sleep(std::time::Duration::from_millis(20));
    save::autosave_world("w", &world, std::slice::from_ref(&slot()), 1, &[], &[], None, None).expect("autosave");
    crate::world_open::clear_stale_autosave("w");
    assert!(world_dir("w").join("autosave").join("world.dat").is_file());
}

/// The first save (native and the import's `write_world_folder`): a refused one
/// leaves no `world.dat`, no `chunks/` and no `chunks.new/`.
#[test]
fn first_save_past_the_bound_leaves_a_new_world() {
    let _g = WorldsRootGuard::new("guard_first");
    let mut world = World::new();
    world.set_block(2, 70, 2, crate::block::STONE);
    let cap = one_under(&world);
    with_world_dat_cap(cap, || {
        assert_too_big(
            save::save_world("n", &world, std::slice::from_ref(&slot()), 1, &[], &[], None, None),
            "first save_world",
        );
        let s = save::build_world_save(&world, std::slice::from_ref(&slot()), 1, &[], &[], None, None).unwrap();
        assert_too_big(save::write_world_folder("i", &save::WorldMeta::new("i"), &s, &world), "write_world_folder");
        // `write_first_save` checks on its own too (the server's first save calls it directly).
        fs::create_dir_all(world_dir("f")).unwrap();
        let bytes = crate::save_format::encode_world_save(&s).unwrap();
        assert_too_big(
            save::write_first_save(
                &world_dir("f"),
                &world,
                &bytes,
                save::AtCommit::KeepAutosave,
                save::ChunksToWrite::ChangedColumns,
            ),
            "write_first_save",
        );
    });
    for name in ["n", "i", "f"] {
        let left = tree(&world_dir(name));
        assert!(left.is_empty(), "{name}: a refused first save writes nothing: {:?}", left.keys().collect::<Vec<_>>());
    }
    save::save_world("n", &world, std::slice::from_ref(&slot()), 1, &[], &[], None, None).expect("under the bound");
    assert!(world_dir("n").join("world.dat").is_file());
}

/// The autosave: its own `autosave/` (its stale delete, chunks and `world.dat`) waits for the guard.
#[test]
fn autosave_past_the_bound_writes_nothing() {
    let _g = WorldsRootGuard::new("guard_autosave");
    let mut world = World::new();
    world.set_block(2, 70, 2, crate::block::STONE);
    save::autosave_world("a", &world, std::slice::from_ref(&slot()), 1, &[], &[], None, None).expect("first autosave");
    world.set_block(2, 70, 2, crate::block::AIR);
    world.set_block(40, 70, 40, crate::block::STONE);
    let before = tree(&world_dir("a"));
    with_world_dat_cap(one_under(&world), || {
        assert_too_big(
            save::autosave_world("a", &world, std::slice::from_ref(&slot()), 1, &[], &[], None, None),
            "autosave_world",
        );
    });
    assert_eq!(tree(&world_dir("a")), before);
    save::autosave_world("a", &world, std::slice::from_ref(&slot()), 1, &[], &[], None, None).expect("under the bound");
    assert_ne!(tree(&world_dir("a")), before);
}

/// The dedicated server's save, first and later: nothing staged, deleted or written.
#[test]
fn dedicated_save_past_the_bound_writes_nothing() {
    let _g = WorldsRootGuard::new("guard_dedicated");
    let mut server = crate::server::GameServer::new(0, "d".to_string(), 1);
    server.world.set_block(2, 70, 2, crate::block::STONE);
    let size = |s: &crate::server::GameServer| {
        s.encode_world_dat(None, crate::save::tamed_mobs_to_saved(&s.ecs).unwrap()).unwrap().len()
    };
    with_world_dat_cap(size(&server) - 1, || assert_too_big(server.try_save(), "the server's first save"));
    assert!(tree(&world_dir("d")).is_empty(), "a refused first save leaves the world new");

    assert!(!server.near_limit_logged.get(), "a refusal is never a near-limit success");
    with_world_dat_cap(size(&server), || {
        server.try_save().expect("first save");
        assert!(server.near_limit_logged.get(), "a successful exact fit warns");
    });
    server.world.set_block(2, 70, 2, crate::block::AIR);
    server.world.set_block(40, 70, 40, crate::block::STONE);
    let before = tree(&world_dir("d"));
    with_world_dat_cap(size(&server) - 1, || {
        assert_too_big(server.try_save(), "the server's later save");
        // `save()` keeps running and logs the refusal once, not at every autosave.
        server.save();
        let first = server.too_big_logged.get().expect("the refusal is logged");
        server.save();
        assert_eq!(server.too_big_logged.get(), Some(first), "not again within the interval");
    });
    assert_eq!(tree(&world_dir("d")), before);
    server.save();
    assert!(server.too_big_logged.get().is_none(), "a save that lands clears it");
    assert!(!server.near_limit_logged.get(), "a smaller save re-arms the early warning");
    assert_ne!(tree(&world_dir("d")), before);
}

/// The 2026-12 security review: the guard's decode (`save::world_dat_too_big_to_open`) runs once per save,
/// in the writer that commits the bytes, and never in a preflight on the game or tick thread (an autosave's
/// `ready_autosave`, which a background autosave runs on the game thread, a host's preflight and a server's
/// `ready_save`). Before, a manual save decoded the world twice and a host's three times.
#[test]
fn the_guard_decodes_once_per_save_and_never_in_a_preflight() {
    let _g = WorldsRootGuard::new("guard_decodes_once");
    let decodes = save::save_guard_decodes;
    let seat = slot();
    let seats = std::slice::from_ref(&seat);
    let mut world = World::new();
    world.set_block(2, 70, 2, crate::block::STONE);
    for what in ["a first save", "a later save"] {
        let at = decodes();
        save::save_world("o", &world, seats, 1, &[], &[], None, None).expect(what);
        assert_eq!(decodes() - at, 1, "{what}");
        world.set_block(40, 70, 40, crate::block::STONE);
    }
    let at = decodes();
    save::autosave_world("o", &world, seats, 1, &[], &[], None, None).expect("autosave");
    assert_eq!(decodes() - at, 1, "an autosave");
    let at = decodes();
    let ready = save::ready_autosave("o", &world, seats, 1, &[], &[], None, None, &mut |_, _| {});
    assert!(ready.is_ok());
    assert_eq!(decodes(), at, "an autosave's preflight runs no decode");
    save::check_world_save_size(&world, seats, 1, &[], &[], None, None).expect("a host's preflight");
    assert_eq!(decodes(), at, "a host's preflight runs no decode");

    let mut server = crate::server::GameServer::new(0, "p".to_string(), 1);
    server.world.set_block(2, 70, 2, crate::block::STONE);
    for what in ["a server's first save", "a server's later save"] {
        let at = decodes();
        server.try_save().expect(what);
        assert_eq!(decodes() - at, 1, "{what}");
        server.world.set_block(40, 70, 40, crate::block::STONE);
    }
    let at = decodes();
    assert!(server.ready_save(None).is_ok());
    assert_eq!(decodes(), at, "a server's preflight runs no decode");
}

/// The selected-player snapshot (`personal_adapter::write_world_snapshot`).
#[test]
fn selected_snapshot_past_the_bound_keeps_the_old_world_dat() {
    let _g = WorldsRootGuard::new("guard_snapshot");
    let _world = mined_world("s");
    let dir = world_dir("s");
    let mut snapshot = save::read_world_save(&fs::read(dir.join("world.dat")).unwrap()).unwrap();
    snapshot.seed = 7;
    let before = tree(&dir);
    let size = crate::save_format::encode_world_save(&snapshot).unwrap().len();
    with_world_dat_cap(size - 1, || {
        assert_too_big(
            crate::handover::live::personal_adapter::write_world_snapshot(&dir, &dir, &mut snapshot),
            "write_world_snapshot",
        );
    });
    assert_eq!(tree(&dir), before);
    crate::handover::live::personal_adapter::write_world_snapshot(&dir, &dir, &mut snapshot).expect("under the bound");
    assert_ne!(tree(&dir), before);
}

#[test]
fn the_player_is_told_plainly() {
    let why = with_world_dat_cap(1, || crate::save_format::check_world_dat_size(&[0; 2]).unwrap_err());
    let toast = crate::world_exit::save_failed_toast(&why);
    assert!(toast.starts_with("This world is too big to save."), "{toast}");
    assert!(toast.ends_with("1 byte over the 1 byte limit. Nothing was written."), "{toast}");
    assert!(!toast.contains("Couldn't save"), "{toast}");
}

/// The body of `fn name(` in `src`, braces matched from its first `{`, comment lines dropped.
fn body(src: &str, name: &str) -> String {
    let at = src.find(&format!("fn {name}(")).unwrap_or_else(|| panic!("fn {name} not found"));
    let open = at + src[at..].find('{').unwrap();
    let mut depth = 0usize;
    let mut end = open;
    for (i, c) in src[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end = open + i;
                    break;
                }
            }
            _ => {}
        }
    }
    src[open..end].lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n")
}

/// Lint: the journal's free-disk preflight runs before the save makes its undo folder or touches a file.
#[test]
fn the_free_disk_preflight_runs_before_the_journal_starts() {
    let src = include_str!("../save_transaction.rs");
    let b = body(src, "write");
    let size = b.find("check_world_dat_size(").expect("size guard");
    let room = b.find("check_free_space(").expect("no free-disk preflight in the save journal");
    assert!(size < room, "the size guard comes first");
    for step in ["create_dir_all", "prepare(root,", "before_commit(", "finish(root", "remove(&path)"] {
        let at = b.find(step).unwrap_or_else(|| panic!("`{step}` not found in write"));
        assert!(room < at, "`{step}` runs before the free-disk preflight");
    }
}

/// Lint: each `world.dat` writer calls the guard before its first destructive step.
/// A new writer, or a step moved above the check, fails here.
#[test]
fn every_writer_checks_before_its_first_destructive_step() {
    let save_rs = include_str!("../save.rs");
    let server_rs = include_str!("../server.rs");
    let adapter_rs = include_str!("../handover/live/personal_adapter.rs");
    const DESTRUCTIVE: &[&str] = &[
        "remove_file",
        "remove_dir_all",
        "write_atomic",
        "create_dir_all",
        "joiner_stage::stage",
        "joiner_stage::settle",
        "finish_staged_first_save",
        "settle_joiner_stage",
        "commit_world_files",
        "save_transaction::write(",
        "save_transaction::recover(",
        "prepare(root,",
        "quarantine_corrupt(",
        "write_first_save(",
        "write_world_folder_encoded(",
        "before_commit(",
    ];
    for (file, src, writer) in [
        ("save.rs", save_rs, "scrubbed_fork_saves"),
        ("save.rs", save_rs, "write_world_folder"),
        ("save.rs", save_rs, "ready_autosave"),
        ("save.rs", save_rs, "write_first_save"),
        ("server.rs", server_rs, "ready_save"),
        ("save_transaction.rs", include_str!("../save_transaction.rs"), "write"),
        ("personal_adapter.rs", adapter_rs, "write_world_snapshot"),
    ] {
        let b = body(src, writer);
        let check = b
            .find("check_world_dat_size(")
            .or_else(|| b.find("check_world_dat_len("))
            .unwrap_or_else(|| panic!("{file} {writer}: no save guard"));
        for step in DESTRUCTIVE {
            if let Some(at) = b.find(step) {
                assert!(check < at, "{file} {writer}: `{step}` runs before the save guard");
            }
        }
    }
    // An autosave is made ready, size guard and earlier joiner stage included, before it writes.
    let b = body(save_rs, "autosave_world_with");
    let ready = b.find("ready_autosave(").expect("autosave_world_with: no save guard");
    for step in DESTRUCTIVE {
        assert!(b.find(step).is_none_or(|at| ready < at), "autosave_world_with: `{step}` runs before the save guard");
    }
    let b = body(save_rs, "ready_autosave");
    for step in ["save_transaction::write(", "before_commit("] {
        assert!(!b.contains(step), "ready_autosave: `{step}` belongs to whoever writes it");
    }
    // A server's save, on either thread, is made ready first. The one written here waits for the one written there.
    let b = body(server_rs, "try_save_sorted");
    let ready = b.find("self.ready_save(").expect("try_save_sorted: no save guard");
    assert!(b.find("finish_background_save()").expect("it waits for a save thread") < ready);
    for step in DESTRUCTIVE {
        assert!(b.find(step).is_none_or(|at| ready < at), "try_save_sorted: `{step}` runs before the save guard");
    }
    // So is the one a save thread writes, joiners' records included, before the thread starts.
    let background = include_str!("../background_save.rs");
    let b = body(background, "take");
    assert!(b.find("ready_autosave(").unwrap() < b.find("joiner_rows").unwrap(), "rows are taken once settled");
    for step in DESTRUCTIVE {
        assert!(!b.contains(step), "take: `{step}` belongs on the save thread");
    }
    let b = body(background, "start_background_save");
    let at = |step: &str| b.find(step).unwrap_or_else(|| panic!("start_background_save: no {step}"));
    assert!(at("live_parts()?") < at("take(&") && at("take(&") < at("Running::start("));
    // Whatever saves, leaves or hands over the world first waits for that thread.
    for (src, entry, wait, next) in [
        (include_str!("../world_exit.rs"), "save_live_world_sorted", "join_background_save()", "write_native_save("),
        (include_str!("../world_exit.rs"), "leave_then", "finish_background_save()", "handover_on_leave()"),
        (include_str!("../gameplay_attachment.rs"), "prepare_local_gameplay", "finish_background_save()", "confirm_durable("),
        (include_str!("../handover_game.rs"), "begin_handover_with", "finish_background_save()", "prepare_local_gameplay()"),
        (include_str!("../handover_game.rs"), "poll_handover", "finish_background_save()", "pump_handover_source("),
    ] {
        let b = body(src, entry);
        let waits = b.find(wait).unwrap_or_else(|| panic!("{entry}: never waits for a save thread"));
        assert!(waits < b.find(next).unwrap(), "{entry}: `{next}` runs during a save");
    }
    // `save_world_at` runs the read-only refusals and the recovery of a committed first save
    // first (they keep the last save as it is), then the guard, then its stale-chunk deletes.
    let b = body(save_rs, "save_world_at");
    let check = b.find("check_world_dat_len(").expect("save_world_at: no save guard");
    for step in ["save_transaction::recover(", "write_world_folder_encoded("] {
        assert!(check < b.find(step).unwrap(), "save_world_at: `{step}` runs before the save guard");
    }
    // A host's saves run the preflight before `save_with_joiners` settles the joiner stage.
    let world_exit_rs = include_str!("../world_exit.rs");
    let game_loop_rs = include_str!("../game_loop.rs");
    let start = game_loop_rs.find("// Autosave every 5 minutes").expect("the autosave block");
    let end = start + game_loop_rs[start..].find("// Spec 40 persistence").expect("its end");
    let periodic = &game_loop_rs[start..end];
    assert!(periodic.contains("self.autosave_live_world()"));
    assert!(!periodic.contains("save_with_joiners("));
    for (entry, kind) in [("save_live_world_sorted", "Manual"), ("autosave_live_world", "Autosave")] {
        let b = body(world_exit_rs, entry);
        assert!(b.contains(&format!("self.write_native_save(NativeSave::{kind})")), "{entry}: no shared writer");
        assert!(!b.contains("save_with_joiners("), "{entry}: bypassed the shared preflight");
    }
    let live = body(world_exit_rs, "write_native_save");
    assert!(live.contains("NativeSave::Manual => crate::save::save_world_superseding_autosave_with"));
    assert!(live.contains("NativeSave::Autosave => crate::save::autosave_world_with"));
    assert_eq!(live.matches("save_with_joiners(").count(), 1);
    let joiners = live.find("save_with_joiners(").expect("shared host save");
    let pre = live[joiners..].find("check_world_save_size(").expect("no host preflight");
    assert!(pre < 120, "save_with_joiners's preflight is the size check");
    // `save_with_joiners` runs its preflight before it settles anything.
    let b = body(include_str!("../joiner_save.rs"), "save_with_joiners");
    assert!(b.find("preflight()?").unwrap() < b.find("settle_joiner_stage").unwrap());
    // A fork checks both saves before it reserves or fills its folder.
    let b = body(save_rs, "fork_world");
    let checked = b.find("scrubbed_fork_saves(").expect("fork_world checks its saves");
    for step in ["reserve_world_folder(", "copy_recognised_for_fork(", "remove_dir_all"] {
        assert!(checked < b.find(step).unwrap(), "fork_world: `{step}` runs before its saves are checked");
    }
    // A world entry clears a stale autosave only after its selected-player writes.
    let cs = include_str!("../chunk_stream.rs");
    let clear = cs.find("clear_stale_autosave(").expect("the deferred clear");
    assert!(cs.rfind("write_world_snapshot(").unwrap() < clear, "the clear comes after the snapshot write");
    assert!(!cs.contains("AutosavePolicy::Prefer,"), "the world entry leaves the stale autosave to that clear");
    // The pre-checked tail is reached only from those two callers.
    assert_eq!(save_rs.matches("write_world_folder_encoded(name").count(), 2);
    // Every native `world.dat` write outside tests goes through one of the writers above.
    let writes = |src: &str| {
        src.split("#[cfg(test)]\nmod tests").next().unwrap().matches(".join(\"world.dat\"), ").count()
    };
    assert_eq!(writes(save_rs), 1, "save.rs: write_first_save");
    assert_eq!(writes(include_str!("../save_transaction.rs")), 1, "manual, automatic and dedicated saves");
    assert_eq!(writes(adapter_rs), 1, "personal_adapter.rs: write_world_snapshot");
}
