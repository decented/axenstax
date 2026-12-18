//! The 2026-12 security review, "fuzz the decoders" — a small deterministic mutation fuzzer over every decoder
//! that reads bytes from another machine or from disk.
//!
//! Each target has a seed corpus of VALID encodings made by the engine's own encoders (or, where building a
//! value is heavy, an all-zero buffer, which most bincode layouts read as an empty value). Inputs are mutated
//! by bit flips, byte overwrites, truncation (every prefix of a short seed), splicing two seeds, inserts and
//! deletes, and by writing huge values (`u32::MAX`, `1 << 40`, ...) where a length or count may live. The call
//! runs under `catch_unwind`, so a panic is reported with the target, seed, iteration and the input in hex.
//! A call that allocates one block past the target's cap, or that does not return for 30 s, fails the run too
//! (see [`Watch`]). No new crates: a seeded xorshift RNG and a counting allocator that is only built for tests.
//!
//! Run: `cargo test --lib decoder_fuzz` (quick, a few seconds); the long hunt is
//! `AXENSTAX_FUZZ_ITERS=200000 AXENSTAX_FUZZ_SEED=1 cargo test --lib decoder_fuzz::long -- --ignored --nocapture`
//! (iterations per target; the seed defaults to a fixed value). Spec 08 §9.8.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Mutex;
use std::time::{Duration, Instant};

// ------------------------------------------------------------------ the counting allocator (tests only)

thread_local! {
    static ARMED: Cell<bool> = const { Cell::new(false) };
    static BIGGEST: Cell<usize> = const { Cell::new(0) };
}

/// Forwards to the system allocator and, on a thread that armed it, remembers the largest single request.
struct Counting;

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note(layout.size());
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        note(layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        note(new_size);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

fn note(size: usize) {
    let _ = ARMED.try_with(|a| {
        if a.get() {
            let _ = BIGGEST.try_with(|b| {
                if size > b.get() {
                    b.set(size)
                }
            });
        }
    });
}

#[global_allocator]
static ALLOC: Counting = Counting;

// ------------------------------------------------------------------ the harness

/// xorshift64*.
struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next() % n as u64) as usize }
    }
}

const BIG32: [u32; 9] = [u32::MAX, 0x7fff_ffff, 0x8000_0000, 0x1000_0000, 0x0100_0000, 0x0001_0001, 65_536, 255, 0];
const BIG64: [u64; 6] = [u64::MAX, 1 << 40, 1 << 32, (1 << 63) - 1, 1 << 24, 0x0001_0000_0000_0001];

fn mutate_once(rng: &mut Rng, corpus: &[Vec<u8>], data: &mut Vec<u8>) {
    match rng.below(9) {
        0 => {
            if !data.is_empty() {
                let i = rng.below(data.len());
                data[i] ^= 1 << rng.below(8);
            }
        }
        1 => {
            if !data.is_empty() {
                let i = rng.below(data.len());
                data[i] = [0x00, 0xff, 0x7f, 0x80, 0x01, rng.next() as u8][rng.below(6)];
            }
        }
        2 => {
            let n = rng.below(data.len() + 1);
            data.truncate(n);
        }
        3 => {
            // Splice: the head of this input and the tail of another seed.
            let other = &corpus[rng.below(corpus.len())];
            let cut = rng.below(data.len() + 1);
            let from = rng.below(other.len() + 1);
            data.truncate(cut);
            data.extend_from_slice(&other[from..]);
        }
        4 | 5 => {
            // Inflate a length or count: a big little-endian or big-endian u32 or u64 anywhere.
            if data.len() >= 4 {
                let i = rng.below(data.len() - 3);
                let v = BIG32[rng.below(BIG32.len())];
                let b = if rng.below(2) == 0 { v.to_le_bytes() } else { v.to_be_bytes() };
                data[i..i + 4].copy_from_slice(&b);
            }
            if data.len() >= 8 && rng.below(2) == 0 {
                let i = rng.below(data.len() - 7);
                let v = BIG64[rng.below(BIG64.len())];
                let b = if rng.below(2) == 0 { v.to_le_bytes() } else { v.to_be_bytes() };
                data[i..i + 8].copy_from_slice(&b);
            }
        }
        6 => {
            let i = rng.below(data.len() + 1);
            for _ in 0..=rng.below(8) {
                data.insert(i, rng.next() as u8);
            }
        }
        7 => {
            if !data.is_empty() {
                let i = rng.below(data.len());
                let n = (1 + rng.below(8)).min(data.len() - i);
                data.drain(i..i + n);
            }
        }
        _ => {
            for _ in 0..=rng.below(16) {
                data.push(rng.next() as u8);
            }
        }
    }
    if data.len() > 200_000 {
        data.truncate(200_000);
    }
}

