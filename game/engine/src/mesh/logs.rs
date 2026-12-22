//! Texture coordinates of the upright trunk, turned as a whole block.
//! A quarter turn about -Z takes +Y to +X. About +X it takes +Y to +Z.
//! Use the inverse turn to find the stock or Workshop face at a world face.
use super::{Face, Vertex};
use crate::meta::LogAxis;

pub(super) fn source_face(axis: LogAxis, face: Face) -> Face {
    use Face::*;
    match (axis, face) {
        (LogAxis::X, East) | (LogAxis::Z, South) => Top,
        (LogAxis::X, West) | (LogAxis::Z, North) => Bottom,
        (LogAxis::X, Top) => West,
        (LogAxis::X, Bottom) => East,
        (LogAxis::Z, Top) => North,
        (LogAxis::Z, Bottom) => South,
        _ => face,
    }
}

/// The greedy quad's UVs increase along (X,Z) on top and bottom, (X,-Y)
/// on north and south, (Z,-Y) on east and west. Inverse-turn those axes
/// too, with one repeat per block even on a long merged beam.
pub(super) fn orient_uvs(axis: LogAxis, face: Face, w: usize, h: usize, quad: &mut [Vertex]) {
    use Face::*;
    for v in quad {
        let [u, t] = v.uv;
        v.uv = match (axis, face) {
            (LogAxis::X, East | West) => [t, u],
            (LogAxis::X, _) | (LogAxis::Z, East | West) => [t, w as f32 - u],
            (LogAxis::Z, Top | Bottom) => [u, h as f32 - t],
            _ => [u, t],
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        block::{self, BlockRegistry},
        mesh::build_chunk_meshes,
        placement_meta::placement_meta,
        world::World,
    };

    #[test]
    fn every_species_exposes_two_cut_ends_and_bark_along_the_clicked_axis() {
        let reg = BlockRegistry::new();
        for id in block::ALL_WOOD_SPECIES
            .iter()
            .copied()
            .map(block::log_block_for)
            .chain([block::RUBBER_LOG_TAPPED])
        {
            assert_ne!(reg.tex_side(id), reg.tex_top(id));
            let mut world = World::new();
            world.set_block(3, 5, 7, id);
            for (axis, normal) in [[1, 0, 0], [0, 1, 0], [0, 0, 1]].into_iter().enumerate() {
                let m = placement_meta(id, normal, glam::Vec3::NEG_Z).unwrap();
                assert_eq!(
                    placement_meta(id, normal.map(|i| -i), glam::Vec3::X),
                    Some(m)
                );
                assert_eq!(m == 0, axis == 1);
                world.set_meta((3, 5, 7), m);
                let mesh = build_chunk_meshes(0, 0, 0, &world, &reg).opaque;
                assert_eq!(mesh.vertices.len(), 24);
                let mut ends = 0;
                for quad in mesh.vertices.chunks_exact(4) {
                    let end = quad[0].normal[axis] != 0.;
                    if end {
                        ends += 1;
                    }
                    for v in quad {
                        let want = if end {
                            reg.tex_top(id)
                        } else {
                            reg.tex_side(id)
                        };
                        assert_eq!(
                            v.tex_layer & 0xffff,
                            want,
                            "id {id} axis {axis}: {:?}",
                            v.normal
                        );
                        if !end {
                            // V=0 is the growing end of the original upright bark.
                            assert_eq!(v.position[axis] + v.uv[1], [4., 6., 8.][axis]);
                        }
                    }
                }
                assert_eq!(ends, 2);
            }
        }
    }

    #[test]
    fn merged_grain_repeats_once_per_cell_and_stops_at_a_cross_beam() {
        for smooth in [false, true] {
            let mut reg = BlockRegistry::new();
            reg.set_smooth_light(smooth);
            let mut world = World::new();
            for x in 3..=6 {
                world.set_block(x, 5, 7, block::OAK_LOG);
                world.set_meta(
                    (x, 5, 7),
                    if x == 6 { LogAxis::Z } else { LogAxis::X }.meta(),
                );
            }
            let mesh = build_chunk_meshes(0, 0, 0, &world, &reg).opaque;
            let tops: Vec<_> = mesh
                .vertices
                .chunks_exact(4)
                .filter(|quad| quad[0].normal[1] == 1.)
                .collect();
            assert_eq!(tops.len(), 2, "smooth {smooth}");
            assert!(tops[0].iter().all(|v| v.position[0] + v.uv[1] == 6.));
            assert!(tops[0].iter().any(|v| v.uv[1] == 3.));
            assert!(tops[1].iter().all(|v| v.position[2] + v.uv[1] == 8.));
        }
    }

    #[test]
    fn legacy_bytes_are_upright_and_felling_does_not_tip_the_next_trunk() {
        let mut world = World::new();
        let pos = (0, 5, 0);
        world.set_block(0, 5, 0, block::RUBBER_LOG);
        for m in 0..=u8::MAX {
            if m != 0xd3 && m != 0xd5 {
                assert_eq!(LogAxis::from_meta(m), LogAxis::Y);
            }
        }
        world.set_meta(pos, LogAxis::X.meta());
        assert!(crate::rubber::apply_tap(&mut world, pos, 0));
        assert_eq!(world.meta_at(0, 5, 0), LogAxis::X.meta());
        assert_eq!(
            crate::rubber::tick_rubber_cooldowns(&mut world, crate::rubber::TAP_COOLDOWN_TICKS),
            1
        );
        assert_eq!(world.meta_at(0, 5, 0), LogAxis::X.meta());
        world.set_block(0, 5, 0, block::AIR);
        world.set_block(0, 5, 0, block::OAK_LOG);
        assert_eq!(world.meta_at(0, 5, 0), 0);
    }
}
