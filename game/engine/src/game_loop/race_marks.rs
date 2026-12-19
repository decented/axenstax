//! Writing a race's start line and finish gate (`trials::race_marks`) into the
//! loaded world, and drawing them.

use crate::block::BlockId;
use crate::trials::race_marks::{Land, Mark};

/// The game's world, read for the marks.
struct WorldLand<'a> {
    world: &'a crate::world::World,
    registry: &'a crate::block::BlockRegistry,
}

impl Land for WorldLand<'_> {
    fn block(&self, x: i32, y: i32, z: i32) -> BlockId {
        self.world.get_block(x, y, z)
    }

    fn is_ground(&self, b: BlockId) -> bool {
        let d = self.registry.get(b);
        d.solid && !d.transparent && !crate::block::is_any_log_block(b) && !crate::block::is_any_leaves(b)
    }
}

impl crate::GameState {
    /// The start line in front of a runner at `start` (feet on `near + 1`).
    pub(super) fn lay_start_line(&mut self, start: [i32; 2], finish: [i32; 2], near: i32) {
        let land = WorldLand { world: &self.world, registry: &self.registry };
        let marks = crate::trials::race_marks::start_line(&land, start, finish, near);
        self.write_race_marks(&marks);
    }

    /// The finish gate, if the finish has ground in reach: returns the ground under it.
    pub(super) fn lay_finish_gate(&mut self, start: [i32; 2], finish: [i32; 2], near: i32) -> Option<i32> {
        let land = WorldLand { world: &self.world, registry: &self.registry };
        let (marks, base) = crate::trials::race_marks::finish_gate(&land, start, finish, near)?;
        self.write_race_marks(&marks);
        Some(base)
    }

    /// Write the marks in loaded columns only (a write elsewhere would conjure a
    /// chunk the column's generation then skips), relight and re-mesh round them.
    fn write_race_marks(&mut self, marks: &[Mark]) {
        let cs = crate::chunk::CHUNK_SIZE as i32;
        let mut changes = Vec::with_capacity(marks.len());
        for m in marks {
            let [x, y, z] = m.at;
            let loaded = (0..=crate::world::MAX_CHUNK_Y).any(|cy| self.world.has_chunk(x.div_euclid(cs), cy, z.div_euclid(cs)));
            let was = self.world.get_block(x, y, z);
            if loaded && was != m.block {
                self.world.set_block(x, y, z, m.block);
                changes.push(((x, y, z), was, m.block));
            }
        }
        // Raw writes relight nothing: the gate's lanterns glow, the line's cells take the sky.
        crate::lighting::relight_stamped(&mut self.world, &self.registry, &changes);
        self.remesh_runtime_edits(changes.iter().map(|&(c, _, _)| c));
    }
}