/// One target: a name, its seeds, the largest single allocation one call may make, and the call.
struct Target {
    name: &'static str,
    corpus: Vec<Vec<u8>>,
    /// How many of the leading seeds are VALID encodings that `run` must accept (`true`).
    valid: usize,
    alloc_cap: usize,
    /// Calls the decoder; `true` when it accepted the input.
    run: Box<dyn Fn(&[u8]) -> bool>,
}

const DEFAULT_CAP: usize = 64 << 20;

fn target(name: &'static str, corpus: Vec<Vec<u8>>, run: impl Fn(&[u8]) -> bool + 'static) -> Target {
    Target { name, corpus, valid: 0, alloc_cap: DEFAULT_CAP, run: Box::new(run) }
}

impl Target {
    /// The first `n` seeds are valid encodings.
    fn valid(mut self, n: usize) -> Self {
        self.valid = n;
        self
    }
    /// Every seed is valid.
    fn all_valid(self) -> Self {
        let n = self.corpus.len();
        self.valid(n)
    }
}

fn hex(b: &[u8]) -> String {
    let b = &b[..b.len().min(4096)];
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// The watchdog: a call that has not returned in [`HANG`] aborts the process after printing its input. Each
/// call registers an entry under a serial number and a scope guard removes it however the call ends, so the
/// watchdog only ever sees live calls; before it aborts it checks that the same serial is still registered.
static CURRENT: Mutex<Vec<(u64, String, Instant, String)>> = Mutex::new(Vec::new());
static SERIAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
const HANG: Duration = Duration::from_secs(30);

struct Registration(u64);

fn register(who: String, input: String) -> Registration {
    let id = SERIAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    CURRENT.lock().unwrap_or_else(|e| e.into_inner()).push((id, who, Instant::now(), input));
    Registration(id)
}

impl Drop for Registration {
    fn drop(&mut self) {
        CURRENT.lock().unwrap_or_else(|e| e.into_inner()).retain(|e| e.0 != self.0);
    }
}

fn start_watchdog() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        std::thread::spawn(|| loop {
            std::thread::sleep(Duration::from_secs(2));
            let late: Vec<(u64, String, String)> = CURRENT
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .filter(|e| e.2.elapsed() > HANG)
                .map(|e| (e.0, e.1.clone(), e.3.clone()))
                .collect();
            for (id, who, input) in late {
                // Recheck: the call may have returned between the snapshot and now.
                let still = CURRENT.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|e| e.0 == id && e.2.elapsed() > HANG);
                if still {
                    eprintln!("FUZZ HANG: {who} has not returned in {HANG:?}; input hex: {input}");
                    std::process::abort();
                }
            }
        });
    });
}

/// Runs `iters` mutated inputs (and every prefix of each short seed) through `t`; returns what failed.
fn fuzz(t: &Target, base_seed: u64, iters: usize) -> Vec<String> {
    start_watchdog();
    let name_hash = t.name.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    let mut rng = Rng::new(base_seed ^ name_hash);
    let mut failures: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut call = |input: &[u8], label: String, failures: &mut Vec<String>| {
        let _registered = register(format!("{} {label}", t.name), hex(input));
        ARMED.with(|a| a.set(true));
        BIGGEST.with(|b| b.set(0));
        let started = Instant::now();
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            let _ = (t.run)(input);
        }));
        let biggest = BIGGEST.with(|b| b.get());
        ARMED.with(|a| a.set(false));
        let took = started.elapsed();
        let problem = match outcome {
            Err(p) => {
                let msg = p
                    .downcast_ref::<&str>()
                    .map(|s| s.to_string())
                    .or_else(|| p.downcast_ref::<String>().cloned())
                    .unwrap_or_else(|| "(non-string panic)".into());
                Some(format!("PANIC {msg}"))
            }
            Ok(()) if biggest > t.alloc_cap => Some(format!("HUGE ALLOCATION {biggest} bytes (cap {})", t.alloc_cap)),
            Ok(()) if took > Duration::from_secs(10) => Some(format!("SLOW {took:?}")),
            Ok(()) => None,
        };
        if let Some(problem) = problem {
            // One line per distinct problem text, so a thousand hits of one panic print once.
            if seen.insert(problem.chars().take(80).collect::<String>()) {
                failures.push(format!("{}: {problem} [{label}] input ({} bytes) hex: {}", t.name, input.len(), hex(input)));
            }
        }
    };
    // The seeds themselves, then every prefix of the short ones.
    for (n, seed) in t.corpus.iter().enumerate() {
        call(seed, format!("seed {n}"), &mut failures);
        if seed.len() <= 600 {
            for cut in 0..seed.len() {
                call(&seed[..cut], format!("seed {n} prefix {cut}"), &mut failures);
            }
        } else {
            for _ in 0..40 {
                let cut = rng.below(seed.len());
                call(&seed[..cut], format!("seed {n} prefix {cut}"), &mut failures);
            }
        }
    }
    for i in 0..iters {
        let mut data = t.corpus[rng.below(t.corpus.len())].clone();
        for _ in 0..=rng.below(3) {
            mutate_once(&mut rng, &t.corpus, &mut data);
        }
        call(&data, format!("base_seed {base_seed} iter {i}"), &mut failures);
    }
    failures
}

