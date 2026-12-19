//! The Trials island's shape (part of `trials_island_layout`), sized by how
//! many trials each district holds, so a new trial always has a plot: the four
//! compass districts take as many rows as the fullest one needs, and the Bloom
//! isle as many as the Bloom shelf needs. Plots only ever join behind the last
//! row, so a trial's plot never moves when another is added. Pure.
//!
//! In the north frame (every district's own frame, rotated into place), a
//! district's avenue runs north from the plaza to the shore, 5 wide (`x` -2 to
//! 2), and its plots stand in rows either side of it, facing the plaza, the
//! ones nearest the avenue first. The Bloom isle lies north of the main
//! island over a channel, its plots in rows either side of the bridge's path,
//! round a garden at the bridge's end.
//!
//! The coast (`trials_island_coast`): every plot, walkway, avenue and the
//! track sit in a protected core that is always land, with two blocks to walk
//! round the back of the last row. Past the core the shore is a rounded
//! outline that the noise pushes out into headlands and pulls back into coves,
//! with a beach two to five blocks wide. Where an avenue meets the shore, and
//! facing the Bloom isle, the coast is held still, so the avenues end on a
//! beach and the channel under the bridge keeps its width.

use super::coast::{outside, ramp, smooth, wobble};

/// The plaza round spawn, and the running track round that (square distance).
pub const PLAZA_R: i32 = 4;
pub const TRACK: (i32, i32) = (9, 11);
/// A plot: 8 wide (arch 5, sign, diorama 2), 6 deep, 2 between plots.
pub const SLOT_W: i32 = 8;
pub const SLOT_D: i32 = 6;
const SLOT_GAP: i32 = 2;
/// The first row's distance from the centre at its front, and the step to the next.
const ROW0: i32 = 15;
const ROW_STEP: i32 = 8;
/// The island is never smaller than this many rows (its look before it grew).
const MIN_ROWS: i32 = 3;
/// A plot's near edge stands this far from the middle of its avenue.
const AISLE: i32 = 4;
/// On the Bloom isle the nearest plots stand back further, round its garden.
const BLOOM_AISLE: i32 = 7;
/// Lawn kept clear behind the last row (inside the protected core).
const BACK_LAWN: i32 = 2;
/// The coast's line runs this far past the core (before the noise moves it).
const SHORE_LAWN: i32 = 8;
/// The coast draws back from its line by up to `SWELL_IN` (leaving three of
/// lawn past the core) and pushes out into headlands by up to `SWELL_OUT`.
const SWELL_IN: i32 = 5;
const SWELL_OUT: i32 = 8;
/// The main island's corners are rounded over this many blocks.
const CORNER: i32 = 18;
/// The beach: this wide at the avenues and facing the isle, up to `MAX_SAND` elsewhere.
const SAND: i32 = 2;
const MAX_SAND: i32 = 5;
/// Open water past the widest beach.
const WATER: i32 = 5;
/// Open water between the main island's sand and the Bloom isle's.
pub const CHANNEL: i32 = 5;
/// Bloom plots each side of the isle's path, per row.
const BLOOM_PER_SIDE: i32 = 3;
/// Lawn on the isle between its south shore and its first row's walkway.
const ISLE_FORE: i32 = 4;
/// The isle's outline: past its plots by this much, rounded over `ISLE_CORNER`,
/// and lobed out by up to `ISLE_SWELL`.
const ISLE_PAD: i32 = 6;
const ISLE_CORNER: i32 = 12;
const ISLE_SWELL: i32 = 6;
const ISLE_MAX_SAND: i32 = 3;

/// Seeds for the coast's noise (fixed: the same island every visit).
const SEED_COAST: u32 = 0xC0A5_7001;
const SEED_SAND: u32 = 0x5A4D_0002;
const SEED_ISLE: u32 = 0x151E_0003;

/// What lies at a column of the built area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    Land,
    Sand,
    Water,
}

/// The island's size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    /// Rows in each compass district.
    pub rows: i32,
    /// Rows on the Bloom isle (none: no isle).
    pub bloom_rows: i32,
}

