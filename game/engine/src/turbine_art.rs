//! The Wind Turbine's pictures (blocks 318 and 319; the Windmill until 2026-12),
//! in the Cider Hill palette with flat colours and no noise:
//!
//! - **The rotor** ([`idle`], [`turning`], [`step`]): three long blades with red
//!   tips round a steel collar, on a clear background so the real sky shows
//!   between them. One 32 x 32 picture at one texel to a block pixel, so the
//!   blades are drawn at the same scale as the blocks round them; the atlas holds
//!   it as four 16 x 16 quarters ([`quarters`], `block::TEX_TURBINE_ROTOR`), which
//!   the mesher hangs on four quads in front of the mast (`turbine_shape`).
//! - **The whole turbine** ([`item_sprite`]): one front-on 16 x 16 picture, mast,
//!   foot and rotor, for the dropped and framed item and the Trials cards
//!   (`block::TEX_WINDMILL*`, `assets/look/blocks/windmill*.png`, which a test
//!   holds to it). The inventory and the hand show the same design drawn as an
//!   icon (`game/textures/icons-src/blocks.py`).
//!
//! The blades are rasterised by coverage (a pixel is blade when at least half of
//! it is), and a spine down each blade's middle is made 4-connected, so a blade
//! never breaks into pixels that touch only at a corner, at any angle. Each blade
//! has a straight leading edge and a broad root that tapers to a red tip, its
//! trailing edge a shade of pale steel.
//!
//! [`face`] draws every rotor: still (blades parked in a Y), turning (a twelfth
//! of a turn on, a faint wake behind each tip: what a player who asks for reduced
//! motion sees), and the [`STEPS`] frames `renderer::turbine` cycles on the
//! turning layers. The hub is the middle of pixel ([`HUB`], [`HUB`]), half a
//! texel up and left of the picture's middle, which the rotor quads allow for.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_6, TAU};

/// The rotor picture's side, in texels (one texel to a block pixel).
pub const SIZE: usize = 32;
/// The atlas's tile side: the rotor's quarters and the whole-turbine picture.
pub const TILE: usize = 16;
/// The hub: pixel (`HUB`, `HUB`), its middle at texel `HUB + 0.5`.
pub const HUB: f32 = 15.0;
/// The clear margin round the rotor's art, in texels: nothing is drawn nearer the
/// picture's edge, so the rotor quads leave it out (`turbine_shape::rotor_quads`).
pub const MARGIN: usize = 3;

/// Warm cream: the blades' face.
const CREAM: [u8; 3] = [0xFF, 0xFB, 0xE6];
/// Pale steel: the blades' trailing edge and the collar's lit side.
const PALE: [u8; 3] = [0xD3, 0xDA, 0xD7];
/// Shadow steel: the collar's shaded side.
const SHADOW: [u8; 3] = [0x85, 0x9A, 0xA5];
/// Oxide red: the tips.
const RED: [u8; 3] = [0xBD, 0x46, 0x25];
/// The warm white boss at the hub's middle.
const BOSS: [u8; 3] = [0xFF, 0xF0, 0xC9];
/// Mist blue: the wake behind a turning tip.
const TRAIL: [u8; 3] = [0xA8, 0xD1, 0xD8];

/// A blade's length from the hub's middle, in texels; the last [`TIP`] is red.
const BLADE: f32 = 11.4;
const TIP: f32 = 2.7;
/// Where a blade starts (inside the collar).
const ROOT: f32 = 2.0;
/// The collar's radius, and the boss's inside it.
const COLLAR: f32 = 2.6;
const BOSS_R: f32 = 1.2;
/// How far the leading edge lies ahead of the spine.
const LEAD: f32 = 0.55;

/// Frames in one third of a turn (the blades repeat every third).
pub const STEPS: usize = 12;
/// Game ticks a frame shows: a third of a turn in 24 ticks, a whole turn in
/// 3.6 s, about the pace of a real turbine.
pub const STEP_TICKS: u64 = 2;