fn env_num(key: &str, default: u64) -> u64 {
    std::env::var(key).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

fn run_group(targets: Vec<Target>, iters: usize) {
    let seed = env_num("AXENSTAX_FUZZ_SEED", 0x00A5_E57A);
    let mut all = Vec::new();
    for t in &targets {
        let started = Instant::now();
        let f = fuzz(t, seed, iters);
        eprintln!("fuzz {:<28} {:>7} iters, {:>2} problems, {:?}", t.name, iters, f.len(), started.elapsed());
        all.extend(f);
    }
    assert!(all.is_empty(), "decoder fuzz found:\n{}", all.join("\n"));
}

// ------------------------------------------------------------------ the corpora

fn zeros(lens: &[usize]) -> Vec<Vec<u8>> {
    lens.iter().map(|&n| vec![0u8; n]).collect()
}

fn noise(seed: u64, lens: &[usize]) -> Vec<Vec<u8>> {
    let mut rng = Rng::new(seed);
    lens.iter().map(|&n| (0..n).map(|_| rng.next() as u8).collect()).collect()
}

/// A packet type read through `safe_deserialize`. Seeds: the given valid encodings, then zero and noise
/// buffers. Of the zero buffers, any that the decoder accepts count as valid seeds too (an all-zero buffer is an
/// empty value in most layouts); a type with neither is rejection-only until someone adds an encoder for it.
fn packet<T: serde::de::DeserializeOwned + 'static>(name: &'static str, valid: Vec<Vec<u8>>) -> Target {
    let run = |b: &[u8]| crate::protocol::safe_deserialize::<T>(b).is_ok();
    let mut corpus = valid;
    for z in zeros(&[0, 4, 16, 64, 256]) {
        if run(&z) {
            corpus.push(z);
        }
    }
    let n = corpus.len();
    corpus.extend(zeros(&[0, 4, 16, 64, 256]));
    corpus.extend(noise(7, &[32, 128]));
    target(name, corpus, run).valid(n)
}

fn enc<T: serde::Serialize>(v: &T) -> Vec<u8> {
    bincode::serialize(v).expect("a seed encodes")
}

fn packet_targets() -> Vec<Target> {
    use crate::protocol::*;
    vec![
        packet::<InputPacket>("InputPacket", vec![enc(&InputPacket::default())]),
        packet::<StateUpdatePacket>("StateUpdatePacket", vec![enc(&StateUpdatePacket::default())]),
        packet::<EntityAttackPacket>("EntityAttackPacket", vec![enc(&EntityAttackPacket::default())]),
        packet::<JoinRequestPacket>("JoinRequestPacket", vec![]),
        packet::<JoinAcceptPacket>("JoinAcceptPacket", vec![]),
        packet::<JoinRejectPacket>("JoinRejectPacket", vec![]),
        packet::<ChallengePacket>("ChallengePacket", vec![]),
        packet::<ChatSayPacket>("ChatSayPacket", vec![]),
        packet::<ChatDeliverPacket>("ChatDeliverPacket", vec![]),
        packet::<ChunkDataPacket>("ChunkDataPacket", vec![]),
        packet::<ColumnLocalPacket>("ColumnLocalPacket", vec![]),
        packet::<DeviceInteractPacket>("DeviceInteractPacket", vec![]),
        packet::<EntityInteractPacket>("EntityInteractPacket", vec![]),
        packet::<InteractOutcomePacket>("InteractOutcomePacket", vec![]),
        packet::<KillEventPacket>("KillEventPacket", vec![]),
        packet::<PlayerEventPacket>("PlayerEventPacket", vec![]),
        packet::<InventoryGrantPacket>("InventoryGrantPacket", vec![]),
        packet::<InventorySyncPacket>("InventorySyncPacket", vec![]),
        packet::<ItemActionPacket>("ItemActionPacket", vec![]),
        packet::<ItemActionOutcomePacket>("ItemActionOutcomePacket", vec![]),
        packet::<WindowOpPacket>("WindowOpPacket", vec![]),
        packet::<WindowSlotSetPacket>("WindowSlotSetPacket", vec![]),
        packet::<ContainerOpenedPacket>("ContainerOpenedPacket", vec![]),
        packet::<OperatorSnapshotPacket>("OperatorSnapshotPacket", vec![]),
        {
            let mut corpus = vec![vec![1u8, 0, 0], vec![86u8]];
            corpus.extend(noise(3, &[1, 2, 40]));
            target("deserialize_header", corpus, |b| deserialize_header(b).is_some()).valid(2)
        },
    ]
}

