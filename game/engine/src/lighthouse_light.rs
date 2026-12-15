//! A steady night signal in the raised Lighthouse's glass. The gallery floor hides
//! the bare Lantern from much of the road below. Light the outward faces of the
//! actual lamp room instead. No world light, map marker or sight beyond loaded land.

use crate::block::{self, BlockRegistry};
use crate::camera::{self, CameraUniform, Frustum};
use crate::places::state::Cell;
use crate::places_client::RemotePlaces;
use crate::places_wire::PlaceView;
use crate::renderer::WireVertex;
use crate::works::{def, raise, state::SIZE_FULL};
use crate::works_wire::{STATE_RAISED_FULL, STATE_RAISED_LESSER};
use crate::world::World;
use glam::{IVec3, Mat4, Vec3};

/// Bound the expensive part (sight lines and glass) per viewport, even on a
/// lending host with several distant regions loaded or a crowded Place snapshot.
const MAX_LIGHTS: usize = 4;

pub(crate) struct Scene<'a> {
    pub world: &'a World,
    pub registry: &'a BlockRegistry,
    pub joined: Option<&'a RemotePlaces<PlaceView>>,
    pub loaded: &'a ahash::AHashSet<(i32, i32)>,
}

#[derive(Clone, Copy)]
struct Light {
    lamp: IVec3,
    distance: f32,
    strength: f32,
}

fn centre(at: IVec3) -> Vec3 {
    at.as_vec3() + Vec3::splat(0.5)
}

fn horizontal(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z).normalize_or_zero()
}

fn strength(sky: f32, distance: f32, range: u16, fog: [f32; 4]) -> f32 {
    let night = ((0.22 - sky) / 0.12).clamp(0.0, 1.0);
    let clear = ((fog[1] - distance) / (fog[1] - fog[0])).clamp(0.0, 1.0);
    let far = ((f32::from(range) - distance) / 8.0).clamp(0.0, 1.0);
    // Leave the ordinary glass and Lantern alone inside the room.
    let near = ((distance - 7.0) / 10.0).clamp(0.0, 1.0);
    night * clear * near * far
}

