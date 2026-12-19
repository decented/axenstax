//! The Look picture set (ignored: needs a GPU adapter holding the atlas).
//!
//! Six fixed views on two worlds, each shot at the Potato and High presets, so
//! every change to the look is judged on the same frames before and after:
//!
//! - World A, the Millrace Crossing start (seed 5, v4): `start` (the first
//!   camera), `river` (across water from a bank), `forest` (a forest edge from
//!   open grass).
//! - World B, seed 42 (v4): `cave` (a natural cave lit by two torches),
//!   `village` (the nearest village at dusk), `station` (the Railway Station
//!   Plan built on levelled ground near the start), then `track-yard` and
//!   `track-yard-close` (every track shape on a levelled 24 x 24 patch, built
//!   after the other views are shot so they never show it).
//!
//! Every location is found by a deterministic search of the generated world, so
//! the same build always shoots the same places. Mobs and the guide are off so
//! nothing walks through a frame. The view shot draws at the full size whatever
//! the render scale, so the review tools take every other pixel of a Potato shot
//! and scale it back up, as its render scale of 0.5 would draw it.
//!
//! Run: LOOK_SHOTS_OUT=<dir> cargo test --lib -- --ignored --test-threads=1 --nocapture game_harness_look_shots
//! Optional: LOOK_PRESETS=potato,high (default both), LOOK_SIZE=1280x720, and on top
//! of every preset LOOK_MIPMAPS=0|1 and LOOK_CONTACT=0|1 (experiments).
//! LOOK_VIEWS=track-yard,track-yard-close shoots only the named views (world A is
//! skipped when none of its views is named).
//!
//! On world B the run then shoots the galleries at High only (`look_gallery.rs`):
//! `gallery` (every block, `gallery-1..N`), `crops`, `mobs` and `items` (the item
//! sheet, `items.png`); LOOK_VIEWS takes those names too, e.g. LOOK_VIEWS=gallery,items.
use super::torch_diag::{place, pose_eye, set_time, settle};
use super::*;
use crate::biome::Generator;
use crate::block;
use crate::graphics_settings::{GraphicsPreset, GraphicsSettings};
use crate::spawn_pref::SpawnPref;
use glam::Vec3;

const NOON: u32 = 12000;
const MORNING: u32 = 9000;
const AFTERNOON: u32 = 14500;
const DUSK: u32 = 17400;

#[derive(Clone, Copy)]
struct View {
    name: &'static str,
    eye: Vec3,
    target: Vec3,
    time: u32,
}

/// Yaw and pitch that look from `eye` at `target` (`camera::forward_from`).
fn aim(eye: Vec3, target: Vec3) -> (f32, f32) {
    let d = (target - eye).normalize();
    ((-d.x).atan2(-d.z), d.y.clamp(-1.0, 1.0).asin())
}

fn size() -> (u32, u32) {
    let s = std::env::var("LOOK_SIZE").unwrap_or_else(|_| "1280x720".into());
    let (w, h) = s.split_once('x').expect("LOOK_SIZE is <w>x<h>");
    (w.parse().unwrap(), h.parse().unwrap())
}

fn presets() -> Vec<GraphicsPreset> {
    let s = std::env::var("LOOK_PRESETS").unwrap_or_else(|_| "potato,high".into());
    s.split(',')
        .map(|p| match p.trim() {
            "potato" => GraphicsPreset::Potato,
            "low" => GraphicsPreset::Low,
            "medium" => GraphicsPreset::Medium,
            "high" => GraphicsPreset::High,
            "ultra" => GraphicsPreset::Ultra,
            other => panic!("unknown preset {other}"),
        })
        .collect()
}

