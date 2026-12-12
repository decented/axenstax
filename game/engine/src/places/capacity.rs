//! What gives a Place capacity (T §5, §5.1, §5.6). Pure: written over plain
//! inputs (the per-column counts and marks a scan recorded, and counts the
//! authority hands in), never the world.

use super::state::{Column, Rung, MARK_FEAST, MARK_KITCHEN};

/// `blight::CropKind` indices of the four food crops: Wheat, Carrot, Potato, Corn.
pub const FOOD_CROPS: [usize; 4] = [0, 1, 2, 3];
/// A kind counts when the place holds this many cells of it.
pub const CROP_KIND_CELLS: u32 = 16;
/// A scan saves each kind's per-column count as at most this.
pub const CROP_SAVE_CAP: u32 = 16;

/// The most capacity the place can supply, even with every condition met.
/// The Hearth uses this to distinguish a slow tide from a missing ingredient.
pub fn ceiling(rung: Rung) -> u16 {
    match rung {
        Rung::Food => 2 * FOOD_CROPS.len() as u16 + 3 + 2 + 2,
        Rung::Wood => wood(3, 0x7f).0,
        Rung::Stone => stone(3),
        Rung::Iron => iron(3),
        Rung::Air => air(2),
    }
}

/// The figures an ask condition reads (T §4.7, §5.6).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gaps {
    pub crop_kinds: u8,
    pub animal_kinds: u8,
    pub kitchen: bool,
    pub feast: bool,
    /// Working machines per rung (index 0, Food, is unused).
    pub working: [u8; 5],
    /// The grove term (§5.2).
    pub grove: u8,
    /// Mean `eco` of the scanned columns, in permille (0 when none scanned).
    pub eco_mean_permille: u32,
    pub commons_stone: bool,
    /// Some Commons Shelf in the place has a fill above 63.
    pub shelf_filled: bool,
}

/// What the authority reads at a recount that the saved columns do not hold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CountReads {
    /// Animal kinds (cow, sheep, pig, chicken) with at least 2 living in the place.
    pub animal_kinds: u8,
    pub sawmills: u8,
    /// The working Sawmills' grove masks, ORed together.
    pub grove_mask: u8,
    pub stone_mills: u8,
    pub bloomeries: u8,
    pub gas_works: u8,
    /// At least one machine counted through its stock after its output window expired.
    pub stocked: bool,
    pub commons_stone: bool,
    pub shelf_filled: bool,
}

/// A column's crop count as a scan saves it: counted in `u32`, kept as at most 16.
pub fn saved_crop_count(count: u32) -> u8 {
    count.min(CROP_SAVE_CAP) as u8
}

/// What the Food recount found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FoodCount {
    pub capacity: u16,
    pub crop_kinds: u8,
    pub kitchen: bool,
    pub feast: bool,
}

/// Food capacity (T §5.1): `+2` per food crop kind with at least 16 cells (cap 4
/// kinds), `+1` per animal kind with 2 or more (cap `+3`), `+2` for a kitchen
/// mark and `+2` for a Feast mark. At most 15. The kinds are summed over the
/// columns in `u32`; only the four food kinds are read.
pub fn food(columns: &[Column], animal_kinds: u8) -> FoodCount {
    let crop_kinds = FOOD_CROPS
        .iter()
        .filter(|&&k| columns.iter().map(|c| u32::from(c.crops[k])).sum::<u32>() >= CROP_KIND_CELLS)
        .count()
        .min(4) as u8;
    let kitchen = columns.iter().any(|c| c.marks & MARK_KITCHEN != 0);
    let feast = columns.iter().any(|c| c.marks & MARK_FEAST != 0);
    let capacity = 2 * u16::from(crop_kinds)
        + u16::from(animal_kinds.min(3))
        + if kitchen { 2 } else { 0 }
        + if feast { 2 } else { 0 };
    FoodCount { capacity, crop_kinds, kitchen, feast }
}

/// Wood (T §5.2): `+2` per working Sawmill (cap 3) plus the grove term, the
/// species of the ORed masks, cap `+3`. Returns the capacity and the grove term.
pub fn wood(sawmills: u8, grove_mask: u8) -> (u16, u8) {
    let grove = (grove_mask & 0x7f).count_ones().min(3) as u8;
    (2 * u16::from(sawmills.min(3)) + u16::from(grove), grove)
}

/// Stone (T §5.3): `+3` per working Stone Mill, cap 3.
pub fn stone(mills: u8) -> u16 {
    3 * u16::from(mills.min(3))
}

/// Iron (T §5.4): `+3` per working Bloomery, cap 3.
pub fn iron(bloomeries: u8) -> u16 {
    3 * u16::from(bloomeries.min(3))
}

/// Air (T §5.5): `+3` per working Gas Works, cap 2.
pub fn air(works: u8) -> u16 {
    3 * u16::from(works.min(2))
}

/// `places::capacity::count` over a Place's scanned columns (T §5.6): the five
/// capacities and the gaps the asks read.
pub fn count(columns: &[Column], reads: &CountReads) -> ([u16; 5], Gaps) {
    let f = food(columns, reads.animal_kinds);
    let (w, grove) = wood(reads.sawmills, reads.grove_mask);
    let mut capacity = [0u16; 5];
    capacity[Rung::Food.index()] = f.capacity;
    capacity[Rung::Wood.index()] = w;
    capacity[Rung::Stone.index()] = stone(reads.stone_mills);
    capacity[Rung::Iron.index()] = iron(reads.bloomeries);
    capacity[Rung::Air.index()] = air(reads.gas_works);
    let mut working = [0u8; 5];
    working[Rung::Wood.index()] = reads.sawmills;
    working[Rung::Stone.index()] = reads.stone_mills;
    working[Rung::Iron.index()] = reads.bloomeries;
    working[Rung::Air.index()] = reads.gas_works;
    let scanned: Vec<&Column> = columns.iter().filter(|c| c.scanned()).collect();
    let eco_mean_permille = if scanned.is_empty() {
        0
    } else {
        scanned.iter().map(|c| u32::from(c.eco) * 4).sum::<u32>() / scanned.len() as u32
    };
    let gaps = Gaps {
        crop_kinds: f.crop_kinds,
        animal_kinds: reads.animal_kinds,
        kitchen: f.kitchen,
        feast: f.feast,
        working,
        grove,
        eco_mean_permille,
        commons_stone: reads.commons_stone,
        shelf_filled: reads.shelf_filled,
    };
    (capacity, gaps)
}
