//! Compare the same standing views with and without corner shading. Use
//! the real preset and live settings paths without writing preferences.

use super::*;
use crate::graphics_settings::GraphicsPreset;

#[test]
#[ignore = "GPU comparison, requires AXENSTAX_VALLEY_SHOTS for the images"]
fn game_harness_millrace_contact_shading() {
    let Some(dir) = std::env::var_os("AXENSTAX_VALLEY_SHOTS").filter(|s| !s.is_empty()) else {
        return;
    };
    let out = Path::new(&dir);
    std::fs::create_dir_all(out).unwrap();
    let _worlds = save::WorldsRootGuard::new("millrace-contact");
    let mut hg = boot();
    hg.ticks(2);
    let (x, y, z) = cell(FIRE);
    let key = World::block_to_chunk(x, y, z);
    hg.state.graphics.auto_quality = false;
    hg.state.graphics.apply_preset(GraphicsPreset::Medium);
    hg.state.sync_graphics_to_engine();
    assert!(hg.state.registry.contact_shading());
    for (enabled, label) in [(false, "off"), (true, "on")] {
        let s = &mut hg.state;
        s.graphics.contact_shading = enabled;
        s.sync_graphics_to_engine();
        assert_eq!(s.registry.contact_shading(), enabled);
        assert!(s.dirty_mesh_chunks.contains(&key), "the visible bothy is queued");
        // Drain once for the comparison instead of rendering hundreds of
        // intervening frames. Normal play keeps the per-frame budget.
        s.process_dirty_meshes(usize::MAX);
        let reference = crate::mesh::build_chunk_meshes(key.0, key.1, key.2, &s.world, &s.registry);
        assert_eq!(
            s.renderer.chunk_meshes[&key].index_count as usize,
            reference.opaque.indices.len()
        );
        s.sync_mesh_settings();
        assert!(s.dirty_mesh_chunks.is_empty(), "applying twice is a no-op");
        for (name, clock, from, target) in [
            ("steps", 12000, (-8, 0, 5), (-9, -2, 8)),
            ("bothy", 18000, (-1, 1, 0), (-5, 1, 1)),
            ("fire", 22400, (-4, 1, 1), (-6, 1, 2)),
        ] {
            hg.state.write_clock(clock, 0);
            snap(&mut hg, out, &format!("contact-{name}-{label}"), Some((from, target)));
        }
    }
    // Every preset turns it on: switch it off by hand, then pick Low.
    hg.state.graphics.contact_shading = false;
    hg.state.sync_graphics_to_engine();
    hg.state.process_dirty_meshes(usize::MAX);
    hg.state.graphics.apply_preset(GraphicsPreset::Low);
    hg.state.sync_graphics_to_engine();
    assert!(hg.state.registry.contact_shading());
    assert!(hg.state.dirty_mesh_chunks.contains(&key));
}
