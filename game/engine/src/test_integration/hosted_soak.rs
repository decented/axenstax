//! Offline load on a dedicated authority. See docs/testing/hosted-soak.md.
//! The client fixtures use ordered channels and real world intake. They send
//! movement inputs and acknowledgements but have no renderer or identity.
use super::push_joiner::Joiner;
use crate::chest::ChestData;
use crate::furnace::FurnaceData;
use crate::hosted_server::{HostedServer, RemoteTransport};
use crate::item::{ItemStack, MaterialId};
use crate::remote_client::RequestOutcome;
use crate::world::World;
use crate::{block, save};
use glam::Vec3;
use std::time::{Duration, Instant};

mod measure;
use measure::{Config, MINUTE, Run};

const NAME: &str = "hosted-soak";
const SEED: u32 = 4242;
const SIM: i32 = 8;
const VIEW: u8 = 3;
const Y: i32 = 114;
const WALK_ROWS: i32 = 16;
const MACHINES: std::ops::Range<i32> = 0..16;

fn open() -> HostedServer {
    // As in push_joiner::start_dedicated, zero listener slots means no accept
    // thread or socket. Guest sessions attach via attach_test_remote instead.
    let mut hs = HostedServer::start(
        0,
        NAME.into(),
        SEED,
        0,
        RemoteTransport::WebSocket { port: 0 },
    )
    .expect("open isolated dedicated world");
    hs.server.set_sim_distance(SIM);
    hs.set_chunk_sync(crate::chunk_push::ChunkSync::All);
    assert!(hs.server.simulates_block_machines);
    hs
}

fn town(world: &mut World) {
    // The raised walk keeps the route independent of hills, water and buildings.
    for x in -44..=44 {
        for z in 0..WALK_ROWS {
            world.place_player_block(x, Y, z, block::STONE);
        }
        // A visitor can gain sideways momentum over a long run. Keep the
        // walkway bounded with ordinary block collisions.
        for z in [-1, WALK_ROWS] {
            for y in Y + 1..=Y + 2 {
                world.place_player_block(x, y, z, block::STONE);
            }
        }
    }
    for x in MACHINES {
        world.set_block(x, Y + 1, 13, block::FURNACE);
        world.insert_furnace((x, Y + 1, 13), FurnaceData::default());
        for y in [Y + 1, Y + 3] {
            world.set_block(x, y, 14, block::CHEST);
            world.insert_chest((x, y, 14), ChestData::new());
        }
        world.set_block(x, Y + 2, 14, block::HOPPER);
    }
    restock(world);
}

fn check_activity(world: &World) {
    for x in MACHINES {
        let kiln = world.furnace_at((x, Y + 1, 13)).unwrap();
        assert!(
            kiln.lit && (kiln.smelt_progress > 0 || kiln.output.is_some()),
            "furnace stopped"
        );
        assert!(
            world.chest_at((x, Y + 1, 14)).unwrap().occupied() > 0,
            "hopper stopped"
        );
    }
}

/// The fixture collects outputs and supplies fresh raw materials. Leave
/// furnace timers alone. Even an eight-hour run has a fixed number of stacks.
fn restock(world: &mut World) {
    for x in MACHINES {
        let kiln = world.furnace_at_mut((x, Y + 1, 13)).unwrap();
        kiln.input = Some(ItemStack::new_material(MaterialId::Copper, 32));
        kiln.fuel = Some(ItemStack::new_material(MaterialId::Coal, 32));
        kiln.output = None;
        world.chest_at_mut((x, Y + 3, 14)).unwrap().slots[0] =
            Some(ItemStack::new_block(block::COBBLESTONE, 64));
        world.chest_at_mut((x, Y + 1, 14)).unwrap().slots.fill(None);
    }
}

/// Compare both ends of each hopper and the furnace's work in progress. This
/// also catches a save whose clock survived but whose chunks did not.
fn machines(world: &World) -> Vec<u8> {
    let mut state = Vec::new();
    for x in MACHINES {
        assert_eq!(world.get_block(x, Y + 2, 14), block::HOPPER);
        assert!(matches!(
            world.get_block(x, Y + 1, 13),
            block::FURNACE | block::FURNACE_LIT
        ));
        let kiln = world.furnace_at((x, Y + 1, 13)).unwrap();
        let from = &world.chest_at((x, Y + 3, 14)).unwrap().slots;
        let to = &world.chest_at((x, Y + 1, 14)).unwrap().slots;
        let total: u32 = from
            .iter()
            .chain(to)
            .flatten()
            .map(|s| u32::from(s.count))
            .sum();
        assert_eq!(total, 64, "a hopper must conserve stock");
        bincode::serialize_into(&mut state, &(kiln, from, to)).unwrap();
    }
    state
}