/// Create the world as the lobby's Create does, then enter it through the real
/// load. `millrace` takes the Millrace Crossing start; otherwise seed 42.
fn boot(name: &str, millrace: bool, w: u32, h: u32) -> HeadlessGame {
    let mut meta = crate::save::WorldMeta::new(name);
    meta.pace = 2;
    let pref = if millrace {
        meta.world_type = crate::millrace::OPTION.into();
        crate::millrace::configure_new(&mut meta, SpawnPref::Default)
    } else {
        meta.seed = 42;
        meta.worldgen_version = Generator::V4.version();
        SpawnPref::Default
    };
    meta.mobs_enabled = false;
    meta.satoshi_enabled = false;
    let folder = crate::save::lobby::create(&meta).expect("the world is created");
    let state = pollster::block_on(crate::GameState::new_headless_routed(
        w,
        h,
        crate::local_routing::LocalRouting::Standalone,
    ));
    let mut hg = HeadlessGame { state };
    hg.state.graphics.controls_card_seen = true;
    hg.state.pending_menu_action =
        Some((crate::menu::MenuAction::LoadWorld(folder, pref), web_time::Instant::now()));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(240);
    while !matches!(hg.state.mode, crate::GameMode::Playing) {
        hg.state.harness_frame();
        assert!(std::time::Instant::now() < deadline, "{name} never reached Playing");
    }
    hg.state.set_play_mode(crate::play_mode::PlayMode::Creative);
    hg.state.players[0].player.flying = true;
    for i in 0..9 {
        hg.state.players[0].inventory.set_slot(i, None);
    }
    hg.state.players[0].offhand = None;
    hg.state.write_weather(crate::weather::Weather { clear_until: u64::MAX, ..Default::default() });
    hg
}

/// Apply a preset as the settings panel would (without writing settings.json).
fn use_preset(hg: &mut HeadlessGame, preset: GraphicsPreset) {
    let mut g = GraphicsSettings::from_preset(preset);
    g.controls_card_seen = true;
    g.show_debug_hud = false;
    // Experiments on top of the preset: LOOK_MIPMAPS / LOOK_CONTACT = 0 or 1.
    let flag = |k: &str| std::env::var(k).ok().map(|v| v == "1");
    if let Some(on) = flag("LOOK_MIPMAPS") {
        g.mipmaps = on;
    }
    if let Some(on) = flag("LOOK_CONTACT") {
        g.contact_shading = on;
    }
    hg.state.graphics = g;
    hg.state.sync_graphics_to_engine();
}

/// Frames until the streamer stops adding meshes round the posed eye.
fn stream_in(hg: &mut HeadlessGame) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
    let mut last = usize::MAX;
    let mut still = 0;
    while still < 4 {
        hg.frames(20);
        let n = hg.state.renderer.chunk_meshes.len();
        if n == last && hg.state.dirty_mesh_chunks.is_empty() {
            still += 1;
        } else {
            still = 0;
        }
        last = n;
        assert!(std::time::Instant::now() < deadline, "streaming never settled");
    }
}

fn go(hg: &mut HeadlessGame, eye: Vec3, target: Vec3) {
    let (yaw, pitch) = aim(eye, target);
    pose_eye(hg, eye.to_array(), yaw, pitch);
}

fn shoot(hg: &mut HeadlessGame, dir: &str, tag: &str, v: &View) {
    set_time(hg, v.time);
    go(hg, v.eye, v.target);
    stream_in(hg);
    set_time(hg, v.time);
    go(hg, v.eye, v.target);
    settle(hg);
    let path = format!("{dir}/{}-{tag}.png", v.name);
    // No first-person hand: the frame is about the world.
    hg.state.renderer.upload_viewmodel_vertices(0, &[]);
    hg.state.renderer.upload_viewmodel_skin_vertices(0, &[]);
    for _ in 0..2 {
        hg.state.renderer.render_view_to_png(&path, 0, |_, _| {});
    }
    eprintln!("LOOKSHOT {path} eye={:?} target={:?} time={}", v.eye, v.target, v.time);
}

fn tag(p: GraphicsPreset) -> &'static str {
    match p {
        GraphicsPreset::Potato => "potato",
        GraphicsPreset::Low => "low",
        GraphicsPreset::Medium => "medium",
        GraphicsPreset::High | GraphicsPreset::Custom => "high",
        GraphicsPreset::Ultra => "ultra",
    }
}