/// The cells a layout covers: `x` and `z` ranges (inclusive).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    pub min_x: i32,
    pub max_x: i32,
    pub min_z: i32,
    pub max_z: i32,
}

/// A row's front distance.
fn row(i: i32) -> i32 {
    ROW0 + i * ROW_STEP
}

/// Plots in one row of a compass district (both sides of the avenue).
fn row_plots(d: i32) -> Vec<(i32, i32)> {
    // A plot's far cell stays inside the wedge (|x| <= d at its front).
    let per_side = (d - AISLE - (SLOT_W - 1)).div_euclid(SLOT_W + SLOT_GAP) + 1;
    sides(d, AISLE, per_side.max(0))
}

/// `(d, left edge x)` for `per_side` plots each side of the path, nearest first, right before left.
fn sides(d: i32, aisle: i32, per_side: i32) -> Vec<(i32, i32)> {
    (0..per_side)
        .flat_map(|k| {
            let near = aisle + k * (SLOT_W + SLOT_GAP);
            [(d, near), (d, -near - (SLOT_W - 1))]
        })
        .collect()
}

/// Rank of a ground, for where the main island's and the isle's overlap.
fn rank(g: Option<Ground>) -> u8 {
    match g {
        Some(Ground::Land) => 3,
        Some(Ground::Sand) => 2,
        Some(Ground::Water) => 1,
        None => 0,
    }
}

/// What a column is, given how far outside an outline it lies, how far the
/// coast swings there and how wide the beach is.
fn by_edge(out: f32, swell: f32, sand: f32) -> Ground {
    if out <= swell {
        Ground::Land
    } else if out <= swell + sand {
        Ground::Sand
    } else {
        Ground::Water
    }
}

impl Shape {
    /// The smallest island with a plot for `compass` trials in the fullest
    /// compass district and `bloom` on the Bloom isle.
    pub fn for_counts(compass: usize, bloom: usize) -> Shape {
        let mut rows = MIN_ROWS;
        while (Shape { rows, bloom_rows: 0 }).district_plots().len() < compass {
            rows += 1;
        }
        let per_row = (2 * BLOOM_PER_SIDE) as usize;
        Shape { rows, bloom_rows: bloom.div_ceil(per_row) as i32 }
    }

    /// The protected core: every plot and walkway, two blocks round the back
    /// of the last row (square distance, less its four empty corners).
    pub fn core_r(&self) -> i32 {
        row(self.rows - 1) + SLOT_D - 1 + BACK_LAWN
    }

    /// The coast's line (where the bridge leaves the main island).
    pub fn land_r(&self) -> i32 {
        self.core_r() + SHORE_LAWN
    }

    /// The beach's far edge where the bridge crosses it.
    pub fn sand_r(&self) -> i32 {
        self.land_r() + SAND
    }

    /// The main island's built area reaches this far (square distance).
    pub fn island_r(&self) -> i32 {
        self.land_r() + SWELL_OUT + MAX_SAND + WATER
    }

    /// The Bloom isle's first land row on the bridge's line (distance north).
    pub fn isle_near(&self) -> i32 {
        self.sand_r() + CHANNEL + SAND + 1
    }

    fn bloom_row(&self, i: i32) -> i32 {
        self.isle_near() + ISLE_FORE + 2 + i * ROW_STEP
    }

    /// The far cell of the isle's plots (and walkways) east and west.
    fn isle_plots_half(&self) -> i32 {
        BLOOM_AISLE + (BLOOM_PER_SIDE - 1) * (SLOT_W + SLOT_GAP) + SLOT_W
    }

    /// The isle's last plot row's back edge.
    fn isle_plots_far(&self) -> i32 {
        self.bloom_row(self.bloom_rows - 1) + SLOT_D - 1
    }

    /// The isle's outline (before its lobes): its far row and its half-width.
    pub fn isle_far(&self) -> i32 {
        self.isle_plots_far() + BACK_LAWN + ISLE_PAD
    }

