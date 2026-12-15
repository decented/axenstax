use super::*;
use crate::block::{self, DIRT, STONE};
use crate::mesh::{CUTOUT_FLAG, ChunkMesh, DARK_FLAG, GREY_FLAG, LEAF_FILL_FLAG, Vertex, build_chunk_meshes};
use glam::Vec3;

const MASK: u32 = 3 << SHIFT;

fn shaded_registry() -> BlockRegistry {
    let mut registry = BlockRegistry::new();
    registry.set_contact_shading(true);
    registry
}

fn count(v: &Vertex) -> u32 {
    (v.tex_layer & MASK) >> SHIFT
}

#[test]
fn corner_counts_saturate_only_between_two_walls() {
    assert_eq!(corner(0, 0, 0), 0);
    assert_eq!(corner(0, 0, 1), 1);
    for (a, b) in [(1, 0), (0, 1)] {
        assert_eq!(corner(a, b, 0), 1);
        assert_eq!(corner(a, b, 1), 2);
    }
    assert_eq!(corner(1, 1, 0), 3);
    assert_eq!(corner(1, 1, 1), 3);
}

#[test]
fn the_shader_uses_only_the_two_spare_bits_and_no_larger_vertex() {
    let reserved =
        0xffff | LEAF_FILL_FLAG | CUTOUT_FLAG | GREY_FLAG | DARK_FLAG | crate::world_light::AVATAR_BLOCK_BITS;
    assert_eq!(MASK & reserved, 0);
    assert_eq!(Vertex::layout().array_stride, 44);
    assert_eq!(std::mem::size_of::<Neighbourhood>(), 18 * 18 * 18);
    let src = include_str!("../../shader.wgsl");
    assert!(src.contains(&format!(
        "out.contact = 1.0 - 0.1 * f32((in.tex_layer >> {SHIFT}u) & 3u);"
    )));
    assert!(src.contains(&format!("out.tex_layer = in.tex_layer & ~0x{MASK:08x}u;")));
    assert!(src.contains("world_light_with(in.normal, carried_block(in.world_pos, in.light), in.sky_light, ambient_day(in.tex_layer)) * in.contact;"));
    assert_eq!(src.matches("out.contact = 1.0;").count(), 2, "plants and micro-models");
}

/// Return the isolated stone's quad in its original UV order, and indices
/// relative to that quad.
fn stone_face(m: &ChunkMesh, face: Face) -> (&[Vertex], [u32; 6]) {
    let (i, verts) = m
        .vertices
        .chunks_exact(4)
        .enumerate()
        .find(|(_, q)| q[0].normal == face.normal() && q[0].tex_layer & !MASK == block::TEX_STONE)
        .expect("stone face");
    let indices = std::array::from_fn(|j| m.indices[6 * i + j] - 4 * i as u32);
    (verts, indices)
}

#[test]
fn all_six_face_windings_put_each_dark_corner_at_the_block_touching_it() {
    let shaded = shaded_registry();
    let plain = BlockRegistry::new();
    for face in [
        Face::Top,
        Face::Bottom,
        Face::East,
        Face::West,
        Face::North,
        Face::South,
    ] {
        let mut world = World::new();
        world.set_block(8, 8, 8, STONE);
        let (x, y, z) = face.offset();
        world.set_block_light_at(8 + x, 8 + y, 8 + z, 11);
        world.set_sky_light_at(8 + x, 8 + y, 8 + z, 6);
        let before = build_chunk_meshes(0, 0, 0, &world, &plain);
        let (base, original) = stone_face(&before.opaque, face);
        assert_eq!(original, [0, 1, 2, 0, 2, 3]);
        for (i, vertex) in base.iter().enumerate() {
            // Place one block in the octant that touches just this vertex.
            // Derive the octant from the emitted positions, not the AO strides.
            let [a, b, c] = vertex.position.map(|v| if v == 8.0 { 7 } else { 9 });
            world.set_block(a, b, c, DIRT);
            let after = build_chunk_meshes(0, 0, 0, &world, &shaded);
            let (quad, indices) = stone_face(&after.opaque, face);
            for (j, v) in quad.iter().enumerate() {
                assert_eq!(count(v), u32::from(i == j), "{face:?}, blocker at {i}, vertex {j}");
                assert_eq!((v.position, v.uv), (base[j].position, base[j].uv));
                assert_eq!(v.tex_layer & !MASK, base[j].tex_layer);
                assert_eq!((v.light, v.sky_light), (11.0 / 15.0, 6.0 / 15.0));
            }
            assert_eq!(
                indices,
                if i.is_multiple_of(2) {
                    [0, 1, 3, 1, 2, 3]
                } else {
                    original
                }
            );
            for tri in indices.chunks_exact(3) {
                let p = |k: usize| Vec3::from_array(quad[tri[k] as usize].position);
                assert_eq!((p(1) - p(0)).cross(p(2) - p(0)).to_array(), face.normal());
            }
            world.set_block(a, b, c, AIR);
        }
    }
}

