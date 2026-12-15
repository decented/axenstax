use crate::block::{self, BlockRegistry, AIR, DIRT, STONE};
use crate::mesh::{ChunkMesh, ChunkMeshes, Face, Vertex, build_chunk_meshes};
use crate::world::World;

fn registry(smooth: bool, shade: bool) -> BlockRegistry {
    let mut reg = BlockRegistry::new();
    reg.set_smooth_light(smooth);
    reg.set_contact_shading(shade);
    reg
}

/// (block, sky) light of every stone vertex on a face, by position.
fn stone_lights(m: &ChunkMeshes, face: Face) -> Vec<([f32; 3], (f32, f32))> {
    m.opaque
        .vertices
        .iter()
        .filter(|v| v.normal == face.normal() && v.tex_layer & 0xffff == block::TEX_STONE)
        .map(|v: &Vertex| (v.position, (v.light, v.sky_light)))
        .collect()
}

fn bytes(m: &ChunkMesh) -> (&[u8], &[u32]) {
    (bytemuck::cast_slice(&m.vertices), &m.indices)
}

/// Light the cells (x, y, z) for x and z in `-1..=16` and y in `ys`.
fn light_slab(w: &mut World, ys: std::ops::RangeInclusive<i32>, block: u8, sky: u8) {
    for y in ys {
        for z in -1..=16 {
            for x in -1..=16 {
                w.set_block_light_at(x, y, z, block);
                w.set_sky_light_at(x, y, z, sky);
            }
        }
    }
}

#[test]
fn an_open_field_keeps_each_cell_value_and_merges_as_before() {
    let mut w = World::new();
    for z in 0..16 {
        for x in 0..16 {
            w.set_block(x, 5, z, STONE);
        }
    }
    light_slab(&mut w, 4..=6, 3, 12);
    for shade in [false, true] {
        let off = build_chunk_meshes(0, 0, 0, &w, &registry(false, shade));
        let on = build_chunk_meshes(0, 0, 0, &w, &registry(true, shade));
        let top = stone_lights(&on, Face::Top);
        assert_eq!(top.len(), 4, "one quad for the whole field");
        assert!(top.iter().all(|(_, light)| *light == (3.0 / 15.0, 12.0 / 15.0)));
        assert_eq!(bytes(&on.opaque), bytes(&off.opaque), "contact shading {shade}");
    }
}

/// A lean-to: a wall at x = 8, a roof over x = 9 to 12 and end walls at
/// z = 3 and z = 12, open only towards x = 13, lit by the real sky pass.
/// Sky light under the roof falls off towards the wall, so the floor's
/// corners against the wall are darker than its far corners.
#[test]
fn the_floor_darkens_towards_the_wall_under_an_overhang() {
    let mut w = World::new();
    for z in 0..16 {
        for x in 0..16 {
            w.set_block(x, 5, z, STONE);
        }
        for y in 6..=9 {
            w.set_block(8, y, z, STONE);
        }
        for x in 9..=12 {
            w.set_block(x, 9, z, STONE);
        }
    }
    for x in 9..=12 {
        for y in 6..=8 {
            w.set_block(x, y, 3, STONE);
            w.set_block(x, y, 12, STONE);
        }
    }
    crate::lighting::run_initial_pass_for_column(&mut w, 0, 0, &BlockRegistry::new());
    let (s9, s10) = (w.sky_light_at(9, 6, 8), w.sky_light_at(10, 6, 8));
    assert!(0 < s9 && s9 < s10 && s10 < 15, "the sky pass lights the lean-to: {s9} {s10}");
    // The first floor strip inside: one quad from z = 4 to 12.
    let strip = |smooth| {
        let m = build_chunk_meshes(0, 0, 0, &w, &registry(smooth, false));
        let quads: Vec<Vec<([f32; 3], f32)>> = m
            .opaque
            .vertices
            .chunks_exact(4)
            .filter(|q| q[0].normal == Face::Top.normal() && q[0].tex_layer & 0xffff == block::TEX_STONE)
            .map(|q| q.iter().map(|v| (v.position, v.sky_light)).collect())
            .filter(|q: &Vec<([f32; 3], f32)>| {
                q.iter().all(|(p, _)| (p[0] == 9.0 || p[0] == 10.0) && (4.0..=12.0).contains(&p[2]))
            })
            .collect();
        assert_eq!(quads.len(), 1, "smooth light {smooth}: {quads:?}");
        let side = |x: f32| -> Vec<f32> { quads[0].iter().filter(|(p, _)| p[0] == x).map(|v| v.1).collect() };
        (side(9.0), side(10.0))
    };
    let (wall, far) = strip(true);
    // The wall is left out of the mean, so the corners against it are the
    // light of the cells in front of them, not pulled towards zero.
    assert_eq!(wall, [f32::from(s9) / 15.0; 2]);
    assert_eq!(far, [f32::from(s9 + s10) * 6.0 / 180.0; 2]);
    assert!(wall[0] < far[0]);
    let (wall, far) = strip(false);
    let flat = vec![f32::from(s9) / 15.0; 2];
    assert_eq!((wall, far), (flat.clone(), flat), "flat light: one value per face");
}