struct Walker {
    client: Joiner,
    lane: usize,
    direction: f32,
    previous: (i32, i32),
}

impl Walker {
    fn enter(hs: &mut HostedServer, lane: usize, tick: impl FnMut(&mut HostedServer)) -> Self {
        let client = Joiner::join_with(hs, VIEW, false, tick);
        let body = &mut hs.server.players[client.slot];
        assert!(body.server_simulated && body.is_in_world() && body.verified_pubkey.is_none());
        // Place a new guest once. Thereafter every step is server physics.
        body.player.pos = Vec3::new(lane as f32 * 4.0 - 18.5, (Y + 1) as f32, 1.5 + lane as f32);
        body.player.velocity = Vec3::ZERO;
        Self {
            previous: client.column(hs),
            client,
            lane,
            direction: if lane.is_multiple_of(2) { 1.0 } else { -1.0 },
        }
    }

    fn drive(&mut self, hs: &HostedServer, traffic: &mut Traffic) {
        let j = &mut self.client;
        let before = j.stream_bytes;
        j.take_in();
        traffic.bytes += (j.stream_bytes - before) as u64;
        let col = j.column(hs);
        traffic.crossings += u64::from(col != self.previous);
        self.previous = col;
        traffic.drops += j.unload_round(col, i32::from(VIEW), true) as u64;
        // The short integration fixtures retain a history for assertions.
        // This driver keeps only current client state.
        j.generated.clear();
        j.changes_seen.clear();
        j.views_seen.clear();
        j.rc.pending_entity_batches.clear();
        j.rc.pending_kills.clear();
        j.rc.pending_chat.clear();
        assert!(
            j.rc.pending_life_events.is_empty() && j.rc.pending_grants.is_empty(),
            "an unexpected life or inventory change needs a client response"
        );
        // The walking guest has no inventory operations. A personal update
        // still needs its exact numbered fence and installed progression.
        for outcome in std::mem::take(&mut j.rc.pending_outcomes) {
            let RequestOutcome::PersonalSync { window_event, actor_respawns } = outcome else {
                panic!("unexpected window outcome on a walking guest: {outcome:?}");
            };
            assert_eq!(actor_respawns, j.rc.applied_actor_respawns());
            assert_eq!(window_event, j.rc.applied_window_event() + 1);
            j.rc.note_window_event(window_event);
        }
        traffic.personal_updates +=
            crate::hosted_server::tests::client_apply_personal_to(&mut j.rc, &mut j.actor);
        assert!(j.loaded.len() <= 256, "unbounded client columns");
        let sp = &hs.server.players[j.slot];
        let pos = sp.player.pos;
        let client = match &j.rc.state {
            crate::remote_client::ConnectionState::Disconnected => "disconnected",
            crate::remote_client::ConnectionState::Connecting => "connecting",
            crate::remote_client::ConnectionState::Connected { .. } => "connected",
            crate::remote_client::ConnectionState::Failed(reason) => reason.as_str(),
        };
        assert!(
            sp.connected && !sp.combat.dead && pos.is_finite(),
            "guest lane {} seat {} stopped at tick {}: connected={} position={pos:?} velocity={:?} health={} hunger={} last damage={:?} client={client}",
            self.lane, j.slot, hs.server.tick_counter, sp.connected, sp.player.velocity,
            sp.combat.health, sp.combat.hunger, sp.combat.last_damage,
        );
        assert!(
            pos.x.abs() < 43.0 && pos.y >= Y as f32 && (0.0..WALK_ROWS as f32).contains(&pos.z),
            "guest lane {} left the walk at tick {}: {pos:?}",
            self.lane, hs.server.tick_counter,
        );
        if pos.x.abs() >= 38.0 {
            self.direction = -pos.x.signum();
        }
        let mut input = j.input();
        input.move_right = self.direction;
        input.sprint = true;
        input.jump = (hs.server.tick_counter + self.lane as u64 * 7).is_multiple_of(67);
        j.rc.send_input(&input).expect("connected guest");
    }
}

#[derive(Default)]
struct Traffic {
    bytes: u64,
    crossings: u64,
    drops: u64,
    personal_updates: usize,
}