fn chunk_targets() -> Vec<Target> {
    let mut chunk = crate::chunk::Chunk::new();
    chunk.set(1, 2, 3, crate::block::STONE);
    chunk.set_placed(1, 2, 3, true);
    let wire = chunk.wire_bytes();
    let mut with_free = wire.clone();
    with_free.extend_from_slice(&[0xffu8; 512]);
    let mut t = vec![
        target(
            "decompress_chunk",
            vec![crate::protocol::compress_chunk(&wire), crate::protocol::compress_chunk(&vec![0u8; 8704])],
            |b| crate::protocol::decompress_chunk(b).is_ok(),
        )
        .all_valid(),
        target("chunk_record::decode", vec![wire.clone(), wire[..8192].to_vec(), with_free], |b| {
            crate::chunk_record::decode(b).is_some()
        })
        .all_valid(),
        target("Chunk::from_wire_bytes", vec![wire.clone(), wire[..8192].to_vec()], |b| {
            crate::chunk::Chunk::from_wire_bytes(b).is_some()
        })
        .all_valid(),
    ];
    t[0].alloc_cap = 1 << 20;
    t
}

fn plan_file_target() -> Target {
    use super::plan_tables::{commit, lay, root};
    let dir = root("decoder-fuzz");
    let mut w = crate::world::World::new();
    let mut pending = lay(&mut w, 0, 3, crate::block::STONE);
    pending.candidate.data.name = "Fuzz".to_string();
    let plan = commit(&mut w, &mut crate::inventory::Inventory::new(), pending, None, &dir, crate::persona_store::Owner::SignedOut)
        .committed_plan;
    let v1 = crate::plan_file::encode(&plan, &w.plan_tables).expect("v1");
    let v2 = crate::plan_file::encode_named(&plan, &w.plan_tables, "{\"kind\":27425,\"content\":\"x\"}").expect("v2");
    target("plan_file::decode_named", vec![v1, v2], |b| crate::plan_file::decode_named(b).is_ok()).all_valid()
}

/// A world meta with nothing taken from the clock or the OS: the same bytes on every run.
fn fixed_meta() -> crate::save::WorldMeta {
    let mut meta = crate::save::WorldMeta::new("fuzz");
    meta.created_at = "2026-12-01T00:00:00Z".to_string();
    meta.seed = 12_345;
    meta.pop_secret = Some([9u8; 32]);
    meta
}

fn world_targets() -> Vec<Target> {
    use crate::world_archive::tests::minimal_world_save;
    let save = minimal_world_save(7);
    let dat = crate::save_format::encode_world_save(&save).expect("world.dat");
    let meta = fixed_meta();
    let mut world = crate::world::World::new();
    world.set_block(1, 70, 1, crate::block::STONE);
    let archive = crate::world_archive::pack_world(&meta, &save, &world, &[]).expect("archive");
    let empty = crate::world_archive::pack_world(&meta, &save, &crate::world::World::new(), &[]).expect("archive");
    let bundle = crate::profile_bundle::pack(&[crate::profile_bundle::Entry {
        kind: crate::profile_bundle::EntryKind::World,
        name: "w".into(),
        bytes: archive.clone(),
    }]);
    let mut t = vec![
        target("read_world_save (world.dat)", vec![dat], |b| crate::save::read_world_save_reporting(b).is_ok()).all_valid(),
        target("unpack_world (.axeworld)", vec![archive, empty], |b| {
            crate::world_archive::unpack_world(b, &mut crate::world::World::new()).is_ok()
        })
        .all_valid(),
        target("profile_bundle::unpack", vec![bundle], |b| crate::profile_bundle::unpack(b).is_ok()).all_valid(),
    ];
    t[1].alloc_cap = 512 << 20;
    t
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    use std::io::Write as _;
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    e.write_all(bytes).unwrap();
    e.finish().unwrap()
}

/// NBT: a named tag header (type, name length, name).
fn nbt_head(out: &mut Vec<u8>, tag: u8, name: &str) {
    out.push(tag);
    out.extend((name.len() as u16).to_be_bytes());
    out.extend(name.bytes());
}

