//! The Look galleries, shot by `game_harness_look_shots` (High only): every
//! registered block once (`gallery-1..N`: rows of 16 on a flat stone floor high in
//! the sky, daylight, the camera fixed), every crop family's stages in order
//! (`crops`), each mob in a row seen from the side (`mobs`), and a sheet of every
//! item sprite layer at 4x with its key (`items.png`, drawn on the CPU from the
//! built-in look, no GPU needed).
//!
//! Block order is block id order; `gallery-index.txt` beside the shots names the
//! block at each place (page, row, column), as `crops-index.txt` and
//! `mobs-index.txt` do for theirs.
use super::torch_diag::{pose_eye, set_time, settle};
use super::*;
use crate::block::{self, BlockId};
use crate::mesh::RenderClass;
use glam::Vec3;

const NOON: u32 = 12000;
/// The gallery floor's height: well above any terrain, in open sky.
const FLOOR_Y: i32 = 200;
/// Blocks a gallery page holds: four rows of 16.
const PER_PAGE: usize = 64;
const COLS: i32 = 16;

pub(super) fn aim(eye: Vec3, target: Vec3) -> (f32, f32) {
    let d = (target - eye).normalize();
    ((-d.x).atan2(-d.z), d.y.clamp(-1.0, 1.0).asin())
}

/// Set a cell without block updates, keeping a record for one relight.
pub(super) fn put(hg: &mut HeadlessGame, changes: &mut Vec<((i32, i32, i32), BlockId, BlockId)>, p: (i32, i32, i32), id: BlockId, m: u8) {
    let prev = hg.state.world.get_block(p.0, p.1, p.2);
    hg.state.world.set_block(p.0, p.1, p.2, id);
    if m != 0 {
        hg.state.world.set_meta(p, m);
    }
    if prev != id {
        changes.push((p, prev, id));
    }
}

/// Relight what `changes` touched and rebuild the meshes round it.
pub(super) fn relight(hg: &mut HeadlessGame, changes: &[((i32, i32, i32), BlockId, BlockId)], lo: (i32, i32, i32), hi: (i32, i32, i32)) {
    crate::lighting::relight_stamped(&mut hg.state.world, &hg.state.registry, changes);
    let cs = crate::chunk::CHUNK_SIZE as i32;
    let mut x = lo.0 - cs;
    while x <= hi.0 + cs {
        let mut z = lo.2 - cs;
        while z <= hi.2 + cs {
            let mut y = lo.1 - cs;
            while y <= hi.1 + cs {
                hg.state.rebuild_chunks_for_lighting(x, y, z);
                y += cs;
            }
            z += cs;
        }
        x += cs;
    }
}

/// Stand over `p` until the streamer has loaded the columns round it, so the
/// generator never lays a column over what the gallery builds there.
pub(super) fn visit(hg: &mut HeadlessGame, p: Vec3) {
    let eye = Vec3::new(p.x, FLOOR_Y as f32 + 12.0, p.z - 14.0);
    let (yaw, pitch) = aim(eye, Vec3::new(p.x, FLOOR_Y as f32, p.z));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
    let mut last = usize::MAX;
    let mut still = 0;
    while still < 4 {
        pose_eye(hg, eye.to_array(), yaw, pitch);
        hg.frames(20);
        let n = hg.state.renderer.chunk_meshes.len();
        still = if n == last && hg.state.dirty_mesh_chunks.is_empty() { still + 1 } else { 0 };
        last = n;
        assert!(std::time::Instant::now() < deadline, "the gallery site never streamed in");
    }
}

/// Clear a box to air and lay a stone floor under it.
pub(super) fn floor(hg: &mut HeadlessGame, x0: i32, z0: i32, w: i32, d: i32, changes: &mut Vec<((i32, i32, i32), BlockId, BlockId)>) {
    for x in x0..x0 + w {
        for z in z0..z0 + d {
            put(hg, changes, (x, FLOOR_Y, z), block::STONE, 0);
            for y in FLOOR_Y + 1..FLOOR_Y + 8 {
                put(hg, changes, (x, y, z), block::AIR, 0);
            }
        }
    }
}

