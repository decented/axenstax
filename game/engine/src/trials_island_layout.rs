//! The Trials island (Trials in Two Acts §C.3), laid out: pure. One function,
//! [`layout`], turns "which trials are open, which are hinted at" into every
//! block of the island's built area, the signs, and the doorways the flow
//! watches. No world, no GPU: `trials_island_build` writes the result into the
//! island world, `trials_island_flow` reads the doorways.
//!
//! The shape, on the flat floor (surface y 79), round spawn at the origin
//! (distance is the square distance, `max(|x|, |z|)`):
//!
//! - **Plaza** (0..=4): marble, four lanterns, a flush compass in the middle.
//! - **Inner lawn** (5..=8) with the clock corner's dioramas, the **running
//!   track** (9..=11) round it, with the clock corner's doorways straddling
//!   it, one on each side, and an outer lawn edge (12).
//! - **Four districts**, one per act-one shelf, each a wedge on the compass
//!   (Make north, Tend east, Tech south, Brave west). An avenue runs through
//!   each from the plaza to its beach, its signpost beside it, and its plots
//!   stand in rows either side of it facing the plaza (rows 8 apart from 15
//!   out), each doorway an arch in its district's manner
//!   (`trials_island_arch`).
//! - **The Bloom isle**, act two's shelf, across a short bridge at the end of
//!   the Make avenue: in sight from the plaza, its rows either side of the
//!   bridge's path, a garden at its heart.
//! - **Coast**: every plot the island has room for stands in a protected core
//!   that is always land; past it the coast is shaped (`trials_island_shape`,
//!   `trials_island_coast`): rounded, with headlands, bays, beaches of sand
//!   and shingle, knolls and rocks. The island world's flat floor is water
//!   (`"ground": "water"`), so beyond it is open sea; the land is laid as
//!   earth from the sea floor up, beaches as sandstone under their sand.
//! - **Scenery** (`trials_island_scenery`) on the open lawn, in each
//!   district's manner, never on a plot (open or not), a walkway or a route.
//!
//! The island grows with the trials (`trials_island_shape`): every district
//! takes as many rows as the fullest needs, so a new trial always has a plot.
//! Every trial has a FIXED plot, whatever is unlocked, so a doorway never
//! moves when another trial unlocks (the Bloom isle, as a whole, moves out
//! with the shore when the compass rows grow; a doorway's return spot is read
//! afresh on every visit, `trials_island_flow`); a plot is a doorway (open), a roped-off plot with a hint sign (one of
//! the next unlocks) or plain grass (hidden: nothing says how many there are).
//! The layout covers the whole built area, air included, so writing it again
//! changes nothing, and a plot that has since unlocked is rebuilt as a doorway.

use crate::block::{self, BlockId};
use crate::meta::Facing;

/// The flat floor's surface (`World::generate_flat_column`).
pub const GROUND_Y: i32 = 79;
/// How deep the island world's sea is (`trials-island.json`'s `water_depth`):
/// water from `GROUND_Y - SEA_DEPTH + 1` up to the floor, over a sand sea floor.
pub const SEA_DEPTH: i32 = 8;
/// Lowest and highest rows the layout writes. The lowest is the sea's lowest
/// water row, so the land, its beaches, rocks and bridge footings stand on the
/// sea floor and nothing hangs over open water (review 2, N12).
pub const MIN_Y: i32 = GROUND_Y - SEA_DEPTH + 1;
pub const MAX_Y: i32 = GROUND_Y + 10;
/// A cell the layout leaves as it is (below the floor, away from the water).
pub const KEEP: BlockId = BlockId::MAX;

/// Biggest diorama footprint a plot holds: 5 deep, 2 wide.
const DIO_LONG: i32 = 5;
const DIO_SHORT: i32 = 2;

/// Where a trial stands on the island.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum District {
    Make,
    Tend,
    Tech,
    Brave,
    /// Act two's shelf, on its own isle north over the water.
    Bloom,
    /// The clock corner: the doorways on the running track.
    Clock,
}

impl District {
    /// The four districts on the compass, in turn order.
    pub const COMPASS: [District; 4] = [District::Make, District::Tend, District::Tech, District::Brave];

    /// Quarter turns from north (Make north, Tend east, Tech south, Brave west;
    /// the Bloom isle lies north, beyond Make).
    fn turns(self) -> u8 {
        match self {
            District::Make | District::Clock | District::Bloom => 0,
            District::Tend => 1,
            District::Tech => 2,
            District::Brave => 3,
        }
    }