/// How far behind the spine the trailing edge lies, `t` texels out from the hub:
/// broad at the root, tapering to the tip.
fn trailing(t: f32) -> f32 {
    if t < 4.0 {
        1.55 + 0.35 * (t - ROOT) / (4.0 - ROOT)
    } else {
        let u = (t - 4.0) / (BLADE - 4.0);
        1.9 * (1.0 - u) + 0.45 * u
    }
}

/// A point `(qx, qy)` from the hub's middle against a blade pointing along
/// `(dx, dy)`: how far out, and how far behind its spine (positive: trailing).
fn along_across(qx: f32, qy: f32, (dx, dy): (f32, f32)) -> (f32, f32) {
    (qx * dx + qy * dy, -qx * dy + qy * dx)
}

/// The share of pixel `(x, y)` a blade pointing along `dir` covers (6 x 6 samples).
fn coverage(x: usize, y: usize, dir: (f32, f32)) -> f32 {
    const S: usize = 6;
    let mut hit = 0;
    for i in 0..S {
        for j in 0..S {
            let qx = x as f32 + (i as f32 + 0.5) / S as f32 - (HUB + 0.5);
            let qy = y as f32 + (j as f32 + 0.5) / S as f32 - (HUB + 0.5);
            let (a, c) = along_across(qx, qy, dir);
            if (ROOT..=BLADE).contains(&a) && (-LEAD..=trailing(a)).contains(&c) {
                hit += 1;
            }
        }
    }
    hit as f32 / (S * S) as f32
}

/// The pixels of one blade: those it covers at least half of, and its spine made
/// 4-connected (where two spine pixels touch only at a corner, the corner pixel
/// the blade covers more joins them).
fn blade_pixels(dir: (f32, f32)) -> Vec<(usize, usize)> {
    let lo = (HUB as usize).saturating_sub(BLADE as usize + 2);
    let hi = (HUB as usize + BLADE as usize + 3).min(SIZE);
    let mut px: Vec<(usize, usize)> = Vec::new();
    for y in lo..hi {
        for x in lo..hi {
            if coverage(x, y, dir) >= 0.5 {
                px.push((x, y));
            }
        }
    }
    let mut spine: Vec<(usize, usize)> = Vec::new();
    let mut t = ROOT;
    while t <= BLADE - 0.5 {
        let p = (
            (HUB + 0.5 + t * dir.0).floor() as usize,
            (HUB + 0.5 + t * dir.1).floor() as usize,
        );
        if spine.last() != Some(&p) {
            spine.push(p);
        }
        t += 0.05;
    }
    for w in spine.windows(2) {
        let (a, b) = (w[0], w[1]);
        if a.0 != b.0 && a.1 != b.1 {
            let (c1, c2) = ((b.0, a.1), (a.0, b.1));
            px.push(if coverage(c1.0, c1.1, dir) >= coverage(c2.0, c2.1, dir) { c1 } else { c2 });
        }
    }
    px.extend(spine);
    px.sort_unstable();
    px.dedup();
    px
}