    pub fn isle_half(&self) -> i32 {
        self.isle_plots_half() + ISLE_PAD
    }

    pub fn has_isle(&self) -> bool {
        self.bloom_rows > 0
    }

    /// The plots in each compass district, front row first, those nearest the
    /// avenue first: `(row distance, left edge x)` in the north frame.
    pub fn district_plots(&self) -> Vec<(i32, i32)> {
        (0..self.rows).flat_map(|i| row_plots(row(i))).collect()
    }

    /// The Bloom isle's plots, the same way (its rows face the bridge).
    pub fn bloom_plots(&self) -> Vec<(i32, i32)> {
        (0..self.bloom_rows).flat_map(|i| sides(self.bloom_row(i), BLOOM_AISLE, BLOOM_PER_SIDE)).collect()
    }

    /// The front row's distance on the isle (where its path meets the plots).
    pub fn isle_front_row(&self) -> i32 {
        self.bloom_row(0)
    }

    /// The isle's garden round its tree: half-width (`x`) and its rows (`d`).
    pub fn isle_garden(&self) -> (i32, (i32, i32)) {
        (BLOOM_AISLE - 2, (self.isle_front_row() - 1, self.isle_front_row() + SLOT_D + 1))
    }

    /// Is this column in the main island's protected core (always land)?
    pub fn in_core(&self, x: i32, z: i32) -> bool {
        let c = self.core_r();
        // No plot reaches the core's corners (`x` and `z` both past `c - 4`).
        super::ring(x, z) <= c && x.abs().min(z.abs()) <= c - 4
    }

    /// Is this column in the isle's protected core (its plots and walkways, one round)?
    fn in_isle_core(&self, x: i32, z: i32) -> bool {
        let d = -z;
        self.has_isle()
            && x.abs() <= self.isle_plots_half() + 1
            && (self.bloom_row(0) - 3..=self.isle_plots_far() + 1).contains(&d)
    }

    /// How far the coast swings from its line at a column (before it is held
    /// at the avenues): broad headlands and bays, with coves on them.
    fn swell_at(x: i32, z: i32) -> f32 {
        let big = ((smooth(SEED_COAST, x, z, 23) - 0.2) / 0.6).clamp(0.0, 1.0);
        let s = -(SWELL_IN as f32) + (SWELL_IN + SWELL_OUT) as f32 * big + wobble(SEED_COAST ^ 9, x, z) * 2.0;
        s.clamp(-(SWELL_IN as f32), SWELL_OUT as f32)
    }

    /// The beach's width at a column: two to five.
    fn sand_at(x: i32, z: i32) -> f32 {
        let wide = ((smooth(SEED_SAND, x, z, 9) - 0.3) * 2.0).clamp(0.0, 1.0);
        SAND as f32 + wide * (MAX_SAND - SAND) as f32
    }

    /// Swell and beach at a column. Facing the isle the coast stays within 2
    /// behind its line and the beach is narrow, so the channel is never
    /// narrower than at the bridge.
    fn coast_at(&self, x: i32, z: i32) -> (f32, f32) {
        let (swell, sand) = (Self::swell_at(x, z), Self::sand_at(x, z));
        if !self.has_isle() {
            return (swell, sand);
        }
        let w = ramp(-z - x.abs(), 0, 6);
        let back = (swell - 4.0).clamp(-2.0, 0.0);
        (swell + (back - swell) * w, sand + (SAND as f32 - sand) * w)
    }

