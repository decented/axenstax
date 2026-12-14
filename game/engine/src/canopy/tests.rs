use super::*;
use crate::block::BlockRegistry;
use crate::mesh::{self, LEAF_FILL_FLAG};
use crate::texture_registry;

const MASK: u32 = 3 << 26;

#[test]
fn the_first_day_is_unaltered_and_the_whole_cycle_is_continuous() {
    let w = World::new();
    let stock = Stock([true; 3]);
    let read = |t| stock.phases(&w, t);
    for tick in [0, 1, DAY / 2, DAY, YEAR, YEAR + DAY] {
        assert_eq!(read(tick), [0.0; 3]);
    }
    let [oak, birch, dark] = read(3 * DAY);
    assert_eq!(birch, 1.0);
    assert!(0.0 < dark && dark < oak && oak < birch);
    assert_eq!(read(11 * DAY / 2), [2.0; 3]);
    assert_eq!(read(7 * DAY), [3.0; 3]);
    assert_eq!(read(u64::MAX), read(u64::MAX % YEAR));
    let mut previous = [0.0; 3];
    for tick in 1..=YEAR {
        let now = read(tick);
        for (a, b) in previous.into_iter().zip(now) {
            let d = (b - a).abs();
            let d = if tick == YEAR { 4.0 - d } else { d };
            assert!(d < 0.000_07, "unexpected colour jump at tick {tick}: {a} to {b}");
        }
        previous = now;
    }
}

#[test]
fn a_visit_uses_the_wire_clock_and_never_a_local_or_backwards_sun_dial() {
    let mut clock = VisitorClock::default();
    assert_eq!(clock.tick(), 0);
    let mut w = World::new();
    let stock = Stock([true; 3]);
    for tick in [3 * DAY, 3 * DAY + 1, 3 * DAY + 5, 3 * DAY + 21] {
        clock.observe(tick);
        assert_eq!(clock.tick(), tick);
        assert_eq!(stock.phases(&w, clock.tick()), stock.phases(&w, tick));
    }
    clock.observe(0);
    assert_eq!(clock.tick(), 3 * DAY + 21);
    clock.observe(u64::MAX);
    assert_eq!(clock.tick(), 3 * DAY + 81);
    w.is_workshop = true;
    assert_eq!(stock.phases(&w, clock.tick()), [0.0; 3]);
    w.is_workshop = false;
    w.world_type = "flat".into();
    assert_eq!(stock.phases(&w, clock.tick()), [0.0; 3]);
}

#[test]
fn seasonal_palettes_keep_the_stock_speckle_in_gamut_and_close_in_luminance() {
    use glam::Vec3;

    // Intermediate seasons, distant mips and sheltered faces are blends of
    // these extremes. Check every stock texel before the normal light rule.
    let shader = include_str!("../shader.wgsl");
    let autumn = [[1.1, -0.21, 0.065], [1.04, -0.07, 0.015], [1.22, -0.35, 0.085]];
    let luminance = Vec3::new(0.2126, 0.7152, 0.0722);
    for (layer, turn) in STOCK.into_iter().zip(autumn) {
        let art = crate::texture_gen::deciduous_leaves(layer);
        for shift in [turn, [0.18, -0.16, 0.13], [0.09, 0.1, 0.02]] {
            let [r, g, b] = shift;
            assert!(shader.contains(&format!("vec3<f32>({r:?}, {g:?}, {b:?})")));
            for px in art.chunks_exact(4).filter(|px| px[3] != 0) {
                let base = Vec3::from_array([px[0], px[1], px[2]].map(|channel| {
                    let x = f32::from(channel) / 255.0;
                    if x <= 0.04045 {
                        x / 12.92
                    } else {
                        ((x + 0.055) / 1.055).powf(2.4)
                    }
                }));
                let colour = base + Vec3::from_array(shift) * base.y;
                assert!(colour.min_element() >= 0.0 && colour.max_element() <= 1.0);
                let ratio = colour.dot(luminance) / base.dot(luminance);
                assert!(
                    (0.75..=1.25).contains(&ratio),
                    "layer {layer}, relative luminance {ratio}"
                );
            }
        }
    }
}