    /// The shelf's colour, as a block (plinths, edges).
    pub fn colour(self) -> BlockId {
        match self {
            District::Make => block::WALLPAPER_ORANGE,
            District::Tend => block::WALLPAPER_GREEN,
            District::Tech => block::WALLPAPER_YELLOW,
            District::Brave => block::WALLPAPER_PURPLE,
            District::Bloom => block::WALLPAPER_PINK,
            District::Clock => block::WALLPAPER_RED,
        }
    }

    fn lantern(self) -> BlockId {
        match self {
            District::Make => block::PAPER_LANTERN_ORANGE,
            District::Tend => block::PAPER_LANTERN_GREEN,
            District::Tech => block::PAPER_LANTERN_YELLOW,
            District::Brave => block::PAPER_LANTERN_PURPLE,
            District::Bloom => block::PAPER_LANTERN_PINK,
            District::Clock => block::PAPER_LANTERN_RED,
        }
    }

    /// The shelf's banner (its emblem beside each doorway's sign).
    fn banner(self) -> BlockId {
        match self {
            District::Make => block::BANNER_ORANGE,
            District::Tend => block::BANNER_GREEN,
            District::Tech => block::BANNER_YELLOW,
            District::Brave => block::BANNER_PURPLE,
            District::Bloom => block::BANNER_PINK,
            District::Clock => block::BANNER_RED,
        }
    }

    fn signpost(self) -> &'static str {
        match self {
            District::Make => "Make\nThis way, north",
            District::Tend => "Tend\nThis way, east",
            District::Tech => "Tech\nThis way, south",
            District::Brave => "Brave\nThis way, west",
            District::Bloom => "Bloom\nOver the bridge, north",
            District::Clock => "Against the clock\nThe doorways on the track",
        }
    }
}

/// What a trial's plot shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SlotState {
    /// Not unlocked and not next: plain grass.
    Hidden,
    /// One of the next unlocks: a roped-off plot with this hint on a sign.
    Hint(String),
    /// Unlocked: a doorway with its diorama and a sign with this title.
    Open { title: String },
}

/// One trial, as the layout needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotInput {
    pub token: &'static str,
    pub district: District,
    pub state: SlotState,
    /// The card diorama, `([x, y, z], block)`, any origin (normalised here).
    pub diorama: Vec<([i32; 3], BlockId)>,
}

/// A doorway the flow watches. Cells are feet cells (y `GROUND_Y + 1`).
#[derive(Clone, Debug, PartialEq)]
pub struct Doorway {
    pub token: &'static str,
    /// Stepping into one of these cells opens the hero card.
    pub open_min: [i32; 2],
    pub open_max: [i32; 2],
    /// The card stays open while the feet stay in these cells.
    pub zone_min: [i32; 2],
    pub zone_max: [i32; 2],
    /// Where a player coming back from this trial stands, facing the arch.
    pub return_pos: [f32; 3],
    pub return_yaw: f32,
    /// The postcard's wall exhibit: anchor cell and facing (exhibit yaw).
    pub exhibit_at: [i32; 3],
    pub exhibit_yaw: f32,
}

impl Doorway {
    fn contains(min: [i32; 2], max: [i32; 2], pos: [f32; 3]) -> bool {
        let (x, z) = (pos[0].floor() as i32, pos[2].floor() as i32);
        let y = pos[1].floor() as i32;
        (GROUND_Y + 1..=GROUND_Y + 2).contains(&y)
            && (min[0]..=max[0]).contains(&x)
            && (min[1]..=max[1]).contains(&z)
    }

    /// Are these feet in the arch's opening?
    pub fn opens_at(&self, pos: [f32; 3]) -> bool {
        Self::contains(self.open_min, self.open_max, pos)
    }

    /// Are these feet still on the doorway's plinth?
    pub fn holds(&self, pos: [f32; 3]) -> bool {
        Self::contains(self.zone_min, self.zone_max, pos)
    }
}

/// A sign to stand, with its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignSpot {
    pub pos: [i32; 3],
    pub text: String,
    pub facing: Facing,
}

