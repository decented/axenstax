//! A forged wall sconce, included in the mesh of a wall-mounted torch.
//! The recorded support face already persists and travels with the torch,
//! so the bracket needs neither a new block nor separate placement state.

use super::{CubeUvs, TORCH_UVS, UvRect, Vertex, emit_cuboid};
use crate::{block, meta::Facing, support};

/// Coordinates in 32nds of a block, with the supporting wall at Z = 0.
type Box32 = ([u8; 3], [u8; 3]);

const SHAFT: Box32 = ([13, 7, 10], [19, 29, 16]);

// The narrow ends give the backplate a tapered silhouette. A stepped arm
// rises from it to a four-sided socket surrounding the wooden shaft.
const FORGED_IRON: &[Box32] = &[
    ([13, 3, 0], [19, 5, 2]),
    ([10, 5, 0], [22, 23, 2]),
    ([13, 23, 0], [19, 25, 2]),
    ([14, 8, 2], [18, 12, 5]),
    ([14, 10, 5], [18, 14, 8]),
    ([14, 12, 8], [18, 14, 10]),
    // Four walls with an aperture of 6 × 6, exactly around the shaft.
    ([11, 14, 8], [21, 17, 10]),
    ([11, 14, 16], [21, 17, 18]),
    ([11, 14, 10], [13, 17, 16]),
    ([19, 14, 10], [21, 17, 16]),
];

const RIVETS: &[Box32] = &[([15, 6, 2], [17, 8, 3]), ([15, 20, 2], [17, 22, 3])];

/// Turn the north-facing mount to its recorded wall. All the cuboids remain
/// within the torch cell, including the backplate which touches the wall.
fn mounted_bounds((min, max): Box32, facing: Facing, origin: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    let (min, max) = match facing {
        Facing::North => (min, max),
        Facing::South => ([32 - x1, y0, 32 - z1], [32 - x0, y1, 32 - z0]),
        Facing::West => ([z0, y0, 32 - x1], [z1, y1, 32 - x0]),
        Facing::East => ([32 - z1, y0, x0], [32 - z0, y1, x1]),
        _ => unreachable!("wall mount requires a horizontal support"),
    };
    let world_point =
        |point: [u8; 3]| std::array::from_fn(|i| origin[i] + f32::from(point[i]) / 32.0);
    (world_point(min), world_point(max))
}