    /// How far a column lies outside the main island's outline, how far the
    /// coast swings out (or in) there, and how wide the beach is. Across an
    /// avenue's end (four either side of its line) the coast and beach hold the
    /// value on the line itself, so the avenue meets a straight beach; on the
    /// bridge's line, facing the isle, they hold the line and the narrow beach.
    pub fn main_edge(&self, x: i32, z: i32) -> (f32, f32, f32) {
        let l = self.land_r();
        let out = outside(x, z, -l, l, -l, l, CORNER);
        let (ax, az) = if x.abs() <= z.abs() { (0, z) } else { (x, 0) };
        // On an avenue's line the coast draws back at most 2, so the avenue runs on past the core.
        let (s_line, d_line) = if self.has_isle() && -az > ax.abs() {
            (0.0, SAND as f32)
        } else {
            let (s, d) = self.coast_at(ax, az);
            (s.max(-2.0), d)
        };
        let (s_here, d_here) = self.coast_at(x, z);
        let f = ramp(x.abs().min(z.abs()), 4, 12);
        (out, s_line + (s_here - s_line) * f, d_line + (d_here - d_line) * f)
    }

    /// Where the avenue that runs out along `turns` quarter turns from north
    /// meets its beach (its last land row).
    pub fn axis_end(&self, turns: u8) -> i32 {
        let on = |d: i32| {
            let (x, z) = super::rot(turns, 0, -d);
            self.ground(x, z) == Some(Ground::Land)
        };
        (self.core_r()..=self.island_r()).take_while(|d| on(*d)).last().unwrap_or(self.core_r())
    }

    /// The same for the Bloom isle: lobes out on three sides; its south shore
    /// draws back in coves, but holds its line where the bridge lands.
    pub fn isle_edge(&self, x: i32, z: i32) -> (f32, f32, f32) {
        let d = -z;
        let h = self.isle_half();
        let out = outside(x, d, -h, h, self.isle_near(), self.isle_far(), ISLE_CORNER);
        let south = ramp(d - self.isle_near(), 1, 6);
        let lobe = ((smooth(SEED_ISLE, x, z, 13) - 0.2) * 1.5).clamp(0.0, 1.0);
        // The south shore draws back in coves (never at the bridge, never past the plots).
        let cove = (1.0 - south) * ramp(x.abs(), 6, 12) * smooth(SEED_ISLE ^ 5, x, z, 9) * 3.0;
        let swell = lobe * ISLE_SWELL as f32 * south - cove;
        let sand = SAND as f32 + smooth(SEED_ISLE ^ 1, x, z, 7) * (ISLE_MAX_SAND - SAND) as f32 * south;
        (out, swell, sand)
    }

    fn main_ground(&self, x: i32, z: i32) -> Ground {
        if self.in_core(x, z) {
            return Ground::Land;
        }
        let (out, swell, sand) = self.main_edge(x, z);
        by_edge(out, swell, sand)
    }

    fn isle_ground(&self, x: i32, z: i32) -> Option<Ground> {
        if !self.has_isle() {
            return None;
        }
        if self.in_isle_core(x, z) {
            return Some(Ground::Land);
        }
        let (out, swell, sand) = self.isle_edge(x, z);
        Some(by_edge(out, swell, sand))
    }

    /// What lies at this column, or `None` outside the built area.
    pub fn ground(&self, x: i32, z: i32) -> Option<Ground> {
        if !self.bounds().contains(x, z) {
            return None;
        }
        let main = Some(self.main_ground(x, z));
        let isle = self.isle_ground(x, z);
        if rank(isle) > rank(main) { isle } else { main }
    }

    /// Is this column on the isle's land?
    pub fn on_isle(&self, x: i32, z: i32) -> bool {
        self.bounds().contains(x, z) && self.isle_ground(x, z) == Some(Ground::Land)
    }

    pub fn bounds(&self) -> Bounds {
        let r = self.island_r();
        if !self.has_isle() {
            return Bounds { min_x: -r, max_x: r, min_z: -r, max_z: r };
        }
        let reach = ISLE_SWELL + ISLE_MAX_SAND + WATER;
        let half = r.max(self.isle_half() + reach);
        Bounds { min_x: -half, max_x: half, min_z: -(self.isle_far() + reach), max_z: r }
    }
}

impl Bounds {
    pub fn contains(&self, x: i32, z: i32) -> bool {
        (self.min_x..=self.max_x).contains(&x) && (self.min_z..=self.max_z).contains(&z)
    }
}