pub(super) fn shoot_at(hg: &mut HeadlessGame, path: &str, eye: Vec3, target: Vec3) {
    set_time(hg, NOON);
    let (yaw, pitch) = aim(eye, target);
    pose_eye(hg, eye.to_array(), yaw, pitch);
    // Stream the sky platform in, then settle the meshes.
    for _ in 0..6 {
        hg.frames(20);
        pose_eye(hg, eye.to_array(), yaw, pitch);
    }
    settle(hg);
    pose_eye(hg, eye.to_array(), yaw, pitch);
    hg.state.renderer.upload_viewmodel_vertices(0, &[]);
    hg.state.renderer.upload_viewmodel_skin_vertices(0, &[]);
    for _ in 0..2 {
        hg.state.renderer.render_view_to_png(path, 0, |_, _| {});
    }
    eprintln!("LOOKSHOT {path}");
}

fn is_crop_stage(name: &str) -> bool {
    ["_stage_", "pumpkin_stem_", "berry_bush_", "sugarcane", "blighted_crop"].iter().any(|k| name.contains(k))
}

/// Place block `id` in its cell as it would stand: plants on soil, a door with its
/// top half, fluids walled in glass so they cannot run across the floor.
pub(super) fn place_shown(hg: &mut HeadlessGame, changes: &mut Vec<((i32, i32, i32), BlockId, BlockId)>, (x, y, z): (i32, i32, i32), id: BlockId) {
    let reg = &hg.state.registry;
    let name = reg.get(id).name;
    let class = crate::mesh::render_class(id, reg);
    if class == RenderClass::Cross {
        let soil = if is_crop_stage(name) { block::TILLED_SOIL } else { block::GRASS };
        put(hg, changes, (x, y - 1, z), soil, 0);
    }
    if id == block::WATER || id == block::LAVA {
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            put(hg, changes, (x + dx, y, z + dz), block::GLASS, 0);
        }
    }
    put(hg, changes, (x, y, z), id, 0);
    if crate::block_shape::is_door(id) {
        put(hg, changes, (x, y + 1, z), id, crate::meta::with_state(0, 0b10));
    }
}

/// Every registered block once, `PER_PAGE` to a page.
pub(super) fn galleries(hg: &mut HeadlessGame, dir: &str, at: Vec3) {
    let (x0, z0) = (at.x as i32 - 16, at.z as i32 - 6);
    visit(hg, Vec3::new(x0 as f32 + 16.0, 0.0, z0 as f32 + 6.0));
    let ids: Vec<BlockId> = (1..hg.state.registry.len() as BlockId).filter(|&id| hg.state.registry.is_known(id)).collect();
    let mut index = String::new();
    for (page, chunk) in ids.chunks(PER_PAGE).enumerate() {
        let mut changes = Vec::new();
        floor(hg, x0 - 2, z0 - 2, COLS * 2 + 3, 4 * 3 + 3, &mut changes);
        for (i, &id) in chunk.iter().enumerate() {
            let (col, row) = (i as i32 % COLS, i as i32 / COLS);
            // The camera looks along +z, so +x is screen left: mirror x to read left to right.
            place_shown(hg, &mut changes, (x0 + (COLS - 1 - col) * 2, FLOOR_Y + 1, z0 + row * 3), id);
            index += &format!("gallery-{} row {} col {}: {id} {}\n", page + 1, row + 1, col + 1, hg.state.registry.get(id).name);
        }
        relight(hg, &changes, (x0 - 2, FLOOR_Y, z0 - 2), (x0 + COLS * 2, FLOOR_Y + 8, z0 + 12));
        let target = Vec3::new(x0 as f32 + 15.5, FLOOR_Y as f32 + 1.0, z0 as f32 + 5.0);
        let eye = target + Vec3::new(0.0, 10.0, -13.0);
        shoot_at(hg, &format!("{dir}/gallery-{}.png", page + 1), eye, target);
    }
    std::fs::write(format!("{dir}/gallery-index.txt"), index).unwrap();
}

