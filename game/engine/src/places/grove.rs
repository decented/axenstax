//! The Sawmill's trees (Tier 3 spec §5.2): what a mill may fell, which tree it takes and the
//! grove it records at each beat.
//!
//! A mill reaches the trunks rooted within [`REACH`] blocks of it horizontally (a 13 x 13 column
//! square centred on it), in loaded chunks only. A **grown tree** is a root log (a log whose cell
//! below satisfies `block::sapling_soil`), the run of logs of the same species above it, and every
//! log of that species joined to that run face to face: at most [`MAX_TREE_CELLS`] cells and at most
//! [`MAX_TREE_HEIGHT`] blocks above the root, every cell natural (not placed, no free provenance),
//! in a loaded column, and inside the area the mill may reach. A tree that fails any of it is left
//! standing whole. Everything here reads the world and writes nothing; `mill.rs` fells.

use std::collections::{BTreeSet, VecDeque};

use super::state::{Cell, PlaceKey};
use super::works::place_key_at;
use crate::authorship::AuthorKey;
use crate::block::{self, WoodSpecies};
use crate::world::{World, WORLD_HEIGHT};

/// A mill reaches trunks rooted this far from it, on each horizontal axis (a 13 x 13 square).
pub const REACH: i32 = 6;
/// A grown tree has at most this many cells.
pub const MAX_TREE_CELLS: usize = 64;
/// A grown tree reaches at most this many blocks above its root.
pub const MAX_TREE_HEIGHT: i32 = 32;
/// A species is in the grove with at least this many saplings or grown trees in reach.
pub const GROVE_MIN: u32 = 4;

/// Where a mill may reach: its own cell, its recorded author and the Place it stands in.
pub struct Reach {
    pub mill: Cell,
    author: Option<AuthorKey>,
    place: Option<PlaceKey>,
}

impl Reach {
    /// The reach of the mill at `mill`: its recorded author (`None` for a mill nobody placed, or a
    /// Plan built with no starter) and its Place (`None` outside every standing Place).
    pub fn of(world: &World, mill: Cell) -> Self {
        Self {
            mill,
            author: world.author_at(mill.0, mill.1, mill.2).cloned(),
            place: place_key_at(world, mill.0, mill.2),
        }
    }

    /// May the mill reach the cell `(x, y, z)`? The same Place as the mill (the answer is an
    /// `Option`, so "no Place" matches "no Place"; no mill reaches across a Place's edge); never in a
    /// Plot that is not its author's, and a mill with no recorded author fells no cell inside any
    /// Plot; and never a cell `World::commons_protects` would refuse (every cell a mill fells is
    /// natural, and that check is false for an authorless cell, so it can never refuse a felling
    /// today: it stays as a guard).
    fn allows(&self, world: &World, (x, y, z): Cell) -> bool {
        // A recount temporarily takes the Place table out of the world. A known
        // standing footprint is sufficient because two Places never overlap.
        self.place.map_or_else(|| place_key_at(world, x, z).is_none(), |key| {
            key.contains_column(PlaceKey::column_of(x), PlaceKey::column_of(z))
        })
            && !match &self.author {
                Some(key) => crate::plot::is_in_plot_foreign_to_author(&world.plots, x, z, key),
                None => world.plots.iter().any(|p| p.contains_column(x, z)),
            }
            && !world.commons_protects(x, y, z, self.author.as_ref())
    }
}

/// One grown tree a mill may fell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tree {
    pub root: Cell,
    pub species: WoodSpecies,
    /// Every log of the tree, in cell order.
    pub cells: Vec<Cell>,
}

/// What a mill sees in its reach: the grown trees in the order it would take them (nearest the mill
/// by squared horizontal distance, ties by lower x, then lower z, then lower y), and its grove.
pub struct Sight {
    pub trees: Vec<Tree>,
    /// Bit `i` set: the species at position `i` of `block::ALL_WOOD_SPECIES` has at least
    /// [`GROVE_MIN`] saplings or grown trees in reach.
    pub grove: u8,
}

/// The bit of `species`: its position in `block::ALL_WOOD_SPECIES`.
pub fn species_bit(species: WoodSpecies) -> u8 {
    let at = block::ALL_WOOD_SPECIES.iter().position(|s| *s == species).unwrap_or(0);
    1u8 << at
}

/// May a mill at `mill` bring down the leaf at `cell` (T §5.2)? The cell must still hold a natural
/// leaf (not placed, no free provenance), in the same Place as the mill and outside any Plot the mill
/// may not fell in: the felling rules, asked again when the leaf is removed.
pub fn may_decay_leaf(world: &World, mill: Cell, cell: Cell) -> bool {
    block::is_any_leaves(world.get_block(cell.0, cell.1, cell.2))
        && !world.is_placed(cell.0, cell.1, cell.2)
        && !world.is_free_cell(cell.0, cell.1, cell.2)
        && Reach::of(world, mill).allows(world, cell)
}