fn format_targets() -> Vec<Target> {
    let nbt = vec![
        10u8, 0, 1, b'T', 3, 0, 1, b'x', 0, 0, 0, 5, 2, 0, 1, b'y', 0xff, 0xfe, 8, 0, 1, b's', 0, 2, b'h', b'i', 7, 0, 1, b'b', 0, 0,
        0, 3, 1, 2, 3, 9, 0, 1, b'l', 3, 0, 0, 0, 2, 0, 0, 0, 7, 0, 0, 0, 8, 11, 0, 1, b'i', 0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0, 2, 0,
    ];
    // A version-2 Sponge schematic, 2 x 1 x 1: a stone cell and an air cell.
    let schem = {
        let mut b = Vec::new();
        nbt_head(&mut b, 10, "");
        for (name, v) in [("Width", 2i16), ("Height", 1), ("Length", 1)] {
            nbt_head(&mut b, 2, name);
            b.extend(v.to_be_bytes());
        }
        nbt_head(&mut b, 10, "Palette");
        for (state, idx) in [("minecraft:stone", 0i32), ("minecraft:air", 1)] {
            nbt_head(&mut b, 3, state);
            b.extend(idx.to_be_bytes());
        }
        b.push(0);
        nbt_head(&mut b, 7, "BlockData");
        b.extend(2u32.to_be_bytes());
        b.extend([0u8, 1]);
        b.push(0);
        b
    };
    let texture = {
        let mut img = image::RgbaImage::new(64, 64);
        for p in img.pixels_mut() {
            *p = image::Rgba([10, 200, 30, 255]);
        }
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    };
    let replay = crate::replay::encode_replay(&crate::replay::ReplayFile {
        header: crate::replay::ReplayHeader {
            format_version: crate::replay::REPLAY_FORMAT_VERSION,
            source: crate::replay::ReplaySource::SinglePlayer,
            tick_rate: 20,
            world_seed: 1,
            world_name: "fuzz".into(),
            start_world_time: 0,
            duration_ticks: 0,
            keyframe_interval_ticks: 100,
        },
        initial: crate::replay::InitialSnapshot { world_archive_blob: Vec::new(), players: Vec::new(), entities: Vec::new() },
        frames: Vec::new(),
    });
    let wardrobe = crate::wardrobe_store::pack(&crate::override_registry::OverrideSet::default()).expect("wardrobe");
    vec![
        target("nbt::parse", vec![nbt.clone()], |b| crate::nbt::parse(b).is_ok()).all_valid(),
        target("schematic::parse_schem", vec![gzip(&schem)], |b| crate::schematic::parse_schem(b, "x".into()).is_ok())
            .all_valid(),
        target("replay::decode_replay", vec![replay], |b| crate::replay::decode_replay(b).is_ok()).all_valid(),
        target("cosmetics::decode_skin_any", vec![texture.clone()], |b| crate::cosmetics::decode_skin_any(b).is_ok())
            .all_valid(),
        target("image_bounds::decode", vec![texture], |b| crate::image_bounds::decode(b).is_ok()).all_valid(),
        target("wardrobe_store::unpack", vec![wardrobe], |b| crate::wardrobe_store::unpack(b).is_ok()).all_valid(),
    ]
}

/// The secp256k1 generator's x coordinate: a valid x-only public key that needs no signing to make.
const G_HEX: &str = "79be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798";

fn g_key() -> [u8; 32] {
    let mut k = [0u8; 32];
    k.copy_from_slice(&hex::decode(G_HEX).unwrap());
    k
}

fn joiner_save_seed() -> Vec<u8> {
    use crate::window_events::EffectiveWindow;
    let mut window = EffectiveWindow {
        inv: crate::inventory::Inventory::new(),
        armour: [None; 4],
        cursor: None,
        grid: Default::default(),
        offhand: None,
    };
    window.inv.set_slot(7, Some(crate::item::ItemStack::new_block(crate::block::GLASS, 9)));
    crate::joiner_save::JoinerSave::from_parts(&window, 13.0, 17, [2.0, 7.0, -3.0], [8; 16], Some(123))
        .encode()
        .expect("a joiner save")
}

fn manifest_seed() -> Vec<u8> {
    use crate::handover::manifest::{Manifest, Member, MemberKind};
    let k = g_key();
    Manifest {
        source: k,
        receiver: k,
        world: [1; 16],
        lineage: [2; 16],
        transfer: [3; 16],
        generation: 1,
        stream_length: 12,
        stream_hash: [4; 32],
        agreements: vec![],
        members: vec![
            Member { path: "world.dat".into(), kind: MemberKind::WorldData, length: 12, digest: [5; 32], schema: 52 },
            Member { path: "world_meta.json".into(), kind: MemberKind::WorldMeta, length: 12, digest: [6; 32], schema: 1 },
        ],
    }
    .encode()
    .expect("a manifest")
}

fn live_frames() -> Vec<Vec<u8>> {
    use crate::handover::live::wire::Frame;
    [
        Frame::Ack { transfer: [1; 16], through: 5 },
        Frame::Notice { transfer: [1; 16], paused: true },
        Frame::Abort { transfer: [1; 16], aborted: None },
        Frame::Chunk { transfer: [1; 16], offset: 0, bytes: vec![1, 2, 3] },
        Frame::ManifestPart { transfer: [1; 16], total: 3, offset: 0, bytes: vec![1, 2, 3] },
    ]
    .iter()
    .map(|f| f.encode().expect("a frame"))
    .collect()
}