/// Every crop family's stages in order, one family to a row, on tilled soil.
pub(super) fn crops(hg: &mut HeadlessGame, dir: &str, at: Vec3) {
    let families: &[(&str, &[&str])] = &[
        ("wheat", &["wheat_stage_0", "wheat_stage_1", "wheat_stage_2", "wheat_stage_3"]),
        ("carrot", &["carrot_stage_0", "carrot_stage_1", "carrot_stage_2", "carrot_stage_3"]),
        ("potato", &["potato_stage_0", "potato_stage_1", "potato_stage_2", "potato_stage_3"]),
        ("corn", &["corn_stage_0", "corn_stage_1", "corn_stage_2", "corn_stage_3"]),
        ("papyrus", &["papyrus_stage_0", "papyrus_stage_1", "papyrus_stage_2", "papyrus_stage_3"]),
        ("cotton", &["cotton_stage_0", "cotton_stage_1", "cotton_stage_2", "cotton_stage_3"]),
        ("hemp", &["hemp_stage_0", "hemp_stage_1", "hemp_stage_2", "hemp_stage_3"]),
        ("sugar_beet", &["sugar_beet_stage_0", "sugar_beet_stage_1", "sugar_beet_stage_2", "sugar_beet_stage_3"]),
        ("beetroot", &["beetroot_stage_0", "beetroot_stage_1", "beetroot_stage_2", "beetroot_stage_3"]),
        ("pumpkin", &["pumpkin_stem_0", "pumpkin_stem_1", "pumpkin_stem_2", "pumpkin_stem_3", "pumpkin_stem_4", "pumpkin"]),
        ("berry_bush", &["berry_bush_0", "berry_bush_1", "berry_bush_2", "berry_bush_3"]),
        ("cornflower", &["cornflower_stage_0", "cornflower_stage_1", "cornflower_stage_2", "cornflower"]),
        ("field_poppy", &["field_poppy_stage_0", "field_poppy_stage_1", "field_poppy_stage_2", "field_poppy"]),
        ("buttercup", &["buttercup_stage_0", "buttercup_stage_1", "buttercup_stage_2", "buttercup"]),
        ("others", &["sugarcane", "blighted_crop", "cotton_plant", "hemp_plant"]),
    ];
    let by_name = |hg: &HeadlessGame, n: &str| -> BlockId {
        let full = format!("genesis:{n}");
        (0..hg.state.registry.len() as BlockId)
            .find(|&id| hg.state.registry.is_known(id) && hg.state.registry.get(id).name == full)
            .unwrap_or_else(|| panic!("no block {full}"))
    };
    // Two columns of families, 8 rows each.
    let (x0, z0) = (at.x as i32 + 48, at.z as i32);
    visit(hg, Vec3::new(x0 as f32 + 15.0, 0.0, z0 as f32 + 8.0));
    let mut changes = Vec::new();
    floor(hg, x0 - 2, z0 - 2, 34, 8 * 2 + 3, &mut changes);
    let mut index = String::new();
    for (f, (fam, stages)) in families.iter().enumerate() {
        let (cx, row) = (x0 + 30 - (f as i32 / 8) * 16, (f as i32) % 8);
        for (i, s) in stages.iter().enumerate() {
            let id = by_name(hg, s);
            place_shown(hg, &mut changes, (cx - i as i32 * 2, FLOOR_Y + 1, z0 + row * 2), id);
        }
        index += &format!("crops row {} column {}: {fam}: {}\n", row + 1, f / 8 + 1, stages.join(", "));
    }
    relight(hg, &changes, (x0 - 2, FLOOR_Y, z0 - 2), (x0 + 32, FLOOR_Y + 8, z0 + 17));
    let target = Vec3::new(x0 as f32 + 17.0, FLOOR_Y as f32 + 1.0, z0 as f32 + 7.0);
    shoot_at(hg, &format!("{dir}/crops.png"), target + Vec3::new(0.0, 11.0, -15.0), target);
    std::fs::write(format!("{dir}/crops-index.txt"), index).unwrap();
}