impl Scene<'_> {
    /// The same drawing for a host's rows and a guest's live, per-viewer Place
    /// views. A guest never fills holes in its view from local rows.
    fn each_raised(&self, mut visit: impl FnMut(Cell, u8)) {
        if let Some(places) = self.joined {
            if places.is_waiting() {
                return;
            }
            for (_, _, place) in places.live().filter(|(_, _, p)| p.alive) {
                let Some(w) = place.works[usize::from(def::LIGHTHOUSE) - 1] else {
                    continue;
                };
                let size = match w.state {
                    STATE_RAISED_LESSER => raise::SIZE_LESSER,
                    STATE_RAISED_FULL => SIZE_FULL,
                    _ => continue,
                };
                let [x, y, z] = w.stone;
                visit((x, y, z), size);
            }
        } else {
            for w in self
                .world
                .works
                .iter()
                .filter(|w| w.id == def::LIGHTHOUSE && !w.under_way())
            {
                if self
                    .world
                    .places
                    .places
                    .get(&w.place)
                    .is_some_and(|p| !p.removed() && p.incarnation == w.incarnation && p.alive())
                {
                    visit(w.stone, w.size);
                }
            }
        }
    }

    pub(crate) fn paint(
        &self,
        view: &CameraUniform,
        sky: f32,
        draw_columns: i32,
        glass_mesh: impl Fn(Cell) -> bool,
        out: &mut Vec<WireVertex>,
    ) {
        out.clear();
        let [x, y, z, underwater] = view.camera_pos;
        if sky >= 0.22
            || crate::camera::view_underwater(underwater)
            || self
                .joined
                .map_or_else(|| self.world.works.is_empty(), RemotePlaces::is_empty)
        {
            return;
        }
        let Some(def) = def::work(def::LIGHTHOUSE) else { return };
        let eye = Vec3::new(x, y, z);
        let frustum = Frustum::from_view_proj(Mat4::from_cols_array_2d(&view.view_proj));
        let mut nearest: [Option<Light>; MAX_LIGHTS] = [None; MAX_LIGHTS];
        self.each_raised(|stone, size| {
            let Some(gift) = raise::gift_of(def, size) else { return };
            if !def::fits_world(def.id, stone) {
                return;
            }
            let lamp = IVec3::new(stone.0, stone.1, stone.2) + IVec3::from_array(def.lamp.map(i32::from));
            let (cx, _, cz) = World::block_to_chunk(lamp.x, lamp.y, lamp.z);
            let distance = eye.distance(centre(lamp));
            let strength = strength(sky, distance, gift.beam_blocks, view.fog);
            let room = Vec3::splat(3.5);
            if strength <= 0.0
                || !camera::chunk_in_draw_range(eye, cx, cz, draw_columns)
                || !frustum.contains_aabb(centre(lamp) - room, centre(lamp) + room)
                || !self.loaded.contains(&(cx, cz))
                || self.world.get_block(stone.0, stone.1, stone.2) != block::WORK_STONE
                || self.world.get_block(lamp.x, lamp.y, lamp.z) != raise::LAMP_BLOCK
                || nearest.iter().flatten().any(|other| other.lamp == lamp)
            {
                return;
            }
            let mut next = Some(Light {
                lamp,
                distance,
                strength,
            });
            for slot in &mut nearest {
                let Some(light) = next else { break };
                if slot.is_none_or(|old| (light.distance, light.lamp.to_array()) < (old.distance, old.lamp.to_array()))
                {
                    std::mem::swap(slot, &mut next);
                }
            }
        });
        for light in nearest.into_iter().flatten() {
            self.lens(light, eye, draw_columns, &glass_mesh, out);
        }
    }

    /// A gap in the stream is a wall. Depth testing handles actual silhouettes
    /// and partial cover. This also catches a wall before its mesh is ready.
    fn clear(&self, from: Vec3, to: Vec3) -> bool {
        crate::raycast::cast_ray_with(
            from,
            to - from,
            from.distance(to),
            self.world,
            self.registry,
            |[x, _, z], id, reg| {
                !self.loaded.contains(&crate::chunk_stream::column_of_block(x, z)) || reg.camera_occludes(id)
            },
        )
        .is_none()
    }

    fn lens(
        &self,
        light: Light,
        eye: Vec3,
        draw_columns: i32,
        glass_mesh: &impl Fn(Cell) -> bool,
        out: &mut Vec<WireVertex>,
    ) {
        let source = centre(light.lamp);
        let towards = horizontal(eye - source);
        // Test the front of the glass, above the projecting gallery floor.
        if !self.clear(eye, source + towards * 3.0 + Vec3::Y) {
            return;
        }

        // Outermost panes in the four cardinal directions, relative to the
        // Lantern. The test builds the real Plan and checks every face.
        for normal in [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z] {
            let side = normal.cross(IVec3::Y);
            for (offset, depth) in (-3..=3).zip([1, 2, 3, 3, 3, 2, 1]) {
                let base = light.lamp + normal * depth + side * offset;
                let face = centre(base) + normal.as_vec3() * 0.5;
                if (eye - face).dot(normal.as_vec3()) <= 0.0 {
                    continue;
                }
                let (cx, _, cz) = World::block_to_chunk(base.x, base.y, base.z);
                let outside = base + normal;
                if !camera::chunk_in_draw_range(eye, cx, cz, draw_columns)
                    || !self.loaded.contains(&(cx, cz))
                    || !self
                        .loaded
                        .contains(&crate::chunk_stream::column_of_block(outside.x, outside.z))
                {
                    continue;
                }
                for level in -1..=2 {
                    let cell = base + IVec3::Y * level;
                    if self.world.get_block(cell.x, cell.y, cell.z) != block::GLASS
                        || self.world.get_block(outside.x, cell.y, outside.z) != block::AIR
                        || !glass_mesh(World::block_to_chunk(cell.x, cell.y, cell.z))
                        || !self.clear(source, centre(cell))
                    {
                        continue;
                    }
                    // A honey-coloured ribbon, brightest at the centre of the
                    // lens as seen from this side. No rotation, pulse or flash.
                    let corner = |across: f32, up: i32| {
                        let p = face + side.as_vec3() * across + Vec3::Y * (up as f32 - 0.5);
                        let align = horizontal(p - source).dot(towards).max(0.0);
                        // From the road the whole room may be only a few
                        // pixels high. Keep both shoulders of the lens lit,
                        // with an amber edge and the hottest glass in the middle.
                        let band = [0.0, 0.66, 1.0, 0.72, 0.0][(up + 1) as usize];
                        let heat = band * (0.52 + 0.48 * align.powi(6));
                        WireVertex {
                            position: p.to_array(),
                            color: [1.0, 0.25 + 0.64 * heat, 0.025 + 0.48 * heat * heat, heat * light.strength],
                        }
                    };
                    let a = corner(-0.5, level);
                    let b = corner(0.5, level);
                    let c = corner(0.5, level + 1);
                    let d = corner(-0.5, level + 1);
                    out.extend([a, b, c, a, c, d]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
