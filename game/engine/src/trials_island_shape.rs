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
//! island over a channel, its plots in rows either side of the bridge's path.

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
/// Lawn behind the last row, then sand, then water.
const BACK_LAWN: i32 = 2;
const SAND: i32 = 2;
const WATER: i32 = 4;
/// Open water between the main island's sand and the Bloom isle's.
pub const CHANNEL: i32 = 5;
/// Bloom plots each side of the isle's path, per row.
const BLOOM_PER_SIDE: i32 = 3;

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
    sides(d, per_side.max(0))
}

/// `(d, left edge x)` for `per_side` plots each side of the path, nearest first, right before left.
fn sides(d: i32, per_side: i32) -> Vec<(i32, i32)> {
    (0..per_side)
        .flat_map(|k| {
            let near = AISLE + k * (SLOT_W + SLOT_GAP);
            [(d, near), (d, -near - (SLOT_W - 1))]
        })
        .collect()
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

    /// The main island's land, sand and water edges (square distance).
    pub fn land_r(&self) -> i32 {
        row(self.rows - 1) + SLOT_D - 1 + BACK_LAWN
    }

    pub fn sand_r(&self) -> i32 {
        self.land_r() + SAND
    }

    pub fn island_r(&self) -> i32 {
        self.sand_r() + WATER
    }

    /// The Bloom isle's first land row (distance north of the centre).
    pub fn isle_near(&self) -> i32 {
        self.sand_r() + CHANNEL + SAND + 1
    }

    fn bloom_row(&self, i: i32) -> i32 {
        self.isle_near() + 2 + i * ROW_STEP
    }

    /// The isle's last land row.
    pub fn isle_far(&self) -> i32 {
        self.bloom_row(self.bloom_rows - 1) + SLOT_D - 1 + BACK_LAWN
    }

    /// The isle's land reaches this far east and west.
    pub fn isle_half(&self) -> i32 {
        AISLE + (BLOOM_PER_SIDE - 1) * (SLOT_W + SLOT_GAP) + SLOT_W + BACK_LAWN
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
        (0..self.bloom_rows).flat_map(|i| sides(self.bloom_row(i), BLOOM_PER_SIDE)).collect()
    }

    /// The front row's distance on the isle (where its path meets the plots).
    pub fn isle_front_row(&self) -> i32 {
        self.bloom_row(0)
    }

    /// What lies at this column, or `None` outside the built area.
    pub fn ground(&self, x: i32, z: i32) -> Option<Ground> {
        let by_edge = |e: i32| match e {
            0 => Some(Ground::Land),
            e if e <= SAND => Some(Ground::Sand),
            e if e <= SAND + WATER => Some(Ground::Water),
            _ => None,
        };
        let r = super::ring(x, z);
        let main = by_edge((r - self.land_r()).max(0));
        let isle = if self.has_isle() {
            let d = -z;
            let ex = (x.abs() - self.isle_half()).max(0);
            let ez = (self.isle_near() - d).max(d - self.isle_far()).max(0);
            by_edge(ex.max(ez))
        } else {
            None
        };
        let rank = |g: Option<Ground>| match g {
            Some(Ground::Land) => 3,
            Some(Ground::Sand) => 2,
            Some(Ground::Water) => 1,
            None => 0,
        };
        if rank(isle) > rank(main) { isle } else { main }
    }

    /// Is this column on the isle's land?
    pub fn on_isle(&self, x: i32, z: i32) -> bool {
        self.has_isle()
            && x.abs() <= self.isle_half()
            && (self.isle_near()..=self.isle_far()).contains(&-z)
    }

    pub fn bounds(&self) -> Bounds {
        let reach = SAND + WATER;
        let half = if self.has_isle() { self.island_r().max(self.isle_half() + reach) } else { self.island_r() };
        let north = if self.has_isle() { self.isle_far() + reach } else { self.island_r() };
        Bounds { min_x: -half, max_x: half, min_z: -north, max_z: self.island_r() }
    }
}

impl Bounds {
    pub fn contains(&self, x: i32, z: i32) -> bool {
        (self.min_x..=self.max_x).contains(&x) && (self.min_z..=self.max_z).contains(&z)
    }
}