/// The rotor, `SIZE` x `SIZE` RGBA, with its blades turned `spin` radians
/// clockwise from parked (one blade straight up). `trail` adds the faint wake
/// behind each tip. Clear (all zero) off the rotor.
pub fn face(spin: f32, trail: bool) -> Vec<u8> {
    let mut colour: Vec<Option<[u8; 3]>> = vec![None; SIZE * SIZE];
    let mid = HUB + 0.5;
    for k in 0..3 {
        let angle = spin - FRAC_PI_2 + k as f32 * TAU / 3.0;
        let (dy, dx) = angle.sin_cos();
        for (x, y) in blade_pixels((dx, dy)) {
            let (a, c) = along_across(x as f32 + 0.5 - mid, y as f32 + 0.5 - mid, (dx, dy));
            colour[y * SIZE + x] = Some(if a > BLADE - TIP {
                RED
            } else if c > 0.75 {
                PALE
            } else {
                CREAM
            });
        }
        if trail {
            // A short arc at the tip's radius, just behind it.
            for y in 0..SIZE {
                for x in 0..SIZE {
                    let (qx, qy) = (x as f32 + 0.5 - mid, y as f32 + 0.5 - mid);
                    let r = qx.hypot(qy);
                    let behind = (angle - qy.atan2(qx)).rem_euclid(TAU);
                    let i = y * SIZE + x;
                    if colour[i].is_none() && (BLADE - 1.5..=BLADE - 0.3).contains(&r) && (0.22..0.62).contains(&behind)
                    {
                        colour[i] = Some(TRAIL);
                    }
                }
            }
        }
    }
    // The hub: a steel collar, lit on its upper left, round a warm boss.
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (qx, qy) = (x as f32 + 0.5 - mid, y as f32 + 0.5 - mid);
            let r = qx.hypot(qy);
            if r <= BOSS_R {
                colour[y * SIZE + x] = Some(BOSS);
            } else if r <= COLLAR {
                let lit = (qy < -0.5 && qx < 1.0) || (qx < -0.5 && qy < 1.0);
                colour[y * SIZE + x] = Some(if lit { PALE } else { SHADOW });
            }
        }
    }
    let mut px = vec![0u8; SIZE * SIZE * 4];
    for (i, c) in colour.iter().enumerate() {
        if let Some(c) = c {
            px[i * 4..i * 4 + 3].copy_from_slice(c);
            px[i * 4 + 3] = 255;
        }
    }
    px
}

/// A rotor picture's four 16 x 16 quarters: top left, top right, bottom left,
/// bottom right (`block::TEX_TURBINE_ROTOR`'s order).
pub fn quarters(picture: &[u8]) -> [Vec<u8>; 4] {
    std::array::from_fn(|q| {
        let (ox, oy) = ((q % 2) * TILE, (q / 2) * TILE);
        let mut out = Vec::with_capacity(TILE * TILE * 4);
        for y in 0..TILE {
            let row = ((oy + y) * SIZE + ox) * 4;
            out.extend_from_slice(&picture[row..row + TILE * 4]);
        }
        out
    })
}

/// The still turbine's rotor (block 318): blades parked in a Y.
pub fn idle() -> [Vec<u8>; 4] {
    quarters(&face(0.0, false))
}

/// The turning turbine's resting picture (block 319): blades a twelfth of a turn
/// on, each tip trailing a wake. The atlas holds this; `renderer::turbine`
/// replaces it with the moving [`step`] frames while motion is allowed.
pub fn turning() -> [Vec<u8>; 4] {
    quarters(&face(FRAC_PI_6, true))
}

/// Frame `i` (mod [`STEPS`]) of the blades turning: no trail, the motion is real.
pub fn step(i: usize) -> [Vec<u8>; 4] {
    quarters(&face((i % STEPS) as f32 * TAU / 3.0 / STEPS as f32, false))
}

/// The parked rotor's tile (`block::TEX_TURBINE_ROTOR_PARKED`), 16 x 16 on
/// clear: one folded blade, tip up, in its top left corner ([`PARKED_BLADE`])
/// and a small hub collar in its top right ([`PARKED_COLLAR`]). A turbine with a
/// solid block straight over it hangs three copies of the blade and the collar
/// on quads inside its own cell (`turbine_shape::parked_quads`), at one texel to
/// a block pixel, the same cream, steel and red as the turning rotor. It never
/// turns, so `renderer::turbine` leaves it alone.
#[rustfmt::skip]
const PARKED_SPRITE: [&str; TILE] = [
    ".R...........PP.",
    "RRR.........PBBS",
    "RRR.........PBBS",
    "WWP..........SS.",
    "WWP.............",
    "WWP.............",
    "WWP.............",
    "WWP.............",
    "WWP.............",
    "WWP.............",
    ".WS.............",
    "................",
    "................",
    "................",
    "................",
    "................",
];

/// The blade's texels in [`PARKED_SPRITE`], `[x0, y0, x1, y1]` (half open):
/// 3 wide and 11 long, the red tip on its first three rows, the root on the
/// last, the pale trailing edge on the right.
pub const PARKED_BLADE: [usize; 4] = [0, 0, 3, 11];
/// The hub collar's texels in [`PARKED_SPRITE`]: a 4 x 4 steel ring, lit on its
/// upper left, round a warm boss.
pub const PARKED_COLLAR: [usize; 4] = [12, 0, 16, 4];

