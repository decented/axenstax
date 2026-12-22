//! Render-only interpolation of the authority's one-cell gravity steps.
//! A moving cube replaces the destination mesh until the next step or the
//! end of the interval. Physics and every persistent cell stay at the actual
//! destination throughout.

use crate::{block, entity_model, mesh::Vertex, protocol::BlockChange, world::World};
use glam::Vec3;

type Cell = (i32, i32, i32);
const STEP_TICKS: u64 = 4;
// An exceptionally large landslide can snap its remaining blocks. Keep the
// per-frame dynamic geometry and additional remesh work bounded.
const MAX_MOVING: usize = 512;

#[derive(Clone, Copy, Debug)]
struct Step {
    block: block::BlockId,
    start: u64,
    cancelled: bool,
}

#[derive(Default)]
pub(crate) struct Visuals {
    steps: ahash::AHashMap<Cell, Step>,
}

impl Visuals {
    pub(crate) fn clear(&mut self) {
        self.steps.clear();
    }

    pub(crate) fn hides(&self, cell: Cell) -> bool {
        !self.steps.is_empty() && self.steps.get(&cell).is_some_and(|s| !s.cancelled)
    }

    fn record(&mut self, cell: Cell, block: block::BlockId, tick: u64) {
        if self.steps.len() < MAX_MOVING || self.steps.contains_key(&cell) {
            self.steps.insert(cell, Step { block, start: tick, cancelled: false });
        }
    }

    /// A cell changed again before the interpolation finished. Keep the
    /// invalidated destination until the render pass can restore its mesh.
    pub(crate) fn invalidate_cell(&mut self, (x, y, z): Cell) {
        if self.steps.is_empty() {
            return;
        }
        for cell in [(x, y, z), (x, y.saturating_sub(1), z)] {
            if let Some(step) = self.steps.get_mut(&cell) {
                step.cancelled = true;
            }
        }
    }

    pub(crate) fn invalidate_section(&mut self, section: Cell) {
        for (&(x, y, z), step) in &mut self.steps {
            if World::block_to_chunk(x, y, z) == section || World::block_to_chunk(x, y + 1, z) == section {
                step.cancelled = true;
            }
        }
    }

    pub(crate) fn invalidate_column(&mut self, cx: i32, cz: i32) {
        for (&(x, y, z), step) in &mut self.steps {
            let (sx, _, sz) = World::block_to_chunk(x, y, z);
            if (sx, sz) == (cx, cz) {
                step.cancelled = true;
            }
        }
    }

    /// Remove finished or interrupted steps and return the cells whose static
    /// mesh must be restored before drawing this frame. Deduplication into
    /// chunks happens in the caller.
    pub(crate) fn expire(&mut self, tick: u64, finish_all: bool) -> Vec<Cell> {
        let mut expired = Vec::new();
        self.steps.retain(|&cell, step| {
            let keep = !finish_all && !step.cancelled && tick.saturating_sub(step.start) < STEP_TICKS;
            if !keep {
                expired.push(cell);
            }
            keep
        });
        expired
    }
}

fn adjacent_pair(source: &BlockChange, destination: &BlockChange) -> bool {
    source.new_block == block::AIR && source.meta == 0 && destination.meta == 0
        && source.x == destination.x && source.z == destination.z
        && source.y.checked_sub(1) == Some(destination.y) && block::falls(destination.new_block)
}

/// Local fall batches carry exact pairs, even when the source is occupied
/// again by the next block in the same falling stack.
pub(crate) fn record_batch(world: &mut World, changes: &[BlockChange], tick: u64) {
    if world.is_workshop {
        return;
    }
    for pair in changes.as_chunks::<2>().0 {
        let source = &pair[0];
        let destination = &pair[1];
        let cell = (destination.x, destination.y, destination.z);
        if adjacent_pair(source, destination) && world.get_block(cell.0, cell.1, cell.2) == destination.new_block {
            world.falling_visuals.record(cell, destination.new_block, tick);
        }
    }
}

/// A joiner may recognise consecutive matching source/destination changes
/// from its live pre-state, without requiring an extra packet kind. Ambiguous
/// or coalesced deltas that lack this evidence simply use the static mesh.
#[derive(Clone, Copy)]
pub(crate) struct Departed {
    cell: Cell,
    block: block::BlockId,
}

impl Departed {
    pub(crate) fn from_change(change: &BlockChange, old: block::BlockId) -> Option<Self> {
        (block::falls(old) && change.new_block == block::AIR && change.meta == 0)
            .then_some(Self { cell: (change.x, change.y, change.z), block: old })
    }

    pub(crate) fn arrive(self, world: &mut World, change: &BlockChange, old: block::BlockId, tick: u64) {
        if world.is_workshop || !matches!(old, block::AIR | block::WATER) || self.block != change.new_block {
            return;
        }
        let source = BlockChange::with_meta(self.cell.0, self.cell.1, self.cell.2, block::AIR, 0);
        let cell = (change.x, change.y, change.z);
        if adjacent_pair(&source, change) && world.get_block(self.cell.0, self.cell.1, self.cell.2) == block::AIR
            && world.get_block(cell.0, cell.1, cell.2) == change.new_block {
            world.falling_visuals.record(cell, change.new_block, tick);
        }
    }
}

