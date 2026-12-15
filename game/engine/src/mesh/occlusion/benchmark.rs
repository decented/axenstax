//! Same world, lights and mesher with one setting changed. CPU only.
//! Time the central 3×3 columns with a loaded border on every side.

use super::*;
use crate::biome::{BiomeGenerator, Generator};
use crate::stream_mesh::{MeshPolicy, SectionKind, build_sections, plan_stream_meshes, section_kind};
use crate::{chunk_stream, lighting, millrace, save::WorldMeta, spawn_pref::SpawnPref};
use std::time::Instant;

#[test]
#[ignore = "CPU rehearsal for contact shading, run alone in release mode with --nocapture"]
fn millrace_contact_shading_mesh_cost() {
    let mut on = BlockRegistry::new();
    on.set_contact_shading(true);
    compare("Contact shading", on);
}

/// Spec 03 §4.3. Smooth light alone against the flat mesher.
#[test]
#[ignore = "CPU rehearsal for smooth light, run alone in release mode with --nocapture"]
fn millrace_smooth_light_mesh_cost() {
    let mut on = BlockRegistry::new();
    on.set_smooth_light(true);
    compare("Smooth light", on);
}

/// Mesh the same lit site with the plain registry and with `on`.
fn compare(what: &str, on: BlockRegistry) {
    let mut meta = WorldMeta::new(millrace::NAME);
    meta.world_type = millrace::OPTION.into();
    meta.pace = 2;
    assert_eq!(
        millrace::configure_new(&mut meta, SpawnPref::Default),
        SpawnPref::Millrace
    );
    let mut world = World::new();
    world.apply_meta_rules(&meta);
    let bg = BiomeGenerator::new(meta.seed, Generator::V4);
    let columns = chunk_stream::spawn_pregen_columns(&world, &bg);
    for (x, z) in columns {
        world.generate_column(x, z, &bg);
    }
    assert!(millrace::install(&mut world, &mut hecs::World::new(), &bg));
    let off = BlockRegistry::new();
    let (cx, cz) = columns[4];
    let mut area = Vec::new();
    for x in cx - 2..=cx + 2 {
        for z in cz - 2..=cz + 2 {
            if !columns.contains(&(x, z)) {
                world.generate_column(x, z, &bg);
            }
            area.push((x, z));
        }
    }
    for &(x, z) in &area {
        lighting::run_initial_pass_for_column(&mut world, x, z, &off);
    }
    let kind = |pos| section_kind(&world, pos);
    let positions: Vec<_> = columns
        .into_iter()
        .flat_map(|(x, z)| (0..=crate::world::MAX_CHUNK_Y).map(move |y| (x, y, z)))
        .filter(|&p| kind(p) == SectionKind::Solid)
        .collect();
    let run = |registry: &BlockRegistry| {
        let mut opaque = 0;
        let mut other = 0;
        let start = Instant::now();
        build_sections(&world, registry, &positions, |_, mesh| {
            opaque += mesh.opaque.indices.len() / 3;
            other += (mesh.transparent.indices.len() + mesh.water.indices.len() + mesh.cutout.indices.len()) / 3;
            std::hint::black_box(mesh);
        });
        (
            start.elapsed().as_secs_f64() * 1e6 / positions.len() as f64,
            opaque,
            other,
        )
    };
    let (_, before, rest) = run(&off);
    let (_, after, others) = run(&on);
    assert_eq!(rest, others, "water, glass and cutout triangle counts");
    assert!(
        after > before && before > 0,
        "{what} gradients must reach the real site"
    );
    let mut times = [[0.0; 9]; 2];
    for i in 0..9 {
        // Alternate order to reduce warm-up and clock-speed bias. Keep
        // timing out of assertions, especially on a busy build machine.
        for j in [i % 2, 1 - i % 2] {
            let (t, triangles, _) = run([&off, &on][j]);
            assert_eq!(triangles, [before, after][j]);
            times[j][i] = t;
        }
    }
    let [a, b] = times.map(|mut runs| {
        runs.sort_by(f64::total_cmp);
        runs[4]
    });
    let batch = [(cx, cz), (cx, cz + 1), (cx + 1, cz), (cx + 1, cz + 1)];
    let plan = |corners| {
        plan_stream_meshes(
            &batch,
            MeshPolicy {
                corners,
                ..MeshPolicy::STREAMING
            },
            |x, z| area.contains(&(x, z)),
            kind,
        )
    };
    let (p, q) = (plan(false), plan(true));
    assert_eq!(p.now, q.now, "unchanged inline streaming budget");
    eprintln!(
        "{what}: Millrace {} sections, off -> on. Median {:.1} -> {:.1} µs/section ({:.2}x), opaque {} -> {} triangles ({:.2}x), other {}. 2x2 stream {} now, {} -> {} deferred.",
        positions.len(),
        a,
        b,
        b / a,
        before,
        after,
        after as f64 / before as f64,
        rest,
        p.now.len(),
        p.later.len(),
        q.later.len(),
    );
}