/// The top solid or water cell of a column (plants and air skipped).
fn surface(hg: &HeadlessGame, x: i32, z: i32) -> i32 {
    let mut y = 200;
    while y > 0 {
        let b = hg.state.world.get_block(x, y, z);
        if b == block::WATER || (b != block::AIR && hg.state.registry.is_solid(b)) {
            return y;
        }
        y -= 1;
    }
    // Not loaded (or a void): never a match for any search below.
    -1
}

fn treed(hg: &HeadlessGame, x: i32, z: i32) -> bool {
    let top = surface(hg, x, z);
    if top < 0 {
        return false;
    }
    let b = hg.state.world.get_block(x, top, z);
    block::is_any_leaves(b) || block::is_any_log_block(b)
}

/// Open grass at sea level or above with a dense wood 14 to 22 blocks off in
/// one of eight directions, searched outward from `from` in a fixed order.
fn find_forest_edge(hg: &HeadlessGame, from: Vec3) -> (Vec3, Vec3) {
    let (fx, fz) = (from.x as i32, from.z as i32);
    let dirs = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];
    for r in (8..=96).step_by(4) {
        for &(sx, sz) in &dirs {
            let (x, z) = (fx + sx * r, fz + sz * r);
            if hg.state.world.get_block(x, surface(hg, x, z), z) != block::GRASS {
                continue;
            }
            let clear = (-6..=6).all(|dx| (-6..=6).all(|dz| !treed(hg, x + dx, z + dz)));
            if !clear {
                continue;
            }
            for &(dx, dz) in &dirs {
                let (tx, tz) = (x + dx * 18, z + dz * 18);
                let dense = (-4..=4)
                    .flat_map(|a| (-4..=4).map(move |b| (a, b)))
                    .filter(|&(a, b)| treed(hg, tx + a * 2, tz + b * 2))
                    .count();
                if dense >= 30 {
                    let gy = surface(hg, x, z) as f32;
                    let eye = Vec3::new(x as f32 + 0.5, gy + 2.6, z as f32 + 0.5);
                    let target = Vec3::new(tx as f32 + 0.5, surface(hg, tx, tz) as f32 + 3.0, tz as f32 + 0.5);
                    return (eye, target);
                }
            }
        }
    }
    panic!("no forest edge within 96 blocks");
}

/// A grass or sand bank looking across water at land on the far side, found by
/// a full grid scan 24 to 140 blocks from `from`. A river 4 to 14 wide scores
/// best, then a lake shore, then any shore; ties go to the nearest.
fn find_river(hg: &HeadlessGame, from: Vec3) -> (Vec3, Vec3) {
    let (fx, fz) = (from.x as i32, from.z as i32);
    let dirs = [(1, 0), (0, 1), (-1, 0), (0, -1)];
    let is_water = |x: i32, z: i32| hg.state.world.get_block(x, surface(hg, x, z), z) == block::WATER;
    let mut best: Option<(i32, i32, (Vec3, Vec3))> = None;
    for dx0 in (-140i32..=140).step_by(2) {
        for dz0 in (-140i32..=140).step_by(2) {
            let r = dx0.abs().max(dz0.abs());
            if r < 24 {
                continue;
            }
            let (x, z) = (fx + dx0, fz + dz0);
            let gy = surface(hg, x, z);
            if gy < 0 {
                continue;
            }
            let ground = hg.state.world.get_block(x, gy, z);
            if ground != block::GRASS && ground != block::SAND {
                continue;
            }
            for &(dx, dz) in &dirs {
                if !is_water(x + dx, z + dz) {
                    continue;
                }
                let width = (1..64).take_while(|&k| is_water(x + dx * k, z + dz * k)).count() as i32;
                let far = 1 + width;
                let (tx, tz) = (x + dx * far, z + dz * far);
                let land = surface(hg, tx, tz) >= 0 && !is_water(tx, tz);
                let score = match (land, width) {
                    (true, 4..=14) => 300 - (width - 9).abs(),
                    (true, 15..=40) => 200 - width,
                    (_, 3..) => 100,
                    _ => continue,
                };
                // Stand high over the bank, in open air all the way out over the water.
                let eye = Vec3::new(x as f32 + 0.5 - dx as f32, gy as f32 + 9.0, z as f32 + 0.5 - dz as f32);
                let clear = (0..=8).all(|k| {
                    let p = eye + Vec3::new(dx as f32, -0.5, dz as f32) * k as f32;
                    hg.state.world.get_block(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32) == block::AIR
                });
                if !clear {
                    continue;
                }
                if best.is_none_or(|(s, d, _)| score > s || (score == s && r < d)) {
                    // Look along the bank a little, not square across.
                    let along = Vec3::new(dz as f32, 0.0, -(dx as f32)) * 10.0;
                    let reach = far.min(24) as f32 + 3.0;
                    let target = Vec3::new(x as f32 + 0.5 + dx as f32 * reach, gy as f32, z as f32 + 0.5 + dz as f32 * reach) + along;
                    best = Some((score, r, (eye, target)));
                }
            }
        }
    }
    let (score, r, view) = best.expect("no water within 140 blocks");
    eprintln!("LOOKSCOUT river score {score} at {r} blocks: {view:?}");
    view
}