/// The whole island.
#[derive(Clone, Debug, PartialEq)]
pub struct IslandLayout {
    cells: Vec<BlockId>,
    /// How big the island is (it grows with the trials).
    pub shape: Shape,
    bounds: Bounds,
    pub doorways: Vec<Doorway>,
    pub signs: Vec<SignSpot>,
    /// Each plot's and doorway's own cells (arch, plinth, diorama, sign), by token.
    pub footprints: Vec<(&'static str, Vec<[i32; 3]>)>,
}

/// A cell's place in a grid over `b` (none outside it).
fn index(b: &Bounds, x: i32, y: i32, z: i32) -> Option<usize> {
    let inside = b.contains(x, z) && (MIN_Y..=MAX_Y).contains(&y);
    let (w, d) = (b.max_x - b.min_x + 1, b.max_z - b.min_z + 1);
    inside.then(|| (((y - MIN_Y) * d + (z - b.min_z)) * w + (x - b.min_x)) as usize)
}

/// Square distance from spawn.
pub fn ring(x: i32, z: i32) -> i32 {
    x.abs().max(z.abs())
}

/// Where a fresh visit starts: the middle of the plaza, facing north.
pub const SPAWN: [f32; 3] = [0.5, (GROUND_Y + 1) as f32, 0.5];

impl IslandLayout {
    /// What the layout puts at a cell ([`KEEP`] outside the built area).
    pub fn block_at(&self, x: i32, y: i32, z: i32) -> BlockId {
        index(&self.bounds, x, y, z).map_or(KEEP, |i| self.cells[i])
    }

    /// What lies at this column (land, sand or water), `None` off the island.
    pub fn ground(&self, x: i32, z: i32) -> Option<Ground> {
        self.shape.ground(x, z)
    }

    /// May a block aimed at in this column not be broken or built on? The
    /// built area, and the ring just outside it (a block placed against a cell
    /// there could land on the island).
    pub fn is_protected(&self, x: i32, z: i32) -> bool {
        (-1..=1).any(|dz| (-1..=1).any(|dx| self.ground(x + dx, z + dz).is_some()))
    }

    /// Every cell the layout writes in one chunk column, `((x, y, z), block)`.
    pub fn column_cells(&self, cx: i32, cz: i32, chunk: i32) -> Vec<((i32, i32, i32), BlockId)> {
        let mut out = Vec::new();
        for z in cz * chunk..(cz + 1) * chunk {
            for x in cx * chunk..(cx + 1) * chunk {
                for y in MIN_Y..=MAX_Y {
                    let b = self.block_at(x, y, z);
                    if b != KEEP {
                        out.push(((x, y, z), b));
                    }
                }
            }
        }
        out
    }

    /// The chunk columns the island covers.
    pub fn columns(&self, chunk: i32) -> Vec<(i32, i32)> {
        let b = self.bounds;
        let (x0, x1) = (b.min_x.div_euclid(chunk), b.max_x.div_euclid(chunk));
        let (z0, z1) = (b.min_z.div_euclid(chunk), b.max_z.div_euclid(chunk));
        (z0..=z1).flat_map(|cz| (x0..=x1).map(move |cx| (cx, cz))).collect()
    }

    pub fn doorway(&self, token: &str) -> Option<&Doorway> {
        self.doorways.iter().find(|d| d.token == token)
    }