#[test]
fn only_unmodified_static_leaf_art_gets_a_season_even_in_a_high_resolution_pack() {
    let mut art = crate::texture_gen::generate_textures();
    assert_eq!(Stock::from_atlas(&art, &[]).0, [true; 3]);
    for layer in STOCK {
        let tile = &mut art[layer as usize];
        *tile = texture_registry::scale_layer(tile, 16, 128);
    }
    assert_eq!(Stock::from_atlas(&art, &[]).0, [true; 3]);
    art[block::TEX_OAK_LEAVES as usize][17] ^= 1;
    let animated = AnimatedTexture {
        layer_index: block::TEX_DARK_OAK_LEAVES,
        frames: Vec::new(),
        schedule: vec![(0, 1), (1, 1)],
    };
    let stock = Stock::from_atlas(&art, &[animated]);
    assert_eq!(stock.phases(&World::new(), 3 * DAY), [0.0, 1.0, 0.0]);
    assert_eq!(Stock::from_atlas(&[], &[]).0, [false; 3]);
}

/// Inspect the actual greedy outputs. Return one texture word per emitted top face.
fn tops(w: &World, fast: bool) -> Vec<u32> {
    let mut reg = BlockRegistry::new();
    reg.set_leaves_fast(fast);
    let meshes = mesh::build_chunk_meshes(0, 0, 0, w, &reg);
    let verts = if fast {
        &meshes.opaque.vertices
    } else {
        &meshes.transparent.vertices
    };
    verts
        .chunks_exact(4)
        .filter(|q| q[0].normal == [0.0, 1.0, 0.0])
        .map(|q| {
            assert!(q.iter().all(|v| v.tex_layer == q[0].tex_layer));
            q[0].tex_layer
        })
        .collect()
}

fn row() -> World {
    let mut w = World::new();
    for x in 3..=5 {
        w.set_block(x, 6, 7, block::OAK_LEAVES);
        w.set_sky_light_at(x, 7, 7, 15);
    }
    w
}