/// The roomiest dark air pocket under the surface near `from`: (floor cell, the
/// open direction).
fn find_cave(hg: &HeadlessGame, from: Vec3) -> ((i32, i32, i32), (i32, i32)) {
    let (fx, fz) = (from.x as i32, from.z as i32);
    let w = &hg.state.world;
    let open = |x: i32, y: i32, z: i32| w.get_block(x, y, z) == block::AIR && w.sky_light_at(x, y, z) == 0;
    let mut best: Option<(usize, (i32, i32, i32), (i32, i32))> = None;
    for dx in (-48..=48).step_by(3) {
        for dz in (-48..=48).step_by(3) {
            let (x, z) = (fx + dx, fz + dz);
            let top = surface(hg, x, z);
            for y in (8..top - 8).rev() {
                if !(open(x, y, z) && open(x, y + 1, z) && hg.state.registry.is_solid(w.get_block(x, y - 1, z))) {
                    continue;
                }
                let room = (-4..=4)
                    .flat_map(|a| (0..3).flat_map(move |b| (-4..=4).map(move |c| (a, b, c))))
                    .filter(|&(a, b, c)| open(x + a, y + b, z + c))
                    .count();
                let run = |sx: i32, sz: i32| (1..12).take_while(|&k| open(x + sx * k, y + 1, z + sz * k)).count();
                let d = [(1, 0), (-1, 0), (0, 1), (0, -1)].into_iter().max_by_key(|&(a, b)| run(a, b)).unwrap();
                let score = room + 4 * run(d.0, d.1);
                if best.is_none_or(|(s, _, _)| score > s) {
                    best = Some((score, (x, y, z), d));
                }
            }
        }
    }
    let (score, cell, d) = best.expect("no cave under the start");
    eprintln!("LOOKSCOUT cave at {cell:?} facing {d:?} score {score}");
    (cell, d)
}

/// Light the cave with two torches on its floor, ahead and to each side.
fn light_cave(hg: &mut HeadlessGame, cell: (i32, i32, i32), d: (i32, i32)) -> (Vec3, Vec3) {
    let (x, y, z) = cell;
    let side = (d.1, -d.0);
    for (k, s) in [(3, 1), (6, -1)] {
        let (mut tx, mut tz) = (x + d.0 * k + side.0 * s, z + d.1 * k + side.1 * s);
        // Pull back to the centre line when the side cell is not open floor.
        let w = &hg.state.world;
        if w.get_block(tx, y, tz) != block::AIR || !hg.state.registry.is_solid(w.get_block(tx, y - 1, tz)) {
            tx = x + d.0 * k;
            tz = z + d.1 * k;
        }
        if hg.state.world.get_block(tx, y, tz) == block::AIR {
            place(hg, tx, y, tz, block::TORCH);
        }
    }
    let eye = Vec3::new(x as f32 + 0.5 - d.0 as f32, y as f32 + 1.6, z as f32 + 0.5 - d.1 as f32);
    let target = Vec3::new(x as f32 + 0.5 + d.0 as f32 * 8.0, y as f32 + 0.8, z as f32 + 0.5 + d.1 as f32 * 8.0);
    (eye, target)
}

