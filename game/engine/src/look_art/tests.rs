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
    fn walk(dir: &std::path::Path, root: &std::path::Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let path = e.unwrap().path();
            if path.is_dir() {
                walk(&path, root, out);
            } else if path.extension().is_some_and(|x| x == "png") {
                let rel = path.strip_prefix(root).unwrap().with_extension("");
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/look");
    let mut files = Vec::new();
    walk(&root, &root, &mut files);
    files.sort();
    for key in &files {
        assert!(texture_index(key).is_some(), "assets/look/{key}.png names no texture layer");
    }
    let listed: Vec<String> = TILES.iter().map(|(k, _)| k.to_string()).collect();
    assert_eq!(files, listed, "assets/look and look_art::TILES must agree: run tools/look/list-tiles.py");
}

#[test]
fn variant_layers_are_the_named_keys_and_the_shader_agrees() {
    let names: &[(&str, &[&str])] = &[
        ("grass_top", &["grass_top_b", "grass_top_c", "grass_top_d"]),
        ("dirt", &["dirt_b", "dirt_c"]),
        ("stone", &["stone_b", "stone_c"]),
        ("sand", &["sand_b", "sand_c"]),
        ("gravel", &["gravel_b", "gravel_c"]),
        ("snow", &["snow_b"]),
        ("sandstone", &["sandstone_b"]),
        ("pure_deepslate", &["pure_deepslate_b", "pure_deepslate_c"]),
        ("cobblestone", &["cobblestone_b"]),
    ];
    assert_eq!(VARIANTS.len(), names.len());
    let src = include_str!("../shader.wgsl");
    for (&(base, variants), (bname, vnames)) in VARIANTS.iter().zip(names) {
        assert_eq!(texture_index(&format!("blocks/{bname}")), Some(base), "{bname}");
        let by_key: Vec<u32> = vnames.iter().map(|k| texture_index(&format!("blocks/{k}")).unwrap()).collect();
        assert_eq!(variants, by_key.as_slice(), "{bname}");
        // The shader takes a family's variants as a run: they are consecutive.
        for w in variants.windows(2) {
            assert_eq!(w[1], w[0] + 1, "{bname}'s variants are consecutive");
        }
        let line = format!("case {base}: {{ return vec2<i32>({}, {}); }}", variants[0], variants.len());
        assert!(src.contains(&line), "shader.wgsl is missing `{line}`");
    }
    assert_eq!(src.matches("{ return vec2<i32>(").count(), VARIANTS.len() + 1, "one case per family and the default");
}

/// The picks the shader makes, on the CPU: the base or one of its run, evenly.
#[test]
fn variant_layer_picks_the_base_or_one_of_its_run() {
    let pick = |layer: u32, h: u32| -> u32 {
        match VARIANTS.iter().find(|(b, _)| *b == layer) {
            None => layer,
            Some((_, v)) => {
                let k = h % (v.len() as u32 + 1);
                if k == v.len() as u32 { layer } else { v[0] + k }
            }
        }
    };
    // As the old grass/dirt/stone picks did.
    assert_eq!((0..4).map(|h| pick(2, h)).collect::<Vec<_>>(), [23, 24, 25, 2]);
    assert_eq!((0..3).map(|h| pick(1, h)).collect::<Vec<_>>(), [26, 27, 1]);
    assert_eq!((0..3).map(|h| pick(0, h)).collect::<Vec<_>>(), [28, 29, 0]);
    assert_eq!(pick(crate::block::TEX_OAK_PLANKS, 7), crate::block::TEX_OAK_PLANKS);
    let src = include_str!("../shader.wgsl");
    for line in [
        "let k = i32(h % u32(run.y + 1));",
        "return select(run.x + k, layer, k == run.y);",
        "if (run.y == 0) { return layer; }",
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
    // A full-inventory key with no file shows its source's built-in tile.
    for &(key, source, how) in CLASSIC {
        let has = |k: &str| TILES.iter().any(|&(t, _)| t == k);
        if !has(key) && has(source) {
            let (to, from) = (texture_index(key).unwrap() as usize, texture_index(source).unwrap() as usize);
            assert_eq!(look[to], how.bake(&look[from]), "{key}");
        }
    }
}

#[test]
fn every_full_inventory_key_has_one_classic_row_and_its_source_is_a_drawn_layer() {
    let keys = crate::texture_registry::texture_keys();
    let reused = [66, 72, 78, 104, 205, 206];
    let start = crate::texture_gen::FULL_LAYER_START as usize;
    let mut new: Vec<&str> = reused.iter().map(|&i| keys[i]).collect();
    new.extend(keys[start..].iter().copied().filter(|k| !k.starts_with("_free/")));
    let rows: Vec<&str> = CLASSIC.iter().map(|r| r.0).collect();
    let mut a = new.clone();
    let mut b = rows.clone();
    a.sort_unstable();
    b.sort_unstable();
    assert_eq!(a, b, "every new layer has exactly one CLASSIC row");
    for &(key, source, _) in CLASSIC {
        assert!(!source.starts_with('_'), "{key} copies a filler");
        assert!(!rows.contains(&source), "{key} copies another new layer");
    }
    // The free slots follow the named ones.
    let free = keys[start..].iter().position(|k| k.starts_with("_free/")).unwrap() + start;
    assert!(keys[free..].iter().all(|k| k.starts_with("_free/")));
}

#[test]
fn classic_layers_are_their_source_tiles_so_classic_is_unchanged() {
    let layers = crate::texture_gen::generate_textures();
    for &(key, source, how) in CLASSIC {
        let (to, from) = (texture_index(key).unwrap() as usize, texture_index(source).unwrap() as usize);
        assert_eq!(layers[to], how.bake(&layers[from]), "{key}");
        if how == Classic::Copy {
            assert_eq!(layers[to], layers[from], "{key}");
        }
    }
}

#[test]
fn the_deepslate_and_blight_bakes_match_the_old_shader_tints() {
    // Cobbled deepslate: (0.42, 0.42, 0.47) in linear light; the blight: luminance x 0.85.
    let px = |rgb: [u8; 3]| vec![rgb[0], rgb[1], rgb[2], 200];
    let d = Classic::Deepslate.bake(&px([255, 255, 255]));
    assert_eq!(&d[..4], &[173, 173, 182, 200], "white darkened, a little cooler, alpha kept");
    let g = Classic::Blight.bake(&px([0, 255, 0]));
    assert_eq!(g[0], g[1]);
    assert_eq!(g[1], g[2]);
    assert_eq!(Classic::Copy.bake(&px([1, 2, 3])), px([1, 2, 3]));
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