    /// The doorway whose opening these feet stand in.
    pub fn doorway_opening_at(&self, pos: [f32; 3]) -> Option<&Doorway> {
        self.doorways.iter().find(|d| d.opens_at(pos))
    }
}

/// Blocks a diorama stands on rather than shows: they say little from the path.
fn plain(b: BlockId) -> bool {
    [
        block::AIR, block::GRASS, block::DIRT, block::STONE, block::SAND, block::SANDSTONE, block::GRAVEL,
        block::WATER, block::GLASS, block::TILLED_SOIL, block::COBBLESTONE, block::MARBLE,
    ]
    .contains(&b)
}

/// How many cells a diorama runs along its long axis (at most a plot's `DIO_LONG`).
fn diorama_len(cells: &[([i32; 3], BlockId)]) -> i32 {
    let xs = cells.iter().map(|(p, _)| p[0]);
    match (xs.clone().min(), xs.max()) {
        (Some(lo), Some(hi)) => (hi - lo + 1).clamp(1, DIO_LONG),
        _ => 1,
    }
}

/// Does the diorama's start (its first two long cells) show more than its far
/// end? Its subject should face the walkway; taller things count for more.
fn facing_front(cells: &[([i32; 3], BlockId)]) -> bool {
    let Some(lo) = cells.iter().map(|(p, _)| p[0]).min() else { return true };
    let ylo = cells.iter().map(|(p, _)| p[1]).min().unwrap_or(0);
    let len = diorama_len(cells);
    let weight = |pick: &dyn Fn(i32) -> bool| -> i32 {
        cells.iter().filter(|(p, b)| pick(p[0] - lo) && !plain(*b)).map(|(p, _)| 1 + (p[1] - ylo)).sum()
    };
    weight(&|dx| dx < 2) >= weight(&|dx| dx >= len - 2 && dx < len)
}

/// One plot, its front row at distance `d`, left edge `x0` (north frame);
/// its walkway is laid only where `walk` allows (its district's ground).
fn district_slot(f: &mut Frame<'_>, district: District, slot: &SlotInput, d: i32, x0: i32, walk: &dyn Fn(i32, i32) -> bool) {
    // north-frame cell of plot cell (u along the row, v deep).
    let at = |u: i32, v: i32| (x0 + u, -(d + v));
    let walkway = |f: &mut Frame<'_>| {
        for u in -1..=SLOT_W {
            for v in -2..=-1 {
                let (x, z) = at(u, v);
                if walk(x, z) {
                    f.set(x, GROUND_Y, z, if v == -2 { district.colour() } else { block::SANDSTONE });
                }
            }
        }
    };
    match &slot.state {
        SlotState::Hidden => {}
        SlotState::Hint(text) => {
            walkway(f);
            for u in 0..SLOT_W {
                for v in 1..SLOT_D {
                    let edge = u == 0 || u == SLOT_W - 1 || v == 1 || v == SLOT_D - 1;
                    if edge && (u + v) % 2 == 1 {
                        let (x, z) = at(u, v);
                        f.own(x, GROUND_Y + 1, z, block::FENCE_POST);
                    }
                }
            }
            let (x, z) = at(3, 0);
            f.sign(x, z, text.clone(), (0, 1));
        }
        SlotState::Open { title } => {
            walkway(f);
            arch::district_arch(f, district, &at);
            // The diorama beside the arch: its long axis runs back (v), short
            // along the row, its busier end towards the walkway.
            let (start, long, short) = if facing_front(&slot.diorama) {
                (at(6, 1), (0, -1), (1, 0))
            } else {
                (at(7, diorama_len(&slot.diorama)), (0, 1), (-1, 0))
            };
            f.diorama(&slot.diorama, start, long, short);
            let (x, z) = at(5, 1);
            f.sign(x, z, title.clone(), (0, 1));
            let (x, z) = at(5, 2);
            arch::emblem(f, district, x, z);
            let (open_min, open_max) = f.rect(at(1, 2), at(3, 2));
            let (zone_min, zone_max) = f.rect(at(0, 1), at(4, 3));
            let (rx, rz) = at(2, -2);
            let (ex, ez) = at(2, 1);
            let (ewx, ewz) = f.world(ex, ez);
            let (fx, fz) = rot(f.turns, 0, -1);
            let (nx, nz) = rot(f.turns, 0, 1);
            f.g.doorways.push(Doorway {
                token: slot.token,
                open_min,
                open_max,
                zone_min,
                zone_max,
                return_pos: f.centre(rx, rz),
                return_yaw: look_yaw(fx, fz),
                exhibit_at: [ewx, GROUND_Y + 5, ewz],
                exhibit_yaw: normal_yaw(nx, nz),
            });
        }
    }
}

/// One clock-corner doorway, straddling the north side of the track (rotated
/// for the others), its diorama on the inner lawn beside it.
fn clock_slot(f: &mut Frame<'_>, slot: &SlotInput) {
    let SlotState::Open { title } = &slot.state else { return };
    const X: i32 = 6;
    let (outer, inner) = (-(TRACK.1 + 1), -(TRACK.0 - 1));
    arch::clock_arch(f, &|k, _| (X, outer + k));
    f.diorama(&slot.diorama, (X - 3, inner + 1), (1, 0), (0, 1));
    f.sign(X + 2, inner + 1, title.clone(), (0, 1));
    arch::emblem(f, District::Clock, X + 2, inner + 2);
    let (open_min, open_max) = f.rect((X, -TRACK.1), (X, -TRACK.0));
    let (zone_min, zone_max) = f.rect((X - 1, -TRACK.1), (X + 1, -TRACK.0));
    let (ex, ez) = f.world(X - 1, -(TRACK.0 + 1));
    let (fx, fz) = rot(f.turns, 1, 0);
    let (nx, nz) = rot(f.turns, -1, 0);
    f.g.doorways.push(Doorway {
        token: slot.token,
        open_min,
        open_max,
        zone_min,
        zone_max,
        return_pos: f.centre(X - 4, -(TRACK.0 + 1)),
        return_yaw: look_yaw(fx, fz),
        exhibit_at: [ex, GROUND_Y + 5, ez],
        exhibit_yaw: normal_yaw(nx, nz),
    });
}