/// The Wind Turbine (blocks 318 and 319) where a player puts one: on cobblestone
/// towers of one to three, one still and two turning, all facing the camera (the
/// way a player looking south placed them), beside a Water Wheel and a Hand Crank
/// for scale, and a pair to one side, one facing the camera and one turned a
/// quarter. Shots: `turbine-close.png` from four blocks off at the top
/// turbine's height; `turbine-play.png` standing on the floor ten blocks off;
/// `turbine-sky.png` from below against the sky; `turbine-facing.png` the pair;
/// `water-wheel.png` the wheels close up.
pub(super) fn turbines(hg: &mut HeadlessGame, dir: &str, at: Vec3) {
    use crate::meta::{with_facing, Facing};
    let (x0, z0) = (at.x as i32 + 96, at.z as i32);
    visit(hg, Vec3::new(x0 as f32 + 4.0, 0.0, z0 as f32 + 4.0));
    let mut changes = Vec::new();
    floor(hg, x0 - 12, z0 - 14, 24, 22, &mut changes);
    for x in x0 - 12..x0 + 12 {
        for z in z0 - 14..z0 + 8 {
            put(hg, &mut changes, (x, FLOOR_Y, z), block::GRASS, 0);
        }
    }
    let toward = with_facing(0, Facing::South);
    // Screen left to right (+x is screen left): a still turbine on three of
    // cobble, a turning one on two, a turning one on the grass, a turning and a
    // still wheel, a crank; then the pair, one turned a quarter (its rotor faces
    // screen left).
    let shown: [(i32, i32, BlockId, u8); 8] = [
        (x0 + 8, 3, block::WINDMILL, toward),
        (x0 + 5, 2, block::WINDMILL_TURNING, toward),
        (x0 + 2, 0, block::WINDMILL_TURNING, toward),
        (x0, 0, block::WATER_WHEEL_TURNING, toward),
        (x0 - 1, 0, block::WATER_WHEEL, toward),
        (x0 - 3, 0, block::HAND_CRANK, toward),
        (x0 - 7, 1, block::WINDMILL_TURNING, toward),
        (x0 - 9, 1, block::WINDMILL_TURNING, with_facing(0, Facing::West)),
    ];
    for (x, tower, id, m) in shown {
        for y in 0..tower {
            put(hg, &mut changes, (x, FLOOR_Y + 1 + y, z0), block::COBBLESTONE, 0);
        }
        put(hg, &mut changes, (x, FLOOR_Y + 1 + tower, z0), id, m);
    }
    relight(hg, &changes, (x0 - 12, FLOOR_Y, z0 - 14), (x0 + 12, FLOOR_Y + 8, z0 + 8));
    let top = Vec3::new(x0 as f32 + 6.5, FLOOR_Y as f32 + 4.0, z0 as f32 + 0.5);
    shoot_at(hg, &format!("{dir}/turbine-close.png"), top + Vec3::new(0.0, 0.6, -4.0), top);
    let mid = Vec3::new(x0 as f32 + 3.5, FLOOR_Y as f32 + 2.5, z0 as f32 + 0.5);
    let eye = Vec3::new(mid.x, FLOOR_Y as f32 + 1.0 + 1.62, z0 as f32 - 9.5);
    shoot_at(hg, &format!("{dir}/turbine-play.png"), eye, mid);
    let hub = Vec3::new(x0 as f32 + 5.5, FLOOR_Y as f32 + 3.7, z0 as f32 + 0.5);
    shoot_at(hg, &format!("{dir}/turbine-sky.png"), Vec3::new(hub.x - 0.8, FLOOR_Y as f32 + 1.6, z0 as f32 - 1.6), hub);
    let pair = Vec3::new(x0 as f32 - 7.5, FLOOR_Y as f32 + 2.4, z0 as f32 + 0.5);
    shoot_at(hg, &format!("{dir}/turbine-facing.png"), pair + Vec3::new(-0.6, 0.9, -4.2), pair);
    let wheels = Vec3::new(x0 as f32, FLOOR_Y as f32 + 1.5, z0 as f32 + 0.5);
    shoot_at(hg, &format!("{dir}/water-wheel.png"), wheels + Vec3::new(0.0, 0.6, -2.6), wheels);
}

