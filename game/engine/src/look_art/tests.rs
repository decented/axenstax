use super::*;
use crate::texture_registry::texture_index;

#[test]
fn every_built_in_tile_decodes_to_a_known_16_pixel_layer() {
    let decoded = decoded();
    assert_eq!(decoded.len(), TILES.len(), "every tile decodes");
    for t in &decoded {
        assert_eq!((t.width, t.height), (16, 16), "{}", t.key);
        assert!(texture_index(&t.key).is_some(), "{} names no layer", t.key);
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn every_asset_file_is_listed() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/look/blocks");
    let mut files: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().trim_end_matches(".png").to_string())
        .collect();
    files.sort();
    let mut listed: Vec<String> = TILES.iter().map(|(k, _)| k.trim_start_matches("blocks/").to_string()).collect();
    listed.sort();
    assert_eq!(files, listed, "assets/look/blocks and look_art::TILES must agree");
}

#[test]
fn variant_layers_are_the_named_keys_and_the_shader_agrees() {
    let names = [
        "blocks/grass_top_b", "blocks/grass_top_c", "blocks/grass_top_d",
        "blocks/dirt_b", "blocks/dirt_c", "blocks/stone_b", "blocks/stone_c",
    ];
    let layers: Vec<u32> = VARIANTS.iter().flat_map(|(_, v)| v.iter().copied()).collect();
    let by_key: Vec<u32> = names.iter().map(|k| texture_index(k).unwrap()).collect();
    assert_eq!(layers, by_key);
    let src = include_str!("../shader.wgsl");
    for line in [
        "return select(select(select(25, 24, k == 1u), 23, k == 0u), 2, k == 3u);",
        "if (layer == 1) { return select(select(27, 26, k == 0u), 1, k == 2u); }",
        "return select(select(29, 28, k == 0u), 0, k == 2u);",
        "if (layer > 2) { return layer; }",
    ] {
        assert!(src.contains(line), "shader.wgsl is missing `{line}`");
    }
}

#[test]
fn procedural_variants_copy_their_base_so_classic_shows_no_change() {
    let layers = crate::texture_gen::generate_textures();
    for &(base, variants) in VARIANTS {
        for &v in variants {
            assert_eq!(layers[v as usize], layers[base as usize], "layer {v}");
        }
    }
}

#[test]
fn the_built_in_look_replaces_every_tile_and_classic_none() {
    let procedural = crate::texture_gen::generate_textures();
    set_classic(true);
    let mut classic = procedural.clone();
    assert_eq!(apply(&mut classic), 0);
    assert_eq!(classic, procedural);
    set_classic(false);
    let mut look = procedural.clone();
    assert_eq!(apply(&mut look), TILES.len());
    let grass = texture_index("blocks/grass_top").unwrap() as usize;
    assert_ne!(look[grass], procedural[grass]);
}

#[test]
fn ore_overlays_are_the_named_keys_and_the_shader_agrees() {
    let src = include_str!("../shader.wgsl");
    let names = ["coal_ore", "iron_ore", "copper_ore", "diamond_ore", "nitre_ore", "magnesium_ore", "brimstone"];
    assert_eq!(ORE_OVERLAYS.len(), names.len());
    for (&(ore, first), name) in ORE_OVERLAYS.iter().zip(names) {
        for i in 0..ORE_OVERLAY_COUNT {
            let key = format!("blocks/{name}_overlay_{}", i + 1);
            assert_eq!(texture_index(&key), Some(first + i), "{key}");
        }
        let line = format!("case {ore}: {{ return {first}; }}");
        assert!(src.contains(&line), "shader.wgsl is missing `{line}`");
    }
}

#[test]
fn procedural_ore_overlays_copy_the_ore_so_classic_still_shows_ore() {
    let layers = crate::texture_gen::generate_textures();
    for &(ore, first) in ORE_OVERLAYS {
        for i in 0..ORE_OVERLAY_COUNT {
            assert_eq!(layers[(first + i) as usize], layers[ore as usize]);
        }
    }
}

#[test]
fn tall_grass_tufts_are_the_named_keys_and_the_shader_agrees() {
    let (base, tufts) = TALL_GRASS;
    assert_eq!(texture_index("blocks/tall_grass"), Some(base));
    assert_eq!(texture_index("blocks/tall_grass_b"), Some(tufts[0]));
    assert_eq!(texture_index("blocks/tall_grass_c"), Some(tufts[1]));
    let src = include_str!("../shader.wgsl");
    assert!(src.contains("if ((in.tex_layer & LEAF_LAYER_MASK) == 103u) {"));
    assert!(src.contains("select(select(65u, 64u, k == 1u), 103u, k == 0u)"));
    let layers = crate::texture_gen::generate_textures();
    for t in tufts {
        assert_eq!(layers[t as usize], layers[base as usize], "classic copies tall grass");
    }
}