#[test]
fn streaming_an_edited_diagonal_column_preserves_both_halves_of_a_top_edge() {
    let registry = shaded_registry();
    let mut w = World::new();
    w.set_block(-1, 31, -1, STONE);
    w.set_block(0, 31, -1, STONE);
    let check = |w: &World, expected, light| {
        for x in [-1, 0] {
            let m = build_chunk_meshes(x, 1, -1, w, &registry);
            let (top, _) = stone_face(&m.opaque, Face::Top);
            let v = top.iter().find(|v| v.position == [0.0, 32.0, 0.0]).unwrap();
            assert_eq!(count(v), expected, "section {x}");
            assert_eq!((v.light, v.sky_light), light);
        }
    };
    check(&w, 0, (0.0, 1.0));
    assert!(!w.has_chunk(0, 2, 0));
    for x in [-1, 0] {
        w.set_block_light_at(x, 32, -1, 9);
        w.set_sky_light_at(x, 32, -1, 6);
    }
    let light = (9.0 / 15.0, 6.0 / 15.0);
    w.set_block(0, 32, 0, DIRT);
    check(&w, 1, light);
    assert!(w.evict_column(0, 0));
    check(&w, 1, light);
    assert!(w.is_column_evicted(0, 0));
    assert!(!w.has_chunk(0, 2, 0), "a mesh read must not restore a column");
    w.set_block(0, 32, 0, AIR);
    check(&w, 0, light);
    w.set_block(0, 32, 0, DIRT);
    assert!(w.restore_column(0, 0));
    check(&w, 1, light);
    w.discard_column(0, 0);
    check(&w, 0, light);
}

#[test]
fn the_wall_corner_saturates_and_preserves_the_deepslate_tint() {
    let mut w = World::new();
    w.set_block(8, 5, 8, block::COBBLED_DEEPSLATE);
    w.set_block(7, 6, 8, DIRT);
    w.set_block(8, 6, 7, DIRT);
    let m = build_chunk_meshes(0, 0, 0, &w, &shaded_registry());
    let top: Vec<_> = m
        .opaque
        .vertices
        .iter()
        .filter(|v| v.normal == Face::Top.normal() && v.tex_layer & !MASK == (block::TEX_COBBLESTONE | DARK_FLAG))
        .map(count)
        .collect();
    assert_eq!(top, [3, 1, 0, 1]);
}

#[test]
fn partial_hidden_transparent_and_emitting_blocks_cannot_make_a_solid_corner() {
    use crate::micro_model::{MICRO_MODEL_VERSION, MicroModelData, MicroVoxel};
    for id in [
        block::WATER,
        block::GLASS,
        block::OAK_LEAVES,
        block::STONE_SLAB,
        block::TORCH,
        block::FURNACE_LIT,
        DIRT,
        block::OAK_PLANKS,
    ] {
        let mut w = World::new();
        w.set_block(8, 5, 8, STONE);
        w.set_block(7, 6, 8, id);
        let mut reg = BlockRegistry::new();
        reg.set_leaves_fast(true);
        if id == DIRT {
            w.render_hidden.insert((7, 6, 8));
        }
        if id == block::OAK_PLANKS {
            let model = MicroModelData {
                version: MICRO_MODEL_VERSION,
                scale: 8,
                author_npub: String::new(),
                derivation_chain: Vec::new(),
                voxels: vec![MicroVoxel {
                    mx: 0,
                    my: 0,
                    mz: 0,
                    block_id: STONE,
                }],
            };
            w.micro_registry.register(id, model, &reg);
        }
        let off = build_chunk_meshes(0, 0, 0, &w, &reg);
        reg.set_contact_shading(true);
        let on = build_chunk_meshes(0, 0, 0, &w, &reg);
        for (a, b) in [
            (&off.opaque, &on.opaque),
            (&off.transparent, &on.transparent),
            (&off.water, &on.water),
            (&off.cutout, &on.cutout),
        ] {
            assert_eq!(a.indices, b.indices, "block {id}");
            assert_eq!(
                bytemuck::cast_slice::<Vertex, u8>(&a.vertices),
                bytemuck::cast_slice::<Vertex, u8>(&b.vertices),
                "block {id}"
            );
        }
        assert!(stone_face(&on.opaque, Face::Top).0.iter().all(|v| count(v) == 0));
    }
}

#[test]
fn solid_sections_and_long_wall_contacts_still_merge() {
    let reg = shaded_registry();
    let mut solid = World::new();
    for y in 0..16 {
        for z in 0..16 {
            for x in 0..16 {
                solid.set_block(x, y, z, STONE);
            }
        }
    }
    let m = build_chunk_meshes(0, 0, 0, &solid, &reg);
    assert_eq!((m.opaque.vertices.len(), m.opaque.indices.len()), (24, 36));
    assert!(m.opaque.vertices.iter().all(|v| count(v) == 0));

    let mut w = World::new();
    for x in 0..16 {
        for z in 1..16 {
            w.set_block(x, 5, z, STONE);
        }
    }
    for x in -1..=16 {
        w.set_block(x, 6, 0, DIRT);
    }
    for (settings, expected) in [(&BlockRegistry::new(), 1), (&reg, 2)] {
        let m = build_chunk_meshes(0, 0, 0, &w, settings);
        let tops: Vec<_> = m
            .opaque
            .vertices
            .chunks_exact(4)
            .filter(|q| q[0].normal == Face::Top.normal() && q[0].tex_layer & !MASK == block::TEX_STONE)
            .collect();
        assert_eq!(
            tops.len(),
            expected,
            "one contact strip and one clear rectangle when enabled"
        );
        assert!(tops.iter().all(|q| q[2].uv[0] == 16.0));
        if expected == 2 {
            assert_eq!(tops[0].iter().map(count).collect::<Vec<_>>(), [2, 0, 0, 2]);
            assert_eq!(tops[0][2].uv, [16.0, 1.0]);
            assert_eq!(tops[1][2].uv, [16.0, 14.0]);
        }
    }
}