/// A levelled footprint: x and z from (inclusive) to (exclusive).
type Rect = (i32, i32, i32, i32);

/// The Railway Station Plan built (as Creative builds it) on ground levelled at
/// the most even 12 x 26 patch of dry land near `from`. Returns the approach view,
/// the platform view and the levelled footprint.
fn build_station(hg: &mut HeadlessGame, from: Vec3) -> (View, View, Rect) {
    let (fx, fz) = (from.x as i32, from.z as i32);
    let mut best: Option<(i32, (i32, i32, i32))> = None;
    for dx in (-40..=40).step_by(4) {
        for dz in (-40..=40).step_by(4) {
            let (x0, z0) = (fx + dx, fz + dz);
            let mut hs = Vec::new();
            let mut wet = false;
            for x in x0 - 2..x0 + 10 {
                for z in z0 - 2..z0 + 24 {
                    let y = surface(hg, x, z);
                    let b = hg.state.world.get_block(x, y, z);
                    wet |= b == block::WATER || block::is_any_leaves(b) || block::is_any_log_block(b);
                    hs.push(y);
                }
            }
            if wet {
                continue;
            }
            let (lo, hi) = (*hs.iter().min().unwrap(), *hs.iter().max().unwrap());
            let mut sorted = hs.clone();
            sorted.sort_unstable();
            let mid = sorted[sorted.len() / 2];
            if best.is_none_or(|(s, _)| hi - lo < s) {
                best = Some((hi - lo, (x0, mid, z0)));
            }
        }
    }
    let (spread, anchor) = best.expect("no dry patch for the station");
    eprintln!("LOOKSCOUT station anchor {anchor:?} spread {spread}");
    let (ax, ay, az) = anchor;
    let mut changes = Vec::new();
    {
        let w = &mut hg.state.world;
        for x in ax - 3..ax + 11 {
            for z in az - 3..az + 25 {
                for y in ay - 3..=ay + 14 {
                    let want = if y < ay {
                        block::DIRT
                    } else if y == ay {
                        block::GRASS
                    } else {
                        block::AIR
                    };
                    let prev = w.get_block(x, y, z);
                    if prev != want {
                        w.set_block(x, y, z, want);
                        changes.push(((x, y, z), prev, want));
                    }
                }
            }
        }
    }
    let plan = crate::station_plan::railway_station_plan();
    let mut inv = crate::inventory::Inventory::new();
    let anchor = (ax, ay, az);
    crate::plan::start_build(&mut hg.state.world, &hg.state.registry, "creative", plan, 0, anchor, &mut inv, &[(100, 100, 100)])
        .expect("the station fits");
    let mut n = 0;
    while !crate::plan::build_is_complete(&hg.state.world, anchor) {
        for (x, y, z, id) in crate::plan::tick_build(&mut hg.state.world, anchor) {
            changes.push(((x, y, z), block::AIR, id));
        }
        n += 1;
        assert!(n < 100_000, "the station never finished");
    }
    crate::lighting::relight_stamped(&mut hg.state.world, &hg.state.registry, &changes);
    let cs = crate::chunk::CHUNK_SIZE as i32;
    for x in (ax - 3..ax + 11 + cs).step_by(cs as usize) {
        for z in (az - 3..az + 25 + cs).step_by(cs as usize) {
            for y in (ay - 3..ay + 15 + cs).step_by(cs as usize) {
                hg.state.rebuild_chunks_for_lighting(x, y, z);
            }
        }
    }
    let at = |x: f32, y: f32, z: f32| Vec3::new(ax as f32 + x, ay as f32 + y, az as f32 + z);
    // The views of `station_plan_shot`, moved from its anchor (0, 60, 0) to this one.
    let approach = View { name: "station", eye: at(1.5, 5.0, 32.0), target: at(1.5, 3.0, 1.0), time: AFTERNOON };
    let platform = View { name: "station-platform", eye: at(15.0, 10.0, 27.0), target: at(3.0, 3.0, 8.0), time: AFTERNOON };
    (approach, platform, (ax - 3, ax + 11, az - 3, az + 25))
}