fn assert_hedge(w: &World) {
    for fast in [false, true] {
        let layer = block::TEX_OAK_LEAVES | if fast { LEAF_FILL_FLAG } else { 0 };
        let mut got = tops(w, fast);
        got.sort_unstable();
        assert_eq!(
            got,
            [layer, layer | layer_bits(1)],
            "same colour and provenance must merge, hedges stay separate"
        );
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_placed_hedge_keeps_its_colour_across_eviction_wire_and_a_real_world_restart() {
    use crate::server::GameServer;
    let _root = crate::save::WorldsRootGuard::new("canopy-hedge");
    let mut host = GameServer::new(0, "grove".into(), 42);
    host.tick_counter = DAY * 3;
    host.world = row();
    for fast in [false, true] {
        assert_eq!(tops(&host.world, fast).len(), 1, "the unbroken crown still merges");
    }
    let w = &mut host.world;
    w.place_player_block(5, 6, 7, block::OAK_LEAVES);
    assert_hedge(w);
    assert!(w.evict_column(0, 0));
    assert!(w.restore_column(0, 0));
    assert_hedge(w);

    let bytes = w.get_chunk(0, 0, 0).unwrap().wire_bytes();
    let mut visitor = World::new();
    visitor.insert_chunk(0, 0, 0, Chunk::from_wire_bytes(&bytes).unwrap());
    crate::lighting::initial_sky_light_for_column(&mut visitor, 0, 0, (0, 15), &BlockRegistry::new());
    assert_hedge(&visitor);
    host.try_save().unwrap();
    drop(host);

    let mut back = GameServer::new(0, "grove".into(), 42);
    back.render_distance = 0;
    back.initial_load().unwrap();
    assert_eq!(back.tick_counter, DAY * 3);
    assert!(back.world.is_placed(5, 6, 7));
    assert!(!back.world.is_placed(4, 6, 7));
    // A real restart also rebuilds sky light. Read the meshes from that result.
    assert_hedge(&back.world);
}

#[test]
fn unclassified_remote_leaf_edits_affect_only_rendering_until_a_fresh_section_arrives() {
    let mut w = row();
    let before = w.get_chunk(0, 0, 0).unwrap().wire_bytes();
    w.preserve_leaf_colour(5, 6, 7);
    assert_hedge(&w);
    assert!(!w.is_placed(5, 6, 7));
    assert_eq!(w.get_chunk(0, 0, 0).unwrap().wire_bytes(), before);
    w.insert_chunk(0, 0, 0, Chunk::from_wire_bytes(&before).unwrap());
    for x in 3..=5 {
        w.set_sky_light_at(x, 7, 7, 15);
    }
    assert_eq!(tops(&w, false), [block::TEX_OAK_LEAVES | layer_bits(1)]);
}

#[test]
fn only_the_three_outdoor_canopies_are_marked_in_either_detail_mode() {
    let ids = [block::OAK_LEAVES, block::BIRCH_LEAVES, block::DARK_OAK_LEAVES];
    let chunk = Chunk::new();
    for id in 0..BlockRegistry::new().len() as BlockId {
        if !ids.contains(&id) {
            assert_eq!(tag(id, 15, &chunk, (0, 0, 0)), 0, "unexpected seasonal block {id}");
        }
    }
    for (i, id) in ids.into_iter().enumerate() {
        let mut w = World::new();
        w.set_block(3, 6, 7, id);
        w.set_block_light_at(3, 7, 7, 15);
        for fast in [false, true] {
            let layer = STOCK[i] | if fast { LEAF_FILL_FLAG } else { 0 };
            w.set_sky_light_at(3, 7, 7, 7);
            assert_eq!(tops(&w, fast), [layer], "torch-lit interiors keep their colour");
            w.set_sky_light_at(3, 7, 7, 15);
            assert_eq!(tops(&w, fast), [layer | layer_bits(i as u8 + 1)]);
        }
    }
}

#[test]
fn a_workshop_face_replaces_the_leaf_colour_in_both_passes() {
    use crate::override_registry::{AuthoredFaces, NamedDesign};
    let mut w = row();
    let base = crate::texture_gen::texture_count();
    w.override_registry.add_block_design(
        block::OAK_LEAVES,
        NamedDesign {
            id: 0,
            name: "Ink".into(),
            faces: Some(AuthoredFaces::solid([10, 24, 88, 255])),
            micro_model: None,
            author_npub: String::new(),
            derivation_chain: Vec::new(),
        },
        base,
    );
    assert_eq!(tops(&w, false), [base]);
    assert_eq!(tops(&w, true), [base | LEAF_FILL_FLAG]);
}

#[test]
fn canopy_bits_avoid_contact_light_sprites_and_real_layers_and_wgsl_validates_for_webgpu() {
    assert_eq!(MASK, layer_bits(3));
    assert_eq!(
        MASK & (0xffff
            | LEAF_FILL_FLAG
            | mesh::DARK_FLAG
            | mesh::CUTOUT_FLAG
            | mesh::GREY_FLAG
            | crate::world_light::AVATAR_BLOCK_BITS
            | (3 << 24)),
        0
    );
    assert_eq!(mesh::Vertex::layout().array_stride, 44);
    let src = include_str!("../shader.wgsl");
    let module = naga::front::wgsl::parse_str(src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(src)));
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::default(),
    )
    .validate(&module)
    .expect("baseline WGSL with no additional device capabilities");
    assert!(src.contains("(in.tex_layer >> 26u) & 3u"));
    assert!(src.contains("let alpha = sample_block(in).a;"));
    assert_eq!(src.matches("canopy_colour(in, tex_color.rgb)").count(), 2);
}
