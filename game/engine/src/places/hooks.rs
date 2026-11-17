//! The world-facing half of standing (Tier 3 spec §7.2): what a cell holds as the deed checks read
//! it, and the hooks the engine's edit paths call so the seen sets stay true. The rules themselves
//! are the pure functions in [`super::standing`]; this file only reads and writes the `World`.
//! Re-exported from `places::standing` (the spec's path for the hooks).

use crate::block::{self, BlockId};
use crate::world::World;

use super::standing::{CellFacts, DeedKind};
use super::state::Cell;

/// The deed a block counts for, if it is one a player placed: a crop or a sapling is Tended, any
/// other block Built.
pub fn deed_kind_of_block(id: BlockId) -> DeedKind {
    if crate::growth::is_crop(id) || block::is_sapling_block(id) { DeedKind::Tended } else { DeedKind::Built }
}

/// BRIDGE: free provenance (T §6.2) is S3's; nothing writes `World::free_cells` yet, so no cell is
/// free. S3 reads its mask here and nowhere else.
fn cell_is_free(_world: &World, _cell: Cell) -> bool {
    false
}

/// One cell as the day mark reads it (T §7.2): the recorded author of the block there, and the deed
/// its block counts for (a paid, player-placed block, or a crop or sapling). `None` when the cell's
/// column is not held: nothing can be said of it. Reads nothing of the Place table.
pub fn cell_facts(world: &World, cell: Cell) -> Option<CellFacts> {
    if !crate::places_phase::column_loaded(world, cell) {
        return None;
    }
    let id = world.get_block(cell.0, cell.1, cell.2);
    let author = world.author_at(cell.0, cell.1, cell.2).cloned();
    let kind = (id != block::AIR && world.is_placed(cell.0, cell.1, cell.2))
        .then(|| deed_kind_of_block(id))
        .filter(|k| *k == DeedKind::Tended || !cell_is_free(world, cell));
    Some(CellFacts { author, kind })
}