/// Set every `(cell, block)`, then relight the changes and remesh round them, as
/// the station does.
fn lay(hg: &mut HeadlessGame, cells: &[((i32, i32, i32), block::BlockId)]) {
    let mut changes = Vec::new();
    for &((x, y, z), want) in cells {
        let prev = hg.state.world.get_block(x, y, z);
        if prev != want {
            hg.state.world.set_block(x, y, z, want);
            changes.push(((x, y, z), prev, want));
        }
    }
    crate::lighting::relight_stamped(&mut hg.state.world, &hg.state.registry, &changes);
    let cs = crate::chunk::CHUNK_SIZE as i32;
    let chunks: std::collections::BTreeSet<(i32, i32, i32)> =
        changes.iter().map(|&((x, y, z), _, _)| (x.div_euclid(cs), y.div_euclid(cs), z.div_euclid(cs))).collect();
    for (cx, cy, cz) in chunks {
        hg.state.rebuild_chunks_for_lighting(cx * cs, cy * cs, cz * cs);
    }
}

/// The track yard: the most even dry 24 x 24 patch within 64 blocks of `from`
/// and clear of `avoid` (the station, with room to spare), levelled to grass
/// with a gravel strip, and laid with every track shape: a straight run (its
/// ends are line ends), a loop of four bends (a 3 x 3 ring), a T, a crossroads,
/// and a line that climbs a one-block ramp onto raised blocks and runs on.
/// Returns the high view and the close view along the crossroads' line.
fn build_track_yard(hg: &mut HeadlessGame, from: Vec3, avoid: Rect) -> (View, View) {
    const SIDE: i32 = 24;
    const REACH: i32 = 64;
    let (fx, fz) = (from.x as i32, from.z as i32);
    // One height read per column, then every candidate reads the map.
    let span = 2 * REACH + SIDE + 4;
    let (mx, mz) = (fx - REACH - 2, fz - REACH - 2);
    let mut map = vec![(-1i32, false); (span * span) as usize];
    for i in 0..span {
        for k in 0..span {
            let (x, z) = (mx + i, mz + k);
            let y = surface(hg, x, z);
            let b = hg.state.world.get_block(x, y.max(0), z);
            let wet = y < 0 || b == block::WATER || block::is_any_leaves(b) || block::is_any_log_block(b);
            map[(i * span + k) as usize] = (y, wet);
        }
    }
    let margin = 10;
    let mut best: Option<(i32, i32, (i32, i32, i32))> = None;
    for dx in (-REACH..=REACH).step_by(4) {
        for dz in (-REACH..=REACH).step_by(4) {
            let (x0, z0) = (fx + dx, fz + dz);
            let clear = x0 + SIDE + margin <= avoid.0 || x0 - margin >= avoid.1 || z0 + SIDE + margin <= avoid.2 || z0 - margin >= avoid.3;
            if !clear {
                continue;
            }
            let mut hs = Vec::with_capacity((SIDE * SIDE) as usize);
            let mut wet = false;
            for x in x0..x0 + SIDE {
                for z in z0..z0 + SIDE {
                    let (y, w) = map[((x - mx) * span + (z - mz)) as usize];
                    wet |= w;
                    hs.push(y);
                }
            }
            if wet {
                continue;
            }
            hs.sort_unstable();
            let spread = hs[hs.len() - 1] - hs[0];
            let r = dx.abs().max(dz.abs());
            if best.is_none_or(|(s, d, _)| spread < s || (spread == s && r < d)) {
                best = Some((spread, r, (x0, hs[hs.len() / 2], z0)));
            }
        }
    }
    let (spread, _, (ax, ay, az)) = best.expect("no dry patch for the track yard");
    eprintln!("LOOKSCOUT track yard anchor {:?} spread {spread}", (ax, ay, az));
    // Level: dirt under grass at `ay`, air above; a gravel strip under the run.
    let mut cells = Vec::new();
    for x in ax - 2..ax + SIDE + 2 {
        for z in az - 2..az + SIDE + 2 {
            for y in ay - 3..=ay + 16 {
                let (lx, lz) = (x - ax, z - az);
                let want = if y < ay {
                    block::DIRT
                } else if y == ay {
                    if (2..=4).contains(&lz) && (1..=22).contains(&lx) { block::GRAVEL } else { block::GRASS }
                } else {
                    block::AIR
                };
                cells.push(((x, y, z), want));
            }
        }
    }
    let t = ay + 1;
    let mut track = |lx: i32, y: i32, lz: i32| cells.push(((ax + lx, y, az + lz), crate::rail::TRACK));
    // A straight run along x on the gravel; both ends are line ends.
    for lx in 2..=21 {
        track(lx, t, 3);
    }
    // A loop of four bends (a 3 x 3 ring: bends at the corners).
    for (lx, lz) in [(3, 8), (4, 8), (5, 8), (3, 9), (5, 9), (3, 10), (4, 10), (5, 10)] {
        track(lx, t, lz);
    }
    // A T: a line along x at z 14, its branch running north from x 12.
    for lx in 9..=15 {
        track(lx, t, 14);
    }
    for lz in 11..=13 {
        track(12, t, lz);
    }
    // A crossroads at (18, 10): a N-S line (z 6 to 16) and a W-E line (x 15 to 21).
    for lz in 6..=16 {
        track(18, t, lz);
    }
    for lx in 15..=21 {
        track(lx, t, 10);
    }
    // A line that ends at x 16 and climbs west up a one-block ramp at x 8 onto
    // raised cobblestone (x 2 to 7), where it runs on to its other end.
    for lx in 8..=16 {
        track(lx, t, 17);
    }
    for lx in 2..=7 {
        cells.push(((ax + lx, t, az + 17), block::COBBLESTONE));
        cells.push(((ax + lx, t + 1, az + 17), crate::rail::TRACK));
    }
    lay(hg, &cells);
    let at = |x: f32, y: f32, z: f32| Vec3::new(ax as f32 + x, t as f32 + y, az as f32 + z);
    // From the south-east, so the ramp climbs away from the camera.
    let target = at(10.5, 0.0, 10.0);
    let high = View { name: "track-yard", eye: target + Vec3::new(8.5, 12.0, 8.5), target, time: MORNING };
    let close = View { name: "track-yard-close", eye: at(18.5, 2.5, 19.0), target: at(18.5, 0.0, 9.5), time: MORNING };
    (high, close)
}

