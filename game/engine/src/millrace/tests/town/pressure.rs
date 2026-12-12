//! Opt-in Linux filesystem rehearsal. See docs/testing/storage-pressure.md.
//! Only the disposable child ever opens a world. The two pressure tests use
//! real kernel errors. Only the separate process loss rehearsal arms cuts.
use super::*;
mod crash;
mod volume;
use crate::{
    chunk_record::{FREE_LEN, WIRE_LEN},
    persona_store::Owner,
    plan::{self, CapturedCell, PlanData},
    plan_mark, plan_tables, plan_wash,
};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    env, fs,
    io::Write,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::{Path, PathBuf},
    process::Command,
};

const WORKER: &str = "millrace::tests::town::pressure::disposable_storage_child";
const ARGS: [&str; 5] = ["--exact", WORKER, "--ignored", "--nocapture", "--test-threads=1"];
const KEY: &str = "AXENSTAX_DISPOSABLE_TOWN_KEY";
const STEP: &str = "AXENSTAX_DISPOSABLE_TOWN_STEP";
const DONE: &str = "completed disposable town step";

// This wrapper is a new process with piped output, never the test runner.
// Preserve the hard limit, never raise an existing soft limit, then exec
// just the disposable worker. Ignored SIGXFSZ lets write() return EFBIG.
const LIMITER: &str = r#"
import os, resource, signal, sys
cap = int(sys.argv[1])
soft, hard = resource.getrlimit(resource.RLIMIT_FSIZE)
assert 0 < cap <= 16384 and (soft == resource.RLIM_INFINITY or cap <= soft)
signal.signal(signal.SIGXFSZ, signal.SIG_IGN)
resource.setrlimit(resource.RLIMIT_FSIZE, (cap, hard))
os.execv(sys.argv[2], sys.argv[2:])
"#;

fn cap(step: &str) -> Option<usize> {
    match step {
        "manifest" => Some(32),          // shorter than even the journal header
        "section" => Some(FREE_LEN - 1), // the paid section still fits
        "record" => Some(FREE_LEN),      // both sections fit
        "prepare" | "recover" | "retry" | "reopen" | "full-manifest" | "full-section" | "full-record" => None,
        _ => panic!("unknown pressure step"),
    }
}

struct Sandbox(PathBuf);

impl Drop for Sandbox {
    fn drop(&mut self) {
        if let Err(e) = fs::remove_dir_all(&self.0)
            && !std::thread::panicking()
        {
            panic!("could not remove the private test directory: {e}");
        }
    }
}

fn launch(root: &Path, key: &str, step: &str, limit: Option<usize>) -> std::process::Output {
    let exe = env::current_exe().unwrap();
    let mut command = if let Some(limit) = limit {
        let mut child = Command::new("python3");
        child.args(["-I", "-S", "-B", "-c", LIMITER]).arg(limit.to_string()).arg(exe);
        child
    } else {
        Command::new(exe)
    };
    command
        .current_dir(root)
        .env_clear()
        .env("TMPDIR", root)
        .env("HOME", root)
        .env(KEY, key)
        .env(STEP, step)
        .args(ARGS)
        .output()
        .expect("launch the isolated test child")
}

fn run(root: &Path, key: &str, step: &str) {
    let out = launch(root, key, step, cap(step));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && stdout.contains(&format!("{DONE} {step}")),
        "{step}: {}\n{stdout}\n{}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    if let Some(limit) = cap(step) {
        println!("{step}  short write at {limit} bytes, EFBIG on the expected file");
    } else if step.starts_with("full-") {
        println!("{step}  ENOSPC on the expected file");
    }
}

fn section(at: Cell) -> PathBuf {
    let (x, y, z) = cell(at);
    let [x, y, z] = [x, y, z].map(|v| v.div_euclid(crate::chunk::CHUNK_SIZE as i32));
    format!("chunks/{x}_{y}_{z}.chunk").into()
}

// Include empty directories. A leaked journal or temp file is a failure too.
fn files(world: &Path) -> BTreeMap<PathBuf, Option<[u8; 32]>> {
    let mut seen = BTreeMap::new();
    let mut dirs = vec![world.to_owned()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let ty = entry.file_type().unwrap();
            let hash = if ty.is_dir() {
                dirs.push(path.clone());
                None
            } else {
                assert!(ty.is_file());
                Some(Sha256::digest(fs::read(&path).unwrap()).into())
            };
            seen.insert(path.strip_prefix(world).unwrap().to_owned(), hash);
        }
    }
    seen
}

#[test]
#[ignore = "Linux kernel file-size rehearsal, see docs/testing/storage-pressure.md"]
fn town_save_under_file_pressure() {
    rehearse(&["manifest", "section", "record"]);
}

fn sandbox() -> (Sandbox, String) {
    let mut random = [0; 16];
    getrandom::fill(&mut random).unwrap();
    let key = hex::encode(random);
    let path = fs::canonicalize(env::temp_dir()).unwrap().join(format!("axenstax-town-pressure-{key}"));
    // Exclusive creation before arming cleanup. Never adopt an existing path.
    fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
    let root = Sandbox(path);
    fs::create_dir(root.0.join("disposable")).unwrap();
    (root, key)
}