/// Return true for a torch with a recorded horizontal support. Standing,
/// ceiling and legacy (unoriented) torches use the existing torch geometry.
pub(super) fn emit_wall_torch(
    meta: u8,
    origin: [f32; 3],
    light: f32,
    sky: f32,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) -> bool {
    let Some((_, 0, _)) = support::torch_support_dir(meta) else {
        return false;
    };
    let facing = crate::meta::facing(meta);
    let (min, max) = mounted_bounds(SHAFT, facing, origin);
    emit_cuboid(
        min,
        max,
        [block::TEX_TORCH; 3],
        &TORCH_UVS,
        Vertex::EMISSIVE,
        sky,
        vertices,
        indices,
    );

    // Use the existing steel material and a bright square of polished iron
    // for the rivet heads. The metal reflects the local light, never emits it.
    for (parts, layer, uvs) in [
        (FORGED_IRON, block::TEX_RAIL_STEEL, CubeUvs::WHOLE),
        (
            RIVETS,
            block::TEX_IRON_BLOCK,
            CubeUvs::uniform(UvRect::texels(5.0, 5.0, 7.0, 7.0)),
        ),
    ] {
        for &part in parts {
            let (min, max) = mounted_bounds(part, facing, origin);
            emit_cuboid(min, max, [layer; 3], &uvs, light, sky, vertices, indices);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        block::BlockRegistry, mesh::build_chunk_meshes, placement_meta::placement_meta_in,
        world::World,
    };

    #[test]
    fn socket_closes_around_the_shaft_without_filling_its_aperture() {
        // Sample the 32nd-block voxels on a cross-section through the ring.
        let covers = |(min, max): Box32, x, z| {
            (min[0]..max[0]).contains(&x)
                && (min[1]..max[1]).contains(&15)
                && (min[2]..max[2]).contains(&z)
        };
        for x in 11..21 {
            for z in 8..18 {
                let metal = FORGED_IRON
                    .iter()
                    .filter(|&&part| covers(part, x, z))
                    .count();
                let wood = covers(SHAFT, x, z);
                assert_eq!(
                    metal + usize::from(wood),
                    1,
                    "socket cross-section at {x}, {z}"
                );
            }
        }
    }

    #[test]
    fn wall_torch_mount_follows_every_recorded_support_face() {
        let registry = BlockRegistry::new();
        let cell = (5, 5, 5);
        for wall in [Facing::North, Facing::South, Facing::West, Facing::East] {
            let mut world = World::new();
            let (dx, _, dz) = wall.offset();
            world.set_block(cell.0 + dx, cell.1, cell.2 + dz, block::STONE);
            world.set_block(cell.0, cell.1, cell.2, block::TORCH);
            let meta = placement_meta_in(
                &world,
                &registry,
                block::TORCH,
                [cell.0, cell.1, cell.2],
                [-dx, 0, -dz],
                glam::Vec3::X,
                glam::Vec3::new(5.5, 5.5, 5.5),
            )
            .unwrap();
            world.set_meta(cell, meta);
            world.set_sky_light_at(cell.0, cell.1, cell.2, 12);
            let mesh = build_chunk_meshes(0, 0, 0, &world, &registry).opaque;
            let is_metal =
                |v: &Vertex| matches!(v.tex_layer, block::TEX_RAIL_STEEL | block::TEX_IRON_BLOCK);
            let torches = mesh
                .vertices
                .iter()
                .filter(|v| v.tex_layer == block::TEX_TORCH)
                .collect::<Vec<_>>();
            let metal = mesh
                .vertices
                .iter()
                .filter(|v| is_metal(v))
                .collect::<Vec<_>>();
            assert_eq!(torches.len(), 24, "{wall:?}: one torch");
            assert_eq!(
                metal.len(),
                24 * (FORGED_IRON.len() + RIVETS.len()),
                "{wall:?}: complete bracket"
            );
            // Distance outwards from the supporting wall, in the torch cell.
            let depth = |v: &Vertex| {
                let [x, _, z] = v.position;
                match wall {
                    Facing::North => z - 5.0,
                    Facing::South => 6.0 - z,
                    Facing::West => x - 5.0,
                    Facing::East => 6.0 - x,
                    _ => unreachable!(),
                }
            };
            assert!(
                metal.iter().any(|v| depth(v) == 0.0),
                "{wall:?}: backplate touches wall"
            );
            assert!(
                metal
                    .iter()
                    .all(|v| (0.0..=18.0 / 32.0).contains(&depth(v))),
                "{wall:?}: compact bracket"
            );
            assert!(
                torches
                    .iter()
                    .all(|v| (10.0 / 32.0..=16.0 / 32.0).contains(&depth(v))),
                "{wall:?}: torch stands out from wall"
            );
            assert!(torches.iter().all(|v| v.light == Vertex::EMISSIVE));
            assert!(
                metal
                    .iter()
                    .all(|v| v.light == 14.0 / 15.0 && v.sky_light == 12.0 / 15.0)
            );
            assert!(
                torches
                    .iter()
                    .chain(&metal)
                    .all(|v| v.position.iter().all(|p| (5.0..=6.0).contains(p)))
            );
        }
    }

    #[test]
    fn non_wall_torches_keep_the_existing_pole() {
        let registry = BlockRegistry::new();
        for meta in [
            0,
            support::torch_meta([0, 1, 0]).unwrap(),
            support::torch_meta([0, -1, 0]).unwrap(),
        ] {
            let mut world = World::new();
            world.set_block(5, 5, 5, block::TORCH);
            world.set_meta((5, 5, 5), meta);
            let mesh = build_chunk_meshes(0, 0, 0, &world, &registry).opaque;
            assert_eq!(mesh.vertices.len(), 24);
            assert!(
                mesh.vertices
                    .iter()
                    .all(|v| v.tex_layer == block::TEX_TORCH && v.light == Vertex::EMISSIVE)
            );
            assert_eq!(
                mesh.vertices
                    .iter()
                    .map(|v| v.position[1])
                    .fold(f32::MAX, f32::min),
                5.0
            );
        }
    }
}