/// The parked rotor's tile, 16 x 16 RGBA on clear.
pub fn parked() -> Vec<u8> {
    let mut px = vec![0u8; TILE * TILE * 4];
    for (y, row) in PARKED_SPRITE.iter().enumerate() {
        for (x, ch) in row.bytes().enumerate() {
            let c = match ch {
                b'W' => CREAM,
                b'P' => PALE,
                b'S' => SHADOW,
                b'R' => RED,
                b'B' => BOSS,
                _ => continue,
            };
            let i = (y * TILE + x) * 4;
            px[i..i + 3].copy_from_slice(&c);
            px[i + 3] = 255;
        }
    }
    px
}

/// The whole turbine, front on, 16 x 16: the rotor round pixel (7.5, 6.5), a
/// two-pixel mast down to a dark steel foot. Still, the blades are parked in a Y;
/// turning, they are a turn on and leaning, so the two read apart in a frame.
#[rustfmt::skip]
const STILL_SPRITE: [&str; TILE] = [
    ".......R........",
    ".......RR.......",
    ".......WP.......",
    ".......WP.......",
    ".......WP.......",
    ".......PP.......",
    "......PBBS......",
    "....WWSBBSWW....",
    "..WWP..SS..PWW..",
    ".RR....WS....RR.",
    ".......WS.......",
    ".......WS.......",
    ".......WS.......",
    "......PWSS......",
    ".....FFFFFF.....",
    ".....KKKKKK.....",
];
#[rustfmt::skip]
const TURNING_SPRITE: [&str; TILE] = [
    ".........R......",
    ".........R......",
    "........WP......",
    "........WP......",
    "........W.......",
    ".......PWP......",
    ".RR...PBBS......",
    "..WWWWSBBS......",
    ".......SSWP.....",
    ".......WS.WP....",
    ".......WS..WP...",
    ".......WS...WR..",
    ".......WS....R..",
    "......PWSS......",
    ".....FFFFFF.....",
    ".....KKKKKK.....",
];