/// Each mob, still and facing +x, in stepped rows of eight seen from the side.
pub(super) fn mobs(hg: &mut HeadlessGame, dir: &str, at: Vec3) {
    use crate::mob::MobType;
    let (x0, z0) = (at.x as i32 - 64, at.z as i32);
    visit(hg, Vec3::new(x0 as f32 + 15.0, 0.0, z0 as f32 + 12.0));
    let mut changes = Vec::new();
    // Four rows, each a step up and back, so no row hides the one behind it.
    for r in 0..4 {
        for x in x0 - 3..x0 + 34 {
            for z in z0 + r * 6..z0 + r * 6 + 6 {
                for y in FLOOR_Y - 1..FLOOR_Y + r * 3 {
                    put(hg, &mut changes, (x, y, z), block::STONE, 0);
                }
                for y in FLOOR_Y + r * 3..FLOOR_Y + r * 3 + 12 {
                    put(hg, &mut changes, (x, y, z), block::AIR, 0);
                }
            }
        }
    }
    relight(hg, &changes, (x0 - 3, FLOOR_Y - 1, z0), (x0 + 34, FLOOR_Y + 24, z0 + 24));
    let mut index = String::new();
    for (i, &(names, kind)) in MobType::NAMES.iter().enumerate() {
        let (col, row) = (i as i32 % 8, i as i32 / 8);
        let pos = Vec3::new((x0 + (7 - col) * 4) as f32 + 0.5, (FLOOR_Y + row * 3) as f32, (z0 + row * 6) as f32 + 3.5);
        let e = crate::entity::spawn_mob(&mut hg.state.ecs, kind, pos);
        if let Ok(mut ai) = hg.state.ecs.get::<&mut crate::mob_ai::MobAi>(e) {
            ai.state = crate::mob_ai::AiState::Idle { timer: u32::MAX };
            ai.facing = 0.0;
        }
        index += &format!("mobs row {} col {}: {}\n", row + 1, col + 1, names[0]);
    }
    let target = Vec3::new(x0 as f32 + 14.5, FLOOR_Y as f32 + 5.0, z0 as f32 + 12.0);
    shoot_at(hg, &format!("{dir}/mobs.png"), target + Vec3::new(0.0, 5.0, -21.0), target);
    std::fs::write(format!("{dir}/mobs-index.txt"), index).unwrap();
}

/// 3 x 5 glyphs for labels: a-z, 0-9, `_`, `/`, `-` (rows top to bottom, `#` lit).
fn glyph(c: char) -> [&'static str; 5] {
    match c {
        'a' => [".#.", "#.#", "###", "#.#", "#.#"],
        'b' => ["##.", "#.#", "##.", "#.#", "##."],
        'c' => [".##", "#..", "#..", "#..", ".##"],
        'd' => ["##.", "#.#", "#.#", "#.#", "##."],
        'e' => ["###", "#..", "##.", "#..", "###"],
        'f' => ["###", "#..", "##.", "#..", "#.."],
        'g' => [".##", "#..", "#.#", "#.#", ".##"],
        'h' => ["#.#", "#.#", "###", "#.#", "#.#"],
        'i' => ["###", ".#.", ".#.", ".#.", "###"],
        'j' => ["..#", "..#", "..#", "#.#", ".#."],
        'k' => ["#.#", "#.#", "##.", "#.#", "#.#"],
        'l' => ["#..", "#..", "#..", "#..", "###"],
        'm' => ["#.#", "###", "###", "#.#", "#.#"],
        'n' => ["##.", "#.#", "#.#", "#.#", "#.#"],
        'o' => [".#.", "#.#", "#.#", "#.#", ".#."],
        'p' => ["##.", "#.#", "##.", "#..", "#.."],
        'q' => [".#.", "#.#", "#.#", "##.", ".##"],
        'r' => ["##.", "#.#", "##.", "#.#", "#.#"],
        's' => [".##", "#..", ".#.", "..#", "##."],
        't' => ["###", ".#.", ".#.", ".#.", ".#."],
        'u' => ["#.#", "#.#", "#.#", "#.#", "###"],
        'v' => ["#.#", "#.#", "#.#", "#.#", ".#."],
        'w' => ["#.#", "#.#", "###", "###", "#.#"],
        'x' => ["#.#", "#.#", ".#.", "#.#", "#.#"],
        'y' => ["#.#", "#.#", ".#.", ".#.", ".#."],
        'z' => ["###", "..#", ".#.", "#..", "###"],
        '0' => ["###", "#.#", "#.#", "#.#", "###"],
        '1' => [".#.", "##.", ".#.", ".#.", "###"],
        '2' => ["##.", "..#", ".#.", "#..", "###"],
        '3' => ["##.", "..#", ".#.", "..#", "##."],
        '4' => ["#.#", "#.#", "###", "..#", "..#"],
        '5' => ["###", "#..", "##.", "..#", "##."],
        '6' => [".##", "#..", "###", "#.#", "###"],
        '7' => ["###", "..#", ".#.", ".#.", ".#."],
        '8' => ["###", "#.#", "###", "#.#", "###"],
        '9' => ["###", "#.#", "###", "..#", "##."],
        '_' => ["...", "...", "...", "...", "###"],
        '/' => ["..#", "..#", ".#.", "#..", "#.."],
        '-' => ["...", "...", "###", "...", "..."],
        _ => ["...", "...", "...", "...", "..."],
    }
}