/// Lay out the island for these trials (in `TRIAL_ORDER` order: each
/// district's plots are taken in that order, so a trial's plot never moves).
pub fn layout(slots: &[SlotInput]) -> IslandLayout {
    let count = |d: District| slots.iter().filter(|s| s.district == d).count();
    let fullest = District::COMPASS.into_iter().map(count).max().unwrap_or(0);
    let shape = Shape::for_counts(fullest, count(District::Bloom));
    let bounds = shape.bounds();
    let cells = index(&bounds, bounds.max_x, MAX_Y, bounds.max_z).map_or(0, |i| i + 1);
    let mut g = Grid { bounds, cells: vec![KEEP; cells], signs: Vec::new(), doorways: Vec::new(), footprints: Vec::new() };
    ground::base(&mut g, &shape);
    let shown = |d: District| slots.iter().any(|s| s.district == d && s.state != SlotState::Hidden);
    let bloom_open = shape.has_isle() && shown(District::Bloom);
    let plots = shape.district_plots();
    for district in District::COMPASS {
        let mut f = g.frame(district.turns());
        let bridge_head = district == District::Make && bloom_open;
        if shown(district) || bridge_head {
            let lantern = if bridge_head { District::Bloom.lantern() } else { district.lantern() };
            ground::avenue(&mut f, district, lantern, &shape);
        }
        // Beside the avenue, clear of the view down it.
        f.sign(-3, -6, district.signpost().to_string(), (0, 1));
        f.finish(SHARED);
        let walk = |x: i32, z: i32| x.abs() < -z && ring(x, z) <= shape.land_r();
        let mine = slots.iter().filter(|s| s.district == district);
        for (slot, (d, x0)) in mine.zip(plots.iter().copied()) {
            let mut f = g.frame(district.turns());
            district_slot(&mut f, district, slot, d, x0, &walk);
            f.finish(slot.token);
        }
    }
    if shape.has_isle() {
        let mut f = g.frame(0);
        if bloom_open {
            ground::bridge(&mut f, &shape);
            f.sign(-3, -(TRACK.1 + 1), District::Bloom.signpost().to_string(), (0, 1));
            f.own(-4, GROUND_Y + 1, -(TRACK.1 + 1), block::FIELD_POPPY);
        }
        ground::isle_garden(&mut f, &shape);
        f.finish(SHARED);
        let walk = |x: i32, z: i32| shape.on_isle(x, z);
        let mine = slots.iter().filter(|s| s.district == District::Bloom);
        for (slot, (d, x0)) in mine.zip(shape.bloom_plots()) {
            let mut f = g.frame(0);
            district_slot(&mut f, District::Bloom, slot, d, x0, &walk);
            f.finish(slot.token);
        }
    }
    for (i, slot) in slots.iter().filter(|s| s.district == District::Clock).take(CLOCK_DOORWAYS).enumerate() {
        let mut f = g.frame(i as u8);
        clock_slot(&mut f, slot);
        f.finish(slot.token);
    }
    // At the track's edge, where the avenue crosses it.
    let mut f = g.frame(0);
    f.sign(3, -(TRACK.0 - 1), District::Clock.signpost().to_string(), (0, 1));
    f.finish(SHARED);
    let mask = scenery::Mask::new(&shape);
    scenery::dress(&mut g, &shape, &mask);
    ground::flowers(&mut g, &shape, &|x, z| mask.blocked(x, z));
    IslandLayout { cells: g.cells, shape, bounds, doorways: g.doorways, signs: g.signs, footprints: g.footprints }
}

/// The footprint name of the island's shared works (signposts, lamps, the bridge, the tree).
pub const SHARED: &str = "island";

/// The clock corner's doorways: one on each side of the track. The corner does
/// not grow with the trials, as the districts do: a fifth race-shelf trial
/// would get no doorway, so `trials_lint::every_clock_trial_has_a_doorway_on_the_island`
/// fails first, naming the fix (another shelf, or a second ring here).
pub const CLOCK_DOORWAYS: usize = 4;

#[path = "trials_island_frame.rs"]
mod frame;
use frame::{look_yaw, normal_yaw, rot, Frame, Grid};

#[path = "trials_island_shape.rs"]
mod shape;
pub use shape::{Bounds, Ground, Shape, SLOT_W, TRACK};
#[cfg(test)]
use shape::PLAZA_R;
use shape::SLOT_D;

#[path = "trials_island_ground.rs"]
mod ground;

#[path = "trials_island_coast.rs"]
mod coast;

#[path = "trials_island_arch.rs"]
mod arch;

#[path = "trials_island_scenery.rs"]
mod scenery;

#[path = "trials_island_scenes.rs"]
mod scenes;

#[cfg(test)]
#[path = "trials_island_layout_tests.rs"]
mod tests;