/// World A: the Millrace start, a river, a forest edge.
fn world_a(hg: &mut HeadlessGame) -> Vec<View> {
    let p = &hg.state.players[0];
    let eye = p.player.eye_pos();
    let f = p.camera.forward();
    let start = View { name: "start", eye, target: eye + f * 20.0, time: MORNING };
    // Scout with the High preset's streaming radius loaded round the start.
    let (re, rt) = find_river(hg, eye);
    let (fe, ft) = find_forest_edge(hg, eye);
    vec![
        start,
        View { name: "river", eye: re, target: rt, time: NOON },
        View { name: "forest", eye: fe, target: ft, time: 10500 },
    ]
}

/// World B: a cave by torchlight, the village at dusk, the station. Also returns
/// the station's footprint, which the track yard keeps clear of.
fn world_b(hg: &mut HeadlessGame) -> (Vec<View>, Rect) {
    let spawn = hg.state.players[0].player.pos;
    let seed = hg.state.biome_gen.seed;
    let village = crate::spawn_pref::nearest_village_anchor(seed, &hg.state.biome_gen, spawn, 6)
        .expect("a village near the seed-42 start");
    eprintln!("LOOKSCOUT village anchor {village:?}");
    // Load the village before reading its ground.
    go(hg, village + Vec3::new(0.0, 30.0, 0.0), village);
    stream_in(hg);
    let vx = village.x as i32;
    let vz = village.z as i32;
    let vy = surface(hg, vx, vz) as f32;
    let target = Vec3::new(village.x, vy + 2.0, village.z);
    let eye = target + Vec3::new(-14.0, 6.0, 11.0);
    let village_view = View { name: "village", eye, target, time: DUSK };

    go(hg, spawn + Vec3::Y * 2.0, spawn + Vec3::new(0.0, 0.0, -10.0));
    stream_in(hg);
    let (cell, d) = find_cave(hg, spawn);
    let (ce, ct) = light_cave(hg, cell, d);
    let cave = View { name: "cave", eye: ce, target: ct, time: NOON };
    let (station, platform, footprint) = build_station(hg, spawn);
    (vec![cave, village_view, station, platform], footprint)
}