fn text(img: &mut image::RgbaImage, x: u32, y: u32, s: &str, scale: u32) {
    for (i, c) in s.chars().enumerate() {
        for (row, bits) in glyph(c).iter().enumerate() {
            for (col, b) in bits.bytes().enumerate() {
                if b != b'#' {
                    continue;
                }
                for dy in 0..scale {
                    for dx in 0..scale {
                        let px = x + (i as u32 * 4 + col as u32) * scale + dx;
                        let py = y + row as u32 * scale + dy;
                        if px < img.width() && py < img.height() {
                            img.put_pixel(px, py, image::Rgba([235, 235, 235, 255]));
                        }
                    }
                }
            }
        }
    }
}

/// Every `item/` layer at 4x on a dark checker, labelled with its key: `items.png`.
pub(super) fn item_sheet(dir: &str) {
    let mut layers = crate::texture_gen::generate_textures();
    crate::look_art::apply(&mut layers);
    let keys = crate::texture_registry::texture_keys();
    let items: Vec<(usize, &str)> =
        keys.iter().enumerate().filter_map(|(i, k)| k.strip_prefix("item/").map(|k| (i, k))).collect();
    let (cols, cw, ch) = (8u32, 144u32, 92u32);
    let rows = (items.len() as u32).div_ceil(cols);
    let mut img = image::RgbaImage::from_pixel(cols * cw, rows * ch, image::Rgba([28, 30, 36, 255]));
    for (n, &(layer, key)) in items.iter().enumerate() {
        let (cx, cy) = ((n as u32 % cols) * cw, (n as u32 / cols) * ch);
        let (ox, oy) = (cx + (cw - 64) / 2, cy + 4);
        let px = &layers[layer];
        for y in 0..64u32 {
            for x in 0..64u32 {
                let check = if ((x / 8) + (y / 8)) % 2 == 0 { 52 } else { 64 };
                let i = (((y / 4) * 16 + x / 4) * 4) as usize;
                let a = px[i + 3] as u32;
                let mix = |c: u8| ((c as u32 * a + check * (255 - a)) / 255) as u8;
                img.put_pixel(ox + x, oy + y, image::Rgba([mix(px[i]), mix(px[i + 1]), mix(px[i + 2]), 255]));
            }
        }
        let label: String = key.chars().take(17).collect();
        let w = label.chars().count() as u32 * 8;
        text(&mut img, cx + cw.saturating_sub(w) / 2, cy + 74, &label, 2);
    }
    let path = format!("{dir}/items.png");
    img.save(&path).unwrap();
    eprintln!("LOOKSHOT {path} ({} item layers)", items.len());
}