fn step(
    hs: &mut HostedServer,
    walkers: &mut [Walker],
    traffic: &mut Traffic,
    run: Option<&mut Run>,
) {
    for walker in walkers {
        walker.drive(hs, traffic);
    }
    let before = hs.server.tick_counter;
    if before > 0 && before.is_multiple_of(400) {
        check_activity(&hs.server.world);
        restock(&mut hs.server.world);
    }
    let at = Instant::now();
    let ((), laps) = crate::tick_laps::timed(|| hs.tick());
    let elapsed = at.elapsed();
    assert_eq!(hs.server.tick_counter, before + 1);
    if let Some(run) = run {
        run.record(hs, elapsed, laps, i32::from(VIEW));
        // As `server_main::run`: the save is written beside the game.
        if run.saving.is_some() {
            settle_save(hs, run);
        }
        if run.save_due() {
            start_save(hs, run);
        }
        run.pace();
    }
}

/// A save the server is writing, and the moment it holds.
struct Saving {
    started: Instant,
    /// How long the game waited for it to start.
    held: Duration,
    clock: crate::sim_clock::SavedClock,
    /// What the machines held, when this save is to be opened again in full.
    machines: Option<Vec<u8>>,
}

fn saving(hs: &HostedServer, run: &Run) -> Saving {
    // Avoid doubling the live world every minute. Check the complete first
    // and hourly generations through the read-only opener, then boot the last.
    let reopen = run.save_count() == 0 || (run.save_count() + 1).is_multiple_of(60);
    Saving {
        started: Instant::now(),
        held: Duration::ZERO,
        clock: hs.server.saved_clock(),
        machines: reopen.then(|| machines(&hs.server.world)),
    }
}

fn start_save(hs: &HostedServer, run: &mut Run) {
    assert!(run.saving.is_none(), "a save took longer than a minute");
    let mut saving = saving(hs, run);
    let at = Instant::now();
    let (started, stages) = crate::save_transaction::rehearsal_timing::frame(|| hs.server.save_in_background());
    saving.held = at.elapsed();
    assert!(started && hs.server.background_save.borrow().is_some(), "written on a thread of its own");
    eprintln!("hosted_soak save_start tick={} held_ms={:.3} stages={stages:?}", run.count(), saving.held.as_secs_f64() * 1000.0);
    run.saving = Some(saving);
}

fn settle_save(hs: &HostedServer, run: &mut Run) {
    let at = Instant::now();
    hs.server.poll_background_save();
    if hs.server.background_save.borrow().is_none() {
        let saving = run.saving.take().expect("one under way");
        check_save(run, saving, at.elapsed());
    }
}

/// The save takes the moment it was started, however long it then took.
fn check_save(run: &mut Run, saving: Saving, settle: Duration) {
    let write = saving.started.elapsed();
    let at = Instant::now();
    let dir = save::world_dir(NAME);
    let bytes = std::fs::metadata(dir.join("world.dat")).unwrap().len();
    let (dat, partial) =
        save::read_world_save_reporting(&std::fs::read(dir.join("world.dat")).unwrap()).unwrap();
    assert!(!partial, "dedicated save decoded only in part");
    assert_eq!(dat.seed, SEED);
    assert_eq!(dat.authority_clock, Some(saving.clock));
    if let Some(expected) = &saving.machines {
        let mut loaded = World::new();
        let (_, chunks) = save::load_world_writing_nothing(NAME, &mut loaded).unwrap();
        assert!(chunks > 0);
        assert_eq!(machines(&loaded), *expected);
    }
    let total = measure::dir_bytes(&dir);
    run.saved(write, saving.held + settle, bytes, total, saving.machines.is_some(), at.elapsed());
}