#[test]
#[ignore = "screenshots; needs a GPU adapter holding the atlas"]
fn game_harness_look_shots() {
    isolate_saves();
    let Ok(dir) = std::env::var("LOOK_SHOTS_OUT") else { return };
    std::fs::create_dir_all(&dir).unwrap();
    let (w, h) = size();
    // LOOK_VIEWS: only the named views (all when unset).
    let only: Option<Vec<String>> =
        std::env::var("LOOK_VIEWS").ok().map(|s| s.split(',').map(|v| v.trim().to_string()).collect());
    let named = |n: &str| only.as_ref().is_none_or(|o| o.iter().any(|v| v == n));
    let wanted = |v: &View| named(v.name);
    let views_a = ["start", "river", "forest"];
    let views_b = ["cave", "village", "station", "station-platform", "track-yard", "track-yard-close"];
    let galleries = ["gallery", "crops", "mobs", "items", "turbine"];
    let shoot_all = |hg: &mut HeadlessGame, views: &[View]| {
        for preset in presets() {
            use_preset(hg, preset);
            for v in views.iter().filter(|v| wanted(v)) {
                shoot(hg, &dir, tag(preset), v);
            }
        }
    };
    for (world, millrace) in [("look-a-millrace", true), ("look-b-seed42", false)] {
        if millrace && !views_a.iter().any(|n| named(n)) {
            continue;
        }
        let _ = crate::save::delete_world(world);
        let mut hg = boot(world, millrace, w, h);
        use_preset(&mut hg, GraphicsPreset::High);
        stream_in(&mut hg);
        if millrace {
            let views = world_a(&mut hg);
            shoot_all(&mut hg, &views);
        } else {
            let spawn = hg.state.players[0].player.pos;
            if views_b.iter().any(|n| named(n)) {
                let (views, station) = world_b(&mut hg);
                shoot_all(&mut hg, &views);
                // The yard goes down after the other views are shot, so none shows it.
                use_preset(&mut hg, GraphicsPreset::High);
                go(&mut hg, spawn + Vec3::Y * 2.0, spawn + Vec3::new(0.0, 0.0, -10.0));
                stream_in(&mut hg);
                let (yard, close) = build_track_yard(&mut hg, spawn, station);
                shoot_all(&mut hg, &[yard, close]);
            }
            // The galleries, High only, in open sky over the start.
            if galleries.iter().any(|n| named(n)) {
                use_preset(&mut hg, GraphicsPreset::High);
                if named("gallery") {
                    super::look_gallery::galleries(&mut hg, &dir, spawn);
                }
                if named("crops") {
                    super::look_gallery::crops(&mut hg, &dir, spawn);
                }
                if named("mobs") {
                    super::look_gallery::mobs(&mut hg, &dir, spawn);
                }
                if named("items") {
                    super::look_gallery::item_sheet(&dir);
                }
                if named("turbine") {
                    super::look_gallery::turbines(&mut hg, &dir, spawn);
                }
            }
        }
    }
}