fn centre((x, y, z): Cell, step: Step, tick: u64, fraction: f32) -> Vec3 {
    let elapsed = tick.saturating_sub(step.start) as f32 + fraction.clamp(0.0, 1.0);
    let progress = (elapsed / STEP_TICKS as f32).clamp(0.0, 1.0);
    Vec3::new(x as f32 + 0.5, y as f32 + 1.5 - progress, z as f32 + 0.5)
}

pub(crate) fn append(out: &mut Vec<Vertex>, world: &World, registry: &block::BlockRegistry,
    camera: &entity_model::EntityCull, tick: u64, fraction: f32) {
    for (&cell, &step) in &world.falling_visuals.steps {
        if step.cancelled || world.get_block(cell.0, cell.1, cell.2) != step.block {
            continue;
        }
        let centre = centre(cell, step, tick, fraction);
        if !entity_model::entity_in_view(camera, centre, 1.0, false) {
            continue;
        }
        let mut cube = entity_model::build_block_mannequin_vertices(step.block, centre, 1.0, registry, &world.override_registry);
        let light = [Vec3::Y, Vec3::X, -Vec3::X, Vec3::Z, -Vec3::Z]
            .into_iter()
            .map(|dir| {
                let sample = centre + dir * 0.51 - Vec3::Y * 0.9;
                world.light_channels_at(sample.x, sample.y, sample.z)
            })
            .fold((0.0_f32, 0.0_f32), |(block, sky), (next_block, next_sky)| {
                (block.max(next_block), sky.max(next_sky))
            });
        entity_model::apply_light_channels(&mut cube, light);
        out.extend(cube);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use block::{AIR, GRAVEL, SAND, STONE};

    fn change(y: i32, id: block::BlockId) -> BlockChange {
        BlockChange::with_meta(0, y, 0, id, 0)
    }

    #[test]
    fn exact_falling_stack_hides_only_its_destination_cells_and_moves_each_cube_one_block() {
        let mut world = World::new();
        world.set_block(0, 4, 0, SAND);
        world.set_block(0, 5, 0, GRAVEL);
        record_batch(&mut world, &[change(5, AIR), change(4, SAND), change(6, AIR), change(5, GRAVEL)], 10);
        assert!(world.is_render_hidden(0, 4, 0));
        assert!(world.is_render_hidden(0, 5, 0));
        assert!(!world.is_render_hidden(0, 6, 0));
        let cell = (0, 4, 0);
        let step = world.falling_visuals.steps[&cell];
        assert_eq!(centre(cell, step, 10, 0.0).y, 5.5);
        assert_eq!(centre(cell, step, 11, 0.5).y, 5.125);
        assert_eq!(centre(cell, step, 14, 0.0).y, 4.5);
        assert_eq!(world.get_block(0, 4, 0), SAND);
        assert_eq!(world.get_block(0, 5, 0), GRAVEL);
        assert!(world.falling_visuals.expire(13, false).is_empty());
        assert_eq!(world.falling_visuals.expire(14, false).len(), 2);
        assert!(!world.is_render_hidden(0, 4, 0));
        assert!(!world.is_render_hidden(0, 5, 0));
    }

    #[test]
    fn terrain_mesh_excludes_the_moving_block_until_it_settles() {
        let mut world = World::new();
        let registry = block::BlockRegistry::new();
        world.set_block(0, 3, 0, STONE);
        world.set_block(0, 4, 0, SAND);
        record_batch(&mut world, &[change(5, AIR), change(4, SAND)], 20);
        let moving = crate::mesh::build_chunk_meshes(0, 0, 0, &world, &registry).opaque;
        assert!(moving.vertices.iter().all(|v| v.position[1] <= 4.0), "the destination has no stationary sand faces");
        let landed = world.falling_visuals.expire(24, false);
        assert_eq!(landed, vec![(0, 4, 0)]);
        let settled = crate::mesh::build_chunk_meshes(0, 0, 0, &world, &registry).opaque;
        assert!(settled.vertices.iter().any(|v| v.position[1] == 5.0), "the landed block replaces the moving cube");
        assert_eq!(world.get_block(0, 4, 0), SAND);
    }

    #[test]
    fn remote_pair_requires_matching_adjacent_source_and_empty_destination() {
        let mut world = World::new();
        world.set_block(0, 4, 0, SAND);
        let source = Departed::from_change(&change(5, AIR), SAND).unwrap();
        source.arrive(&mut world, &change(4, SAND), STONE, 1);
        assert!(!world.is_render_hidden(0, 4, 0));
        source.arrive(&mut world, &change(4, GRAVEL), AIR, 1);
        assert!(!world.is_render_hidden(0, 4, 0));
        source.arrive(&mut world, &change(3, SAND), AIR, 1);
        assert!(!world.is_render_hidden(0, 3, 0));
        source.arrive(&mut world, &change(4, SAND), AIR, 1);
        assert!(world.is_render_hidden(0, 4, 0));
        // A replacement at the source must cancel the animation rather
        // than overlap a new stationary block.
        world.set_block(0, 5, 0, STONE);
        assert!(!world.is_render_hidden(0, 4, 0));
        assert_eq!(world.falling_visuals.expire(1, false), vec![(0, 4, 0)]);
    }
}