/// The grown tree rooted at `root`, if it is one the mill's reach allows.
pub fn grown_tree(world: &World, reach: &Reach, root: Cell) -> Option<Tree> {
    let species = block::species_for_log(world.get_block(root.0, root.1, root.2))?;
    if root.1 < 1 || !block::sapling_soil(world.get_block(root.0, root.1 - 1, root.2)) {
        return None;
    }
    let is_log = |c: Cell| block::species_for_log(world.get_block(c.0, c.1, c.2)) == Some(species);
    // The run of logs of this species straight up from the root.
    let mut seen: BTreeSet<Cell> = BTreeSet::new();
    let mut queue: VecDeque<Cell> = VecDeque::new();
    let mut y = root.1;
    while y < WORLD_HEIGHT && is_log((root.0, y, root.2)) {
        let c = (root.0, y, root.2);
        seen.insert(c);
        queue.push_back(c);
        y += 1;
    }
    // Then every log of the species joined to it face to face.
    while let Some(c) = queue.pop_front() {
        if seen.len() > MAX_TREE_CELLS || c.1 - root.1 > MAX_TREE_HEIGHT {
            return None;
        }
        // A cell must be seen to be judged: one in a column that is not loaded is unknown, and a
        // tree that touches it is left standing whole.
        if !world.is_column_present_at(c.0, c.2) || world.is_placed(c.0, c.1, c.2) || world.is_free_cell(c.0, c.1, c.2) || !reach.allows(world, c) {
            return None;
        }
        for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
            let n = (c.0 + dx, c.1 + dy, c.2 + dz);
            if !(0..WORLD_HEIGHT).contains(&n.1) || seen.contains(&n) {
                continue;
            }
            if !world.is_column_present_at(n.0, n.2) {
                return None;
            }
            if is_log(n) {
                seen.insert(n);
                queue.push_back(n);
            }
        }
    }
    if seen.len() > MAX_TREE_CELLS {
        return None;
    }
    Some(Tree { root, species, cells: seen.into_iter().collect() })
}

/// What the mill at `mill` sees: every grown tree rooted in its reach in the order it would take
/// them, and its grove.
pub fn look(world: &World, mill: Cell) -> Sight {
    look_with_reach(world, Reach::of(world, mill))
}

/// A recount knows the standing Place despite its table being out on loan.
pub(super) fn look_in_place(world: &World, mill: Cell, place: PlaceKey) -> Sight {
    look_with_reach(world, Reach { place: Some(place), ..Reach::of(world, mill) })
}

fn look_with_reach(world: &World, reach: Reach) -> Sight {
    let mill = reach.mill;
    let mut roots: Vec<(i64, Cell)> = Vec::new();
    let mut saplings = [0u32; 7];
    for x in mill.0 - REACH..=mill.0 + REACH {
        for z in mill.2 - REACH..=mill.2 + REACH {
            if !world.is_column_present_at(x, z) {
                continue;
            }
            for y in 0..WORLD_HEIGHT {
                let id = world.get_block(x, y, z);
                if block::species_for_log(id).is_some() {
                    if y >= 1 && block::sapling_soil(world.get_block(x, y - 1, z)) {
                        let (dx, dz) = (i64::from(x - mill.0), i64::from(z - mill.2));
                        roots.push((dx * dx + dz * dz, (x, y, z)));
                    }
                } else if let Some(species) = block::species_for_sapling(id)
                    && reach.allows(world, (x, y, z))
                {
                    saplings[usize::from(species_bit(species).trailing_zeros() as u8)] += 1;
                }
            }
        }
    }
    roots.sort_unstable_by_key(|&(d2, (x, y, z))| (d2, x, z, y));
    // One tree per connected log set (T §5.2): a 2 x 2 Dark Oak has four grounded logs and is one
    // tree, found from its nearest root; a root already inside a tree taken is not a second tree.
    let mut taken: BTreeSet<Cell> = BTreeSet::new();
    let mut trees: Vec<Tree> = Vec::new();
    for (_, root) in roots {
        if taken.contains(&root) {
            continue;
        }
        if let Some(tree) = grown_tree(world, &reach, root) {
            taken.extend(tree.cells.iter().copied());
            trees.push(tree);
        }
    }
    let mut counts = saplings;
    for t in &trees {
        counts[usize::from(species_bit(t.species).trailing_zeros() as u8)] += 1;
    }
    let grove = counts
        .iter()
        .enumerate()
        .filter(|&(_, &n)| n >= GROVE_MIN)
        .fold(0u8, |mask, (bit, _)| mask | (1 << bit));
    Sight { trees, grove }
}