#[test]
fn light_does_not_leak_round_a_closed_corner() {
    let mut w = World::new();
    w.set_block(8, 5, 8, STONE);
    w.set_block(7, 6, 8, DIRT);
    w.set_block(8, 6, 7, DIRT);
    light_slab(&mut w, 6..=6, 3, 0);
    w.set_block_light_at(7, 6, 7, 15);
    let corner = |w: &World| {
        let m = build_chunk_meshes(0, 0, 0, w, &registry(true, true));
        stone_lights(&m, Face::Top)
            .into_iter()
            .find(|(p, _)| *p == [8.0, 6.0, 8.0])
            .expect("the stone's top corner by both walls")
            .1
    };
    assert_eq!(corner(&w), (3.0 / 15.0, 0.0), "only the cell in front counts");
    // Open one side: that side and the bright diagonal now count.
    w.set_block(8, 6, 7, AIR);
    assert_eq!(corner(&w), (84.0 / 180.0, 0.0), "(3 + 3 + 15) / 3");
}

#[test]
fn a_face_at_a_section_edge_reads_the_next_section() {
    let mut w = World::new();
    w.set_block(15, 5, 8, STONE);
    light_slab(&mut w, 6..=6, 0, 0);
    for z in 7..=9 {
        w.set_block_light_at(16, 6, z, 12);
    }
    assert!(w.has_chunk(1, 0, 0));
    let lights = |smooth| {
        let m = build_chunk_meshes(0, 0, 0, &w, &registry(smooth, false));
        stone_lights(&m, Face::Top)
    };
    let on = lights(true);
    assert_eq!(on.len(), 4);
    for (p, light) in on {
        let want = if p[0] == 16.0 { 72.0 / 180.0 } else { 0.0 };
        assert_eq!(light, (want, 0.0), "{p:?}");
    }
    assert!(lights(false).iter().all(|(_, light)| *light == (0.0, 0.0)));
}

/// FNV-1a over every byte of a mesh: vertices, then indices.
fn digest(hash: &mut u64, mesh: &ChunkMesh) {
    let bytes = bytemuck::cast_slice::<_, u8>(&mesh.vertices)
        .iter()
        .chain(bytemuck::cast_slice::<u32, u8>(&mesh.indices));
    for &b in bytes {
        *hash ^= u64::from(b);
        *hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
}

/// A busy section and its one-cell shell: blocks of every face class and
/// a different light level in every cell, from a fixed seed.
fn busy_world() -> World {
    let palette = [AIR, AIR, AIR, AIR, STONE, DIRT, block::GLASS, block::WATER, block::OAK_LEAVES, block::STONE_SLAB];
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = move |n: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % n
    };
    let mut w = World::new();
    for y in -1..=16 {
        for z in -1..=16 {
            for x in -1..=16 {
                w.set_block(x, y, z, palette[next(palette.len() as u64) as usize]);
                w.set_block_light_at(x, y, z, next(16) as u8);
                w.set_sky_light_at(x, y, z, next(16) as u8);
            }
        }
    }
    w
}

/// The section's meshes with smooth light off, hashed with contact shading
/// off and then on (with fast leaves). The values were taken from the mesher
/// before smooth light existed, so "off" stays today's mesh byte for byte.
#[test]
fn smooth_light_off_is_byte_identical_to_the_flat_mesher() {
    let w = busy_world();
    let mut hashes = Vec::new();
    for shade in [false, true] {
        let mut reg = BlockRegistry::new();
        reg.set_contact_shading(shade);
        reg.set_leaves_fast(shade);
        let m = build_chunk_meshes(0, 0, 0, &w, &reg);
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        for mesh in [&m.opaque, &m.transparent, &m.water, &m.cutout] {
            digest(&mut hash, mesh);
        }
        hashes.push((hash, m.opaque.indices.len()));
    }
    assert_eq!(hashes, [(508_461_429_231_615_801, 37_974), (14_375_767_221_904_440_484, 45_282)]);
}