fn rehearse(steps: &[&str]) {
    let (root, key) = sandbox();
    let world = root.0.join("disposable").join(FOLDER);
    run(&root.0, &key, "prepare");
    let before = files(&world);
    assert!(fs::metadata(world.join("world.dat")).unwrap().len() > FREE_LEN as u64);
    for &step in steps {
        // Inspect before recovery too. No deferred cleanup or partial new file.
        for action in [step, "recover"] {
            run(&root.0, &key, action);
            let after = files(&world);
            assert_eq!(after.len(), before.len());
            for (file, bytes) in &before {
                assert_eq!(after.get(file), Some(bytes), "{step} ({action}) changed {}", file.display());
            }
        }
    }
    run(&root.0, &key, "retry");
    let after = files(&world);
    assert!(after.keys().eq(before.keys()));
    let changed: Vec<_> = after.keys().filter(|p| before[*p] != after[*p]).cloned().collect();
    let mut expected = [section(INSIDE), section(OUTSIDE), PathBuf::from("world.dat")];
    expected.sort();
    assert_eq!(changed, expected);
    assert_eq!(fs::metadata(world.join(section(INSIDE))).unwrap().len(), FREE_LEN as u64);
    assert_eq!(fs::metadata(world.join(section(OUTSIDE))).unwrap().len(), WIRE_LEN as u64);
    run(&root.0, &key, "reopen");
    println!("{} entries preserved on each refusal. Retry changed {changed:?}", before.len());
}

// A sound two-course foundation makes the world record larger than either
// section. Mark it as a signed-out player. No secret enters a profile.
fn drawing() -> PlanData {
    let mut body = PlanData::debug_3x3_stone();
    body.name = "Mill foundation".into();
    body.width = 32;
    body.depth = 32;
    body.height = 2;
    body.cells.clear();
    for ry in 0..body.height {
        for rx in 0..body.width {
            for rz in 0..body.depth {
                body.cells.push(CapturedCell { rx, ry, rz, block_id: block::STONE, meta: 0 });
            }
        }
    }
    body.version = plan::MARKED_PLAN_VERSION;
    body.derivation_chain[0].plan_name.clone_from(&body.name);
    body.derivation_chain[0].plan_hash = plan::content_hash(&body);
    assert!(plan_wash::is_sound(&body, plan_wash::blocks()));
    body
}

fn seed() -> TestHost {
    drop(prepare());
    let mut h = local();
    h.tick(40);
    h.teleport_player(0, feet((1, 1, 8)));
    h.tick(40);
    assert_town(h.world(), h.server.tick_counter);
    let mut body = drawing();
    let row = plan_tables::prepare_capture(h.world(), &mut body, None, Path::new("."), Owner::SignedOut).unwrap();
    let store = h.server.world.chest_at_mut(cell(STORE)).unwrap();
    assert!(store.slots[6].is_none());
    // Keep the original count and full-body digest outside the world.
    fs::write("sample-count", [store.slots[5].as_ref().unwrap().count]).unwrap();
    fs::write("sample-plan", plan::marker(&body)).unwrap();
    store.slots[6] = Some(ItemStack { item: Item::Plan(body), count: 1 });
    h.server.world.plan_tables.record(row);
    h
}

fn check(h: &TestHost, repaired: bool, count: u8) {
    let world = h.world();
    assert_eq!(world.places.places[&TOWN].stage(), Stage::Town);
    assert_stock(world, h.server.tick_counter);
    let store = world.chest_at(cell(STORE)).unwrap();
    let bag = &h.server.players[0].inventory;
    let mut plans = 0;
    let mut stones = 0;
    for stack in bag.slots_iter().flatten().chain(store.slots.iter().flatten()) {
        match &stack.item {
            Item::Plan(_) => plans += 1,
            Item::Block(block::COBBLESTONE) => stones += u32::from(stack.count),
            _ => {}
        }
    }
    assert_eq!((plans, stones), (1, u32::from(count) - u32::from(repaired)));
    let plan = if repaired {
        assert_repairs(world, &AuthorKey::Local(0));
        assert_eq!(cobble(bag), count - 1);
        assert!(matches!(bag.slot(1).unwrap().item, Item::Tool(_)));
        assert!([2, 5, 6].into_iter().all(|i| store.slots[i].is_none()));
        bag.slot(2).unwrap()
    } else {
        assert_eq!([read(world, INSIDE), read(world, OUTSIDE)], [block::AIR; 2]);
        assert_eq!(store.slots[5], Some(ItemStack::new_block(block::COBBLESTONE, count)));
        assert!(matches!(store.slots[2].as_ref().unwrap().item, Item::Tool(_)));
        assert!((0..=2).all(|i| bag.slot(i).is_none()));
        store.slots[6].as_ref().unwrap()
    };
    let Item::Plan(body) = &plan.item else { panic!("the Plan was lost") };
    assert_eq!(plan.count, 1);
    assert!(plan_wash::is_sound(body, plan_wash::blocks()));
    assert_eq!(fs::read("sample-plan").unwrap(), plan::marker(body));
    let key = body.mark.unwrap();
    let row = &world.plan_tables.marks[&key];
    assert_eq!(row.design_hash, plan_wash::design_hash(body));
    assert!(plan_mark::verify_mark(&row.mark(key), &row.design_hash));
    assert_eq!(world.plan_tables.makers[&row.design_hash].drew, Some(plan_tables::Drew::Anonymous));
}