fn exercise(players: usize) {
    if std::env::var("AXENSTAX_SOAK_TRACE").as_deref() == Ok("1") {
        let _ = env_logger::Builder::from_env(
            env_logger::Env::default().default_filter_or("axenstax_engine::hosted_server=info,axenstax_engine::remote_client=warn"),
        ).is_test(true).try_init();
    }
    let config = Config::read();
    let _worlds =
        save::WorldsRootGuard::new(&format!("hosted-soak-{}-{players}", std::process::id()));
    let _guest = save::signed_in_as(None);
    let mut meta = save::WorldMeta::new(NAME);
    meta.seed = SEED;
    meta.difficulty = "peaceful".into();
    save::save_world_meta(NAME, &meta).unwrap();
    let boot = Instant::now();
    let mut hs = open();
    // Keep lightning off this exposed route throughout the longest run.
    hs.server.write_weather(crate::weather::command_window(
        crate::weather::Sky::Clear,
        29_000,
        0,
    ));
    town(&mut hs.server.world);
    // As `server_main::run`, which saves before its first tick.
    assert!(hs.server.save());
    let mut walkers = Vec::with_capacity(players);
    let mut warm = Traffic::default();
    for lane in 0..players {
        let walker = Walker::enter(&mut hs, lane, |hs| step(hs, &mut walkers, &mut warm, None));
        warm.bytes += walker.client.stream_bytes as u64;
        walkers.push(walker);
    }
    for _ in 0..48 {
        step(&mut hs, &mut walkers, &mut warm, None);
    }
    check_activity(&hs.server.world);
    assert_eq!(hs.remote_connections(), players);
    eprintln!(
        "hosted_soak build={} debug={} seed={SEED} sim={SIM} view={VIEW} sync=all guests={players} boot_warm_s={:.3} warm_ticks={} warm_stream_B={} target={config:?}",
        env!("CARGO_PKG_VERSION"),
        cfg!(debug_assertions),
        boot.elapsed().as_secs_f64(),
        hs.server.tick_counter,
        warm.bytes
    );

    let mut traffic = Traffic::default();
    let mut reconnects = 0;
    let mut next_drop = 50;
    let mut run = Run::start(config, &hs);
    while run.running() {
        if run.count() == next_drop {
            let walker = walkers.remove(reconnects % players);
            let (slot, lane) = (walker.client.slot, walker.lane);
            drop(walker);
            for _ in 0..3 {
                step(&mut hs, &mut walkers, &mut traffic, Some(&mut run));
            }
            assert!(hs.slot_is_free(slot));
            let returned = Walker::enter(&mut hs, lane, |hs| {
                step(hs, &mut walkers, &mut traffic, Some(&mut run));
            });
            assert_eq!(returned.client.slot, slot);
            traffic.bytes += returned.client.stream_bytes as u64;
            walkers.push(returned);
            assert_eq!(hs.remote_connections(), players);
            assert_eq!(hs.server.players.len(), players);
            reconnects += 1;
            next_drop += MINUTE;
        } else {
            step(&mut hs, &mut walkers, &mut traffic, Some(&mut run));
        }
    }
    run.report();
    eprintln!(
        "hosted_soak reconnects={reconnects} column_crossings={} client_unloads={} received_stream_B={} personal_updates_applied={}",
        traffic.crossings, traffic.drops, traffic.bytes, traffic.personal_updates
    );
    // Take the final recovery point outside the measured interval.
    let last = saving(&hs, &run);
    hs.server.try_save().expect("the server's last save");
    check_save(&mut run, last, Duration::ZERO);
    let clock = hs.server.saved_clock();
    let expected = machines(&hs.server.world);
    drop((walkers, hs));
    let at = Instant::now();
    let mut restored = open();
    assert_eq!(restored.server.saved_clock(), clock);
    assert_eq!(machines(&restored.server.world), expected);
    restored.tick();
    assert_eq!(restored.server.tick_counter, clock.tick_counter + 1);
    eprintln!(
        "hosted_soak cold_reopen_and_tick_ms={:.3} process_peak_RSS_KiB={}",
        at.elapsed().as_secs_f64() * 1000.0,
        measure::peak_rss()
    );
    assert!(
        reconnects > 0 && traffic.crossings > 0 && traffic.bytes > 0 && run.save_count() >= 2,
        "too little workload for a result"
    );
}

#[test]
fn the_raised_walk_keeps_a_sprinting_guest_inside_both_edges() {
    let mut world = World::new();
    town(&mut world);
    let registry = block::BlockRegistry::new();
    for (z, forward) in [(0.5, 1.0), (WALK_ROWS as f32 - 0.5, -1.0)] {
        let spawn = Vec3::new(-32.0, (Y + 1) as f32, z);
        let mut player = crate::physics::Player::new(spawn);
        let camera = crate::camera::Camera::new(player.eye_pos(), 1.0);
        for tick in 0..80 {
            let input = crate::player_intent::PlayerIntent {
                move_forward: forward,
                sprint: true,
                jump_pressed: tick % 12 == 2,
                ..Default::default()
            };
            player.tick(&input, &camera, &world, &registry, crate::play_mode::PlayMode::Survival);
            assert!((0.0..WALK_ROWS as f32).contains(&player.pos.z), "escaped the walk at {:?}", player.pos);
            assert!(player.pos.y >= Y as f32, "fell below the walk at {:?}", player.pos);
        }
        assert!((player.pos.z - z).abs() > 0.1, "the input must move the player toward the edge");
    }
}

#[test]
#[ignore = "offline hosted load, run separately with --test-threads=1"]
fn hosted_soak_five_guests() {
    exercise(5);
}

#[test]
#[ignore = "offline hosted load, run separately with --test-threads=1"]
fn hosted_soak_ten_guests() {
    exercise(10);
}