fn wire_targets() -> Vec<Target> {
    let mut stun = vec![0x01u8, 0x01, 0, 12, 0x21, 0x12, 0xa4, 0x42];
    stun.extend([7u8; 12]);
    stun.extend([0x00, 0x20, 0, 8, 0, 1, 0x21, 0x12, 0x5e, 0x12, 0xa4, 0x43]);
    let mut keep = vec![vec![1u8, 2, 0, 4], vec![7u8], {
        let mut j = vec![2u8];
        j.extend(5u32.to_le_bytes());
        j.extend([9u8; 32]);
        j
    }];
    keep.push({
        let mut r = vec![3u8];
        r.extend(5u32.to_le_bytes());
        r.extend([1u8, 2, 3]);
        r
    });
    let keep_valid = keep.len();
    keep.extend(zeros(&[0, 8]));
    let core = crate::handover::certificate::Core {
        context: [1; 32],
        root_runtime: g_key(),
        root_persona: g_key(),
        root_expiry: 9,
        lineage: [4; 16],
        snapshot_world: [5; 16],
        manifest: [6; 32],
        generation: 1,
        epoch: 1,
        predecessor: [7; 32],
        transfer: [8; 16],
        source_runtime: g_key(),
        source_persona: g_key(),
        successor_runtime: g_key(),
        successor_persona: g_key(),
        issued_at: 1,
        not_before: 1,
        expires_at: 2,
        remaining_hops: 1,
    };
    let mut live = live_frames();
    let live_valid = live.len();
    live.extend(noise(5, &[64]));
    let mut joiner = vec![joiner_save_seed()];
    joiner.extend(zeros(&[0, 16, 64]));
    vec![
        // Rejection-only: building a valid pack, quest or action needs a window, a view and an event fence;
        // a seed for each is the first thing to add (Spec 08 §9.8).
        target("pack_wire::decode", zeros(&[0, 16, 64, 200]), |b| crate::pack_wire::PackResult::decode(b).is_ok()),
        target("quest_wire::decode", zeros(&[0, 16, 64, 200]), |b| crate::quest_wire::QuestResult::decode(b).is_ok()),
        target("action_wire::decode", zeros(&[0, 16, 64, 200]), |b| crate::action_wire::ActionPacket::decode(b).is_ok()),
        target("joiner_save::decode", joiner, |b| crate::joiner_save::JoinerSave::decode(b).is_ok()).valid(1),
        target("keep_pipe::decode_to_child", keep, |b| crate::keep_pipe::decode_to_child(b).is_ok()).valid(keep_valid),
        target("stun::parse_binding_response", vec![stun], |b| {
            crate::nat::stun::parse_binding_response(b, &[7u8; 12]).is_ok()
        })
        .all_valid(),
        target("handover certificate::Core", vec![core.encode()], |b| crate::handover::certificate::Core::decode(b).is_ok())
            .all_valid(),
        target("handover manifest::decode", vec![manifest_seed()], |b| crate::handover::manifest::Manifest::decode(b).is_ok())
            .all_valid(),
        target("handover live wire::Frame", live, |b| crate::handover::live::wire::Frame::decode(b).is_ok()).valid(live_valid),
    ]
}

fn text_target(name: &'static str, seeds: &[&str], run: impl Fn(&str) -> bool + 'static) -> Target {
    target(name, seeds.iter().map(|s| s.as_bytes().to_vec()).collect(), move |b| run(&String::from_utf8_lossy(b)))
}

fn file_target(name: &'static str, file: &'static str, seeds: &[&str], run: impl Fn(&std::path::Path) -> bool + 'static) -> Target {
    let dir = super::plan_tables::root(&format!("decoder-fuzz-{file}"));
    let path = dir.join(file);
    target(name, seeds.iter().map(|s| s.as_bytes().to_vec()).collect(), move |b| {
        std::fs::write(&path, b).unwrap();
        run(&path)
    })
}

/// A Nostr event as JSON with fixed fields (deserialising checks the shape, not the signature).
fn fixed_event_json(kind: u16) -> serde_json::Value {
    serde_json::json!({
        "id": "11".repeat(32),
        "pubkey": G_HEX,
        "created_at": 1_700_000_000u64,
        "kind": kind,
        "tags": [],
        "content": "",
        "sig": "22".repeat(64),
    })
}