/// The whole turbine's picture, still or turning, 16 x 16 RGBA on clear.
pub fn item_sprite(turning: bool) -> Vec<u8> {
    let rows = if turning { &TURNING_SPRITE } else { &STILL_SPRITE };
    let mut px = vec![0u8; TILE * TILE * 4];
    for (y, row) in rows.iter().enumerate() {
        for (x, ch) in row.bytes().enumerate() {
            let c = match ch {
                b'W' => CREAM,
                b'P' => PALE,
                b'S' => SHADOW,
                b'R' => RED,
                b'B' => BOSS,
                // The foot: dark steel on its shadow (the Works machines' plinth).
                b'F' => [0x70, 0x71, 0x7C],
                b'K' => [0x24, 0x23, 0x31],
                _ => continue,
            };
            let i = (y * TILE + x) * 4;
            px[i..i + 3].copy_from_slice(&c);
            px[i + 3] = 255;
        }
    }
    px
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn decode(png: &[u8]) -> Vec<u8> {
        image::load_from_memory(png).unwrap().to_rgba8().into_raw()
    }

    const IDLE_PNG: &[u8] = include_bytes!("../assets/look/blocks/windmill.png");
    const TURNING_PNG: &[u8] = include_bytes!("../assets/look/blocks/windmill_turning.png");

    fn rgb(p: &[u8], side: usize, x: usize, y: usize) -> Option<[u8; 3]> {
        let i = (y * side + x) * 4;
        (p[i + 3] == 255).then(|| [p[i], p[i + 1], p[i + 2]])
    }

    /// The 4-connected groups of the opaque pixels `keep` accepts.
    fn groups(p: &[u8], side: usize, keep: impl Fn([u8; 3]) -> bool) -> Vec<Vec<(usize, usize)>> {
        let mut seen = vec![false; side * side];
        let mut out = Vec::new();
        for start in 0..side * side {
            let (sx, sy) = (start % side, start / side);
            if seen[start] || !rgb(p, side, sx, sy).is_some_and(&keep) {
                continue;
            }
            let mut group = Vec::new();
            let mut stack = vec![(sx, sy)];
            seen[start] = true;
            while let Some((x, y)) = stack.pop() {
                group.push((x, y));
                let near = [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)];
                for (nx, ny) in near {
                    if nx < side && ny < side && !seen[ny * side + nx] && rgb(p, side, nx, ny).is_some_and(&keep) {
                        seen[ny * side + nx] = true;
                        stack.push((nx, ny));
                    }
                }
            }
            out.push(group);
        }
        out
    }

    /// The whole-turbine tiles of the built-in look are this module's pictures, so
    /// the classic and the built-in look show the same turbine.
    #[test]
    fn the_look_tiles_are_the_painters_pictures() {
        assert_eq!(decode(IDLE_PNG), item_sprite(false), "rewrite with `write_turbine_tiles`");
        assert_eq!(decode(TURNING_PNG), item_sprite(true), "rewrite with `write_turbine_tiles`");
    }

    fn every_rotor() -> Vec<(String, Vec<u8>)> {
        let mut all: Vec<(String, Vec<u8>)> = (0..STEPS).map(|i| (format!("step {i}"), face(i as f32 * TAU / 36.0, false))).collect();
        all.push(("still".into(), face(0.0, false)));
        all.push(("turning".into(), face(FRAC_PI_6, true)));
        all
    }

    #[test]
    fn every_rotor_is_a_clean_cut_out_with_three_whole_blades() {
        for (name, p) in every_rotor() {
            assert_eq!(p.len(), SIZE * SIZE * 4);
            assert!(p.chunks_exact(4).all(|c| c[3] == 255 || c == [0; 4]), "{name}: a clean cut-out");
            // Nothing in the margin the rotor quads leave out.
            for y in 0..SIZE {
                for x in 0..SIZE {
                    let edge = x < MARGIN || y < MARGIN || x >= SIZE - MARGIN || y >= SIZE - MARGIN;
                    assert!(!edge || rgb(&p, SIZE, x, y).is_none(), "{name}: art at ({x}, {y})");
                }
            }
            let hub = HUB as usize;
            assert_eq!(rgb(&p, SIZE, hub, hub), Some(BOSS), "{name}: the boss");
            let colours: BTreeSet<[u8; 3]> = p.chunks_exact(4).filter(|c| c[3] == 255).map(|c| [c[0], c[1], c[2]]).collect();
            assert!(colours.len() <= 6, "{name}: flat colours, {}", colours.len());
            // The blades and hub are one piece joined edge to edge: no blade breaks
            // into pixels that touch only at a corner.
            let rotor = groups(&p, SIZE, |c| c != TRAIL);
            assert_eq!(rotor.len(), 1, "{name}: one connected rotor, {} pieces", rotor.len());
            // Three red tips, each one unbroken run joined to its blade.
            let tips = groups(&p, SIZE, |c| c == RED);
            assert_eq!(tips.len(), 3, "{name}: three red tips, {} pieces", tips.len());
            for tip in &tips {
                assert!((2..=8).contains(&tip.len()), "{name}: a tip of {} pixels", tip.len());
            }
            let art = p.chunks_exact(4).filter(|c| c[3] == 255 && c[..3] != TRAIL).count();
            assert!((60..=130).contains(&art), "{name}: three slim blades, {art} texels");
            // The blades reach their full length (10.5 to 11.5 texels from the hub).
            let mid = HUB + 0.5;
            let reach = (0..SIZE * SIZE)
                .filter(|&i| p[i * 4 + 3] == 255 && p[i * 4..i * 4 + 3] != TRAIL)
                .map(|i| ((i % SIZE) as f32 + 0.5 - mid).hypot((i / SIZE) as f32 + 0.5 - mid))
                .fold(0.0, f32::max);
            assert!((10.5..=11.6).contains(&reach), "{name}: blades reach {reach}");
        }
        // Parked, one blade points straight up and ends in red.
        let still = face(0.0, false);
        let hub = HUB as usize;
        assert_eq!(rgb(&still, SIZE, hub, hub - 6), Some(CREAM));
        assert_eq!(rgb(&still, SIZE, hub, hub - 10), Some(RED));
        assert_eq!(rgb(&still, SIZE, hub, hub - 13), None);
        // The wake behind the turning picture's tips sets it apart from every frame.
        assert!(face(FRAC_PI_6, true).chunks_exact(4).any(|c| c[..3] == TRAIL));
    }

    #[test]
    fn the_quarters_put_the_picture_back_together() {
        let p = face(0.3, false);
        let q = quarters(&p);
        for y in 0..SIZE {
            for x in 0..SIZE {
                let tile = &q[(y / TILE) * 2 + x / TILE];
                let i = ((y % TILE) * TILE + x % TILE) * 4;
                assert_eq!(&tile[i..i + 4], &p[(y * SIZE + x) * 4..][..4], "({x}, {y})");
            }
        }
        assert_eq!(idle(), quarters(&face(0.0, false)));
    }

    #[test]
    fn the_steps_move_every_frame_and_come_round_in_a_third_of_a_turn() {
        let frames: Vec<[Vec<u8>; 4]> = (0..STEPS).map(step).collect();
        assert_eq!(frames[0], idle(), "frame 0 is the parked Y");
        assert_eq!(step(STEPS), frames[0]);
        for i in 0..STEPS {
            let next = &frames[(i + 1) % STEPS];
            let moved: usize = (0..4)
                .map(|q| frames[i][q].chunks_exact(4).zip(next[q].chunks_exact(4)).filter(|(a, b)| a != b).count())
                .sum();
            assert!(moved >= 8, "step {i} to the next moves {moved} pixels");
            assert!(!frames[..i].contains(&frames[i]), "step {i} repeats an earlier one");
            assert_ne!(frames[i], turning(), "the resting picture is not a frame");
        }
    }

    /// The dropped, framed and card picture is the whole turbine: the rotor up
    /// top, a mast down the middle and a foot on the bottom rows, on clear.
    #[test]
    fn the_item_picture_is_the_whole_turbine() {
        for turning in [false, true] {
            let p = item_sprite(turning);
            assert_eq!(p.len(), TILE * TILE * 4);
            assert!(p.chunks_exact(4).all(|c| c[3] == 255 || c == [0; 4]));
            assert_eq!(groups(&p, TILE, |_| true).len(), 1, "one piece");
            for y in 9..13 {
                assert!(rgb(&p, TILE, 7, y).is_some() && rgb(&p, TILE, 8, y).is_some(), "mast at row {y}");
                assert!(rgb(&p, TILE, 4, y).is_none(), "clear beside the mast at row {y}");
            }
            for x in 5..11 {
                assert!(rgb(&p, TILE, x, 15).is_some(), "the foot at {x}");
            }
            assert_eq!(rgb(&p, TILE, 7, 6), Some(BOSS), "the hub");
            assert_eq!(groups(&p, TILE, |c| c == RED).len(), 3, "three red tips");
            // The corners are sky.
            for (x, y) in [(0, 0), (15, 0), (0, 15), (15, 15)] {
                assert!(rgb(&p, TILE, x, y).is_none());
            }
        }
        assert_ne!(item_sprite(false), item_sprite(true), "the turning blades lean");
    }

    /// Writes the two whole-turbine tiles of the built-in look from this module.
    /// Run after changing them: `cargo test --lib write_turbine_tiles -- --ignored`.
    #[test]
    #[ignore = "writes the turbine tiles into assets/look/blocks"]
    fn write_turbine_tiles() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/look/blocks");
        for (name, rgba) in [("windmill.png", item_sprite(false)), ("windmill_turning.png", item_sprite(true))] {
            image::RgbaImage::from_raw(TILE as u32, TILE as u32, rgba).unwrap().save(dir.join(name)).unwrap();
        }
    }
}
