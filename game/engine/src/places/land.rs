//! A Place's land, and what it asks (T §4.7). Pure.

use crate::biome::Biome;

use super::capacity::Gaps;
use super::state::{Rung, RungState};

/// A Place's land: decided once, at its scan cursor's first wrap, then never
/// changed. The saved value is the discriminant (255 = undecided, `None`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Land {
    Farmland = 0,
    Woodland = 1,
    Upland = 2,
    Village = 3,
    Stripped = 4,
    Mixed = 5,
}

impl Land {
    pub const fn code(self) -> u8 {
        self as u8
    }
    /// The saved byte of a land that may be undecided.
    pub const fn code_of(land: Option<Land>) -> u8 {
        match land {
            Some(l) => l as u8,
            None => 255,
        }
    }
    /// `Some(None)` for 255 (undecided), `None` for a byte that is no land.
    pub const fn from_code(code: u8) -> Option<Option<Land>> {
        match code {
            0 => Some(Some(Self::Farmland)),
            1 => Some(Some(Self::Woodland)),
            2 => Some(Some(Self::Upland)),
            3 => Some(Some(Self::Village)),
            4 => Some(Some(Self::Stripped)),
            5 => Some(Some(Self::Mixed)),
            255 => Some(None),
            _ => None,
        }
    }
}

/// The three biome groups the land table counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LandGroup {
    Farm,
    Wood,
    Upland,
}

/// The group a biome counts in; every other biome counts in none (T §4.7).
pub fn biome_group(biome: Biome) -> Option<LandGroup> {
    match biome {
        Biome::Plains | Biome::Savanna => Some(LandGroup::Farm),
        Biome::Forest | Biome::BirchForest | Biome::Taiga | Biome::Jungle => Some(LandGroup::Wood),
        Biome::Mountains => Some(LandGroup::Upland),
        _ => None,
    }
}

/// How many of a footprint's 81 columns fall in each group.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LandCounts {
    pub farm: u8,
    pub wood: u8,
    pub upland: u8,
}

impl LandCounts {
    pub fn add(&mut self, group: Option<LandGroup>) {
        match group {
            Some(LandGroup::Farm) => self.farm = self.farm.saturating_add(1),
            Some(LandGroup::Wood) => self.wood = self.wood.saturating_add(1),
            Some(LandGroup::Upland) => self.upland = self.upland.saturating_add(1),
            None => {}
        }
    }
}

/// A group holds a majority at this many of the 81 columns.
pub const MAJORITY: u8 = 41;
/// Stripped: the mean `eco` of the scanned columns, in permille, is below this.
pub const STRIPPED_BELOW: u32 = 250;

/// The land table: the first matching row decides (T §4.7). A footprint with no
/// scanned column has no mean, so is not Stripped.
pub fn decide_land(is_village: bool, mean_eco_permille: Option<u32>, counts: LandCounts) -> Land {
    if is_village {
        Land::Village
    } else if mean_eco_permille.is_some_and(|m| m < STRIPPED_BELOW) {
        Land::Stripped
    } else if counts.farm >= MAJORITY {
        Land::Farmland
    } else if counts.wood >= MAJORITY {
        Land::Woodland
    } else if counts.upland >= MAJORITY {
        Land::Upland
    } else {
        Land::Mixed
    }
}

/// A rung's land weight in quarters (0.5 = 2, 0.75 = 3, 1.0 = 4, 1.25 = 5).
/// Iron and Air are 1.0 everywhere, and so is a land not yet decided.
pub const fn land4(land: Option<Land>, rung: Rung) -> u64 {
    match (land, rung) {
        (Some(Land::Farmland), Rung::Food) => 3,
        (Some(Land::Farmland), Rung::Wood) => 5,
        (Some(Land::Woodland), Rung::Wood) => 2,
        (Some(Land::Woodland), Rung::Stone) => 5,
        (Some(Land::Upland), Rung::Food) => 5,
        (Some(Land::Upland), Rung::Stone) => 2,
        _ => 4,
    }
}

/// How many asks a Place keeps.
pub const MAX_ASKS: usize = 3;

/// The numbered asks (T §4.7). A block not yet in the build is never asked for:
/// one flag here, which the slice that builds it flips.
pub const ASK_IN_BUILD: [bool; 13] = [
    false, // 0 is "no ask"
    true, true, true, // 1 to 3: Life
    true, true, true, true, // 4 to 7: Food
    true, true, // 8, 9: Sawmill and grove (S3)
    true, // 10: Stone Mill (S3)
    true, // 11: Bloomery (S5)
    true, // 12: Gas Works (S8a)
];

/// The asks of each rung, in id order.
const RUNG_ASKS: [&[u8]; 5] = [&[4, 5, 6, 7], &[8, 9], &[10], &[11], &[12]];

pub(super) fn ask_holds(id: u8, quiet: bool, gaps: &Gaps) -> bool {
    match id {
        1 => quiet && gaps.eco_mean_permille < 450,
        2 => quiet && !gaps.commons_stone,
        3 => quiet && !gaps.shelf_filled,
        4 => gaps.crop_kinds < 4,
        5 => !gaps.kitchen,
        6 => gaps.animal_kinds < 3,
        7 => !gaps.feast,
        8 => gaps.working[Rung::Wood.index()] < 3,
        9 => gaps.grove < 3,
        10 => gaps.working[Rung::Stone.index()] < 3,
        11 => gaps.working[Rung::Iron.index()] < 3,
        12 => gaps.working[Rung::Air.index()] < 2,
        _ => false,
    }
}

/// What a Place asks, at most three, from the recount's own figures (T §4.7):
/// while quiet, the Life asks (1 to 3) first in id order; then the asks of the
/// lowest rung that is not Plentiful, in id order, and only while that rung's
/// supply `s` is below its `need_eff`. Asks whose block is not in the build are
/// never given. 0 is an empty slot.
pub fn asks(quiet: bool, gaps: &Gaps, rungs: &[RungState; 5], s: [u32; 5], need_eff: [u32; 5]) -> [u8; MAX_ASKS] {
    let mut out = [0u8; MAX_ASKS];
    let mut n = 0;
    let mut push = |id: u8| {
        if n < MAX_ASKS && ASK_IN_BUILD[usize::from(id)] && ask_holds(id, quiet, gaps) {
            out[n] = id;
            n += 1;
        }
    };
    if quiet {
        for id in 1..=3 {
            push(id);
        }
    }
    if let Some(r) = Rung::ALL.iter().find(|r| !rungs[r.index()].is_plentiful())
        && s[r.index()] < need_eff[r.index()]
    {
        for &id in RUNG_ASKS[r.index()] {
            push(id);
        }
    }
    out
}