fn take_and_repair(h: &mut TestHost, count: u8) {
    for (slot, source) in [(0, 5), (1, 2), (2, 6)] {
        let stack = h.server.world.chest_at_mut(cell(STORE)).unwrap().slots[source].take();
        h.server.players[0].inventory.set_slot(slot, stack);
    }
    for (at, free) in [(INSIDE, true), (OUTSIDE, false)] {
        assert_eq!(h.place_held(Hand::Main, cell(at), &AuthorKey::Local(0)), Some((block::COBBLESTONE, free)));
    }
    check(h, true, count);
}

fn lift_repairs(h: &mut TestHost, count: u8) {
    h.server.players[0].hotbar_slot = 1;
    assert!(h.break_held(cell(INSIDE)).drops.is_empty());
    assert_eq!(cobble(&h.server.players[0].inventory), count - 1);
    assert!(!h.break_held(cell(OUTSIDE)).drops.is_empty());
    assert_eq!(cobble(&h.server.players[0].inventory), count);
}

fn exercise(step: &str) {
    if let Some(action) = step.strip_prefix("loss-") {
        return crash::exercise(action);
    }
    if step == "prepare" {
        seed().server.try_save().unwrap();
        // Without links the journal may hit the limit copying its backups first.
        fs::hard_link(save::world_dir(FOLDER).join("world.dat"), "link-probe").expect("requires hard links");
        fs::remove_file("link-probe").unwrap();
        return;
    }
    let count = fs::read("sample-count").unwrap()[0];
    assert!(count >= 2);
    let mut h = local();
    check(&h, step == "reopen", count);
    if step == "recover" {
        return;
    }
    if step == "reopen" {
        return lift_repairs(&mut h, count);
    }
    take_and_repair(&mut h, count);
    if step.starts_with("full-") {
        volume::fail_save(&h, step);
        check(&h, true, count);
    } else if let Some(limit) = cap(step) {
        // Observe the actual kernel short write and the next write's errno.
        let mut probe = fs::File::create_new("size-probe").unwrap();
        assert_eq!(probe.write(&vec![0; limit + 1]).unwrap(), limit);
        assert_eq!(probe.write(&[1]).unwrap_err().raw_os_error(), Some(libc::EFBIG));
        assert_eq!(probe.metadata().unwrap().len(), limit as u64);
        drop(probe);
        fs::remove_file("size-probe").unwrap();

        let file = match step {
            "manifest" => PathBuf::from(".save-preparing/manifest"),
            "section" => section(INSIDE),
            "record" => PathBuf::from("world.dat"),
            _ => unreachable!(),
        };
        let path = save::world_dir(FOLDER).join(file);
        let why = std::io::Error::from_raw_os_error(libc::EFBIG);
        assert_eq!(h.server.try_save().unwrap_err(), format!("write {}.tmp: {why}", path.display()));
        check(&h, true, count);
    } else {
        assert_eq!(step, "retry");
        h.server.try_save().unwrap();
    }
}

#[test]
#[ignore = "private worker for the Linux Millrace storage rehearsals"]
fn disposable_storage_child() {
    // A direct or broad --ignored invocation has no work to do.
    let Ok(key) = env::var(KEY) else { return };
    assert!(env::args_os().skip(1).eq(ARGS.map(std::ffi::OsString::from)));
    assert!(key.len() == 32 && key.bytes().all(|b| b.is_ascii_hexdigit()));
    let root = env::current_dir().unwrap();
    assert!(root.ends_with(format!("axenstax-town-pressure-{key}")));
    assert_eq!(env::temp_dir(), root);
    assert_eq!(env::var_os("HOME").as_deref(), Some(root.as_os_str()));
    assert!(env::var_os(crate::data_dir::DATA_DIR_ENV).is_none());
    assert_eq!(fs::metadata(&root).unwrap().permissions().mode() & 0o777, 0o700);
    let worlds = root.join("disposable");
    assert!(fs::symlink_metadata(&worlds).unwrap().is_dir());
    assert!(env::var_os("AXENSTAX_WORLDS_DIR").is_none());
    let step = env::var(STEP).unwrap();
    if matches!(step.as_str(), "prepare" | "loss-seed") {
        assert!(fs::read_dir(&worlds).unwrap().next().is_none());
    } else {
        assert!(fs::symlink_metadata(worlds.join(FOLDER)).unwrap().is_dir());
    }
    save::with_worlds_root(&worlds, || {
        assert_eq!(save::worlds_root(), worlds);
        save::with_signed_in_persona(None, || exercise(&step));
    });
    println!("{DONE} {step}");
}