fn text_targets() -> Vec<Target> {
    let persona = "ab".repeat(32);
    let letters = format!(r#"{{"version":1,"letters":[{{"persona":"{persona}","name":"Ann","issued_at":10,"expires_at":99}}]}}"#);
    let home = format!(r#"{{"version":1,"lines":{{"{persona}":{{"world":"w","created_at":"2026-12-01","seed":5,"unlanded_since":7}}}}}}"#);
    let admin = r#"{"version":2,"install_id":"00112233445566778899aabbccddeeff","records":[]}"#;
    let grants = r#"{"version":3,"records":[]}"#;
    let npub = {
        use nostr::ToBech32 as _;
        nostr::PublicKey::from_hex(G_HEX).unwrap().to_bech32().unwrap()
    };
    let event = fixed_event_json(30420);
    let offer = serde_json::json!({"v":1,"session":"00".repeat(16),"persona":npub,"attestation":event,"bearer":null,
        "protocol":crate::protocol::PROTOCOL_VERSION,"candidates":[],"sent_at":1_700_000_000u64}).to_string();
    let answer = serde_json::json!({"v":1,"session":"00".repeat(16),"persona":npub,"attestation":event,"accepted":true,
        "reason":null,"protocol":crate::protocol::PROTOCOL_VERSION,"candidates":[],"world_name":"w","sent_at":1_700_000_000u64})
    .to_string();
    let projection = serde_json::json!({"v":2,"grantId":"ab".repeat(16),"scopes":[],"issuedAt":10,"expiresAt":20,
        "frontier":{"maxClock":1,"opCount":1,"publishedAt":10,"deviceId":"cd".repeat(16)},"contacts":[]})
    .to_string();
    let envelope = r#"{"v":2,"k":"a","iv":"b","ct":"c","b":4096}"#.to_string();
    let invite = format!(
        "axenstax://invite/2?h={npub}&k={G_HEX}&b={}&x=4102444800&r=wss%3A%2F%2Frelay.example.com",
        "ab".repeat(crate::invite::BEARER_LEN)
    );
    let nostr_event = format!(r#"["EVENT","s",{event}]"#);
    let household = |name: &'static str, file: &'static str, seed: &str, other: &'static str, other_seed: String| {
        let dir = super::plan_tables::root(&format!("decoder-fuzz-{file}"));
        let this = dir.join(file);
        let that = dir.join(other);
        let dir2 = dir.clone();
        target(name, vec![seed.as_bytes().to_vec(), b"{}".to_vec(), Vec::new()], move |b| {
            std::fs::write(&this, b).unwrap();
            std::fs::write(&that, &other_seed).unwrap();
            let mut store = crate::admin::HouseholdStore::open(crate::admin::AdminPaths::in_profile(&dir2, None));
            let h = store.household();
            !h.restricted() && h.install_id().is_some()
        })
        .valid(1)
    };
    let mut t = vec![
        file_target("letters::read (letters.json)", "letters.json", &[&letters, "{}", ""], |p| crate::letters::read(p).is_ok())
            .valid(1),
        file_target("home_lines::read (home_lines.json)", "home_lines.json", &[&home, "{}", ""], |p| {
            crate::home_lines::read(p).is_ok()
        })
        .valid(1),
        household("admin.json", "admin.json", admin, "grants.json", grants.to_string()),
        household("grants.json", "grants.json", grants, "admin.json", admin.to_string()),
    ];
    t.push(
        text_target("rendezvous Offer json", &[&offer, "{}"], |s| serde_json::from_str::<crate::rendezvous::payload::Offer>(s).is_ok())
            .valid(1),
    );
    t.push(
        text_target("rendezvous Answer json", &[&answer, "{}"], |s| {
            serde_json::from_str::<crate::rendezvous::payload::Answer>(s).is_ok()
        })
        .valid(1),
    );
    t.push(
        text_target("nostr_frames::parse_frame", &[&nostr_event, r#"["EOSE","s"]"#, r#"["NOTICE","x"]"#], |s| {
            matches!(crate::nostr_frames::parse_frame(s, "s"), crate::nostr_frames::Frame::Wrap(_) | crate::nostr_frames::Frame::Eose)
        })
        .valid(2),
    );
    t.push(
        text_target("signet contacts projection", &[&projection, "{}"], |s| {
            crate::signet::contacts_wire::projection::parse_projection_body(s).is_some()
        })
        .valid(1),
    );
    t.push(
        text_target("signet vault envelope", &[&envelope, "{}"], |s| {
            crate::signet::contacts_wire::envelope::parse_vault_envelope(s).is_some()
        })
        .valid(1),
    );
    t.push(text_target("invite link", &[&invite, "axenstax://invite/2?h=x"], |s| crate::invite::Invite::parse(s, 1_000).is_ok()).valid(1));
    t.push(
        text_target("connect string", &["wss://play.example.com:7700", "127.0.0.1:7700", "ws://127.0.0.1:7700"], |s| {
            crate::server_identity::connect::parse_connect_string(s).is_ok()
        })
        .valid(1),
    );
    t
}

// ------------------------------------------------------------------ fixed regression cases

/// Fuzz finding: a 23-byte replay whose lz4 header claimed 256 MiB made the decoder reserve it before it
/// noticed the body was empty. Now refused before the allocation.
#[test]
fn regression_replay_lz4_claim_larger_than_its_bytes_can_hold() {
    let input: Vec<u8> = (0..23)
        .map(|i| u8::from_str_radix(&"4158455245504c3101000000000000101f000100000000"[i * 2..i * 2 + 2], 16).unwrap())
        .collect();
    ARMED.with(|a| a.set(true));
    BIGGEST.with(|b| b.set(0));
    assert!(crate::replay::decode_replay(&input).is_err());
    let biggest = BIGGEST.with(|b| b.get());
    ARMED.with(|a| a.set(false));
    assert!(biggest < 1 << 20, "allocated {biggest} bytes for a 23-byte file");
}

// ------------------------------------------------------------------ the tests

fn quick_iters() -> usize {
    env_num("AXENSTAX_FUZZ_QUICK_ITERS", 20_000) as usize
}

fn all_groups() -> Vec<Vec<Target>> {
    vec![packet_targets(), chunk_targets(), vec![plan_file_target()], world_targets(), format_targets(), wire_targets(), text_targets()]
}

/// Targets whose seeds are all rejected: no valid encoding is built for them yet. Anything else without a
/// valid seed (a packet type is the one exception, see [`packet`]) fails the seed test, so a corpus that only
/// ever drives the rejection path cannot pass for coverage. Listed in Spec 08 §9.8.
const REJECTION_ONLY: [&str; 3] = ["pack_wire::decode", "quest_wire::decode", "action_wire::decode"];

/// Every seed marked valid decodes, unmutated; and a target with none is on the rejection-only list.
#[test]
fn fuzz_every_valid_seed_decodes() {
    let mut bad = Vec::new();
    let mut packets_without = Vec::new();
    for t in all_groups().into_iter().flatten() {
        for (i, seed) in t.corpus[..t.valid].iter().enumerate() {
            if !(t.run)(seed) {
                bad.push(format!("{}: valid seed {i} was rejected", t.name));
            }
        }
        if t.valid == 0 {
            if t.name.ends_with("Packet") {
                packets_without.push(t.name);
            } else if !REJECTION_ONLY.contains(&t.name) {
                bad.push(format!("{}: no valid seed and not on the rejection-only list", t.name));
            }
        }
    }
    eprintln!("packet types with no accepted seed (rejection-only): {packets_without:?}");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn fuzz_packets_survive_malformed_input() {
    run_group(packet_targets(), quick_iters());
}

#[test]
fn fuzz_chunk_decoders_survive_malformed_input() {
    run_group(chunk_targets(), quick_iters());
}

#[test]
fn fuzz_plan_file_survives_malformed_input() {
    run_group(vec![plan_file_target()], quick_iters());
}

#[test]
fn fuzz_world_and_archive_survive_malformed_input() {
    run_group(world_targets(), quick_iters() / 5);
}

#[test]
fn fuzz_formats_survive_malformed_input() {
    run_group(format_targets(), quick_iters());
}

#[test]
fn fuzz_wire_codecs_survive_malformed_input() {
    run_group(wire_targets(), quick_iters());
}

#[test]
fn fuzz_text_and_json_readers_survive_malformed_input() {
    run_group(text_targets(), quick_iters() / 3);
}

/// The long hunt: `AXENSTAX_FUZZ_ITERS` iterations per target (default 100,000), every target in turn.
#[test]
#[ignore = "long: AXENSTAX_FUZZ_ITERS=200000 cargo test --lib decoder_fuzz::long -- --ignored --nocapture"]
fn long_fuzz_all_decoders() {
    let iters = env_num("AXENSTAX_FUZZ_ITERS", 100_000) as usize;
    let mut failures = Vec::new();
    for group in all_groups() {
        let seed = env_num("AXENSTAX_FUZZ_SEED", 0x00A5_E57A);
        for t in &group {
            let started = Instant::now();
            let weight = if t.name.contains("world") || t.name.contains("json") || t.name.contains("admin") || t.name.contains("grants") {
                20
            } else if t.name.contains("chunk") || t.name.contains("Chunk") {
                8
            } else {
                1
            };
            let f = fuzz(t, seed, iters / weight);
            eprintln!("long fuzz {:<34} {:>7} iters, {:>2} problems, {:?}", t.name, iters / weight, f.len(), started.elapsed());
            failures.extend(f);
        }
    }
    assert!(failures.is_empty(), "decoder fuzz found:\n{}", failures.join("\n"));
}
