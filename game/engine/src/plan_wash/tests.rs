//! Tier 3 S6a — the wash (unit): the plan's "Wash (unit)" group.

use super::*;
use crate::block;
use crate::plan::{content_hash, marker, CapturedCell, DerivationLink, DevelopState, PlanData, PlanKind, PlanLicense};

fn link(name: &str, author: &str, hash: [u8; 32]) -> DerivationLink {
    DerivationLink {
        author_npub: author.to_string(),
        plan_name: name.to_string(),
        license: PlanLicense::default(),
        captured_at: 0,
        plan_hash: hash,
    }
}

/// A one-cell stone Plan, 1 x 1 x 1, version 1. Its design hash names it "Wren Hall" (computed outside the
/// engine from B §3.2's formula).
fn one_cell() -> PlanData {
    PlanData {
        mark: None,
        version: 1,
        name: "One".into(),
        author_npub: String::new(),
        license: PlanLicense::default(),
        derivation_chain: Vec::new(),
        is_master: true,
        width: 1,
        depth: 1,
        height: 1,
        cells: vec![CapturedCell { rx: 0, ry: 0, rz: 0, block_id: block::STONE, meta: 0 }],
        authored_in: "survival".into(),
        develop_state: DevelopState::Developed,
        kind: PlanKind::Building,
        marker: None,
    }
}

/// A hash whose first two bytes are `a`, `b` and whose third is `tag`.
fn hash(a: u8, b: u8, tag: u8) -> [u8; 32] {
    let mut h = [tag; 32];
    h[0] = a;
    h[1] = b;
    h
}

/// A three-generation Plan: grandparent, parent, self; the self link holds the Plan's own content hash.
fn three_generations() -> PlanData {
    let mut p = PlanData::debug_3x3_stone();
    p.name = "My Lovely House".into();
    let own = content_hash(&p);
    p.derivation_chain = vec![
        link("Grandma's Barn", "npub1grandma", hash(0, 0, 1)),
        link("Dad's Shed", "npub1dad", hash(7, 11, 2)),
        link("My Lovely House", "", own),
    ];
    p
}

#[test]
fn a_washed_plan_holds_no_typed_text() {
    let fields: [(&str, fn(&mut PlanData, &str)); 7] = [
        ("SENTINEL-TITLE", |p, s| p.name = s.into()),
        ("SENTINEL-AUTHOR", |p, s| p.author_npub = s.into()),
        ("SENTINEL-ORIGIN", |p, s| p.authored_in = s.into()),
        ("SENTINEL-SELF-NAME", |p, s| p.derivation_chain[2].plan_name = s.into()),
        ("SENTINEL-SELF-AUTHOR", |p, s| p.derivation_chain[2].author_npub = s.into()),
        ("SENTINEL-PARENT-NAME", |p, s| p.derivation_chain[1].plan_name = s.into()),
        ("SENTINEL-PARENT-AUTHOR", |p, s| p.derivation_chain[1].author_npub = s.into()),
    ];
    let contains = |hay: &[u8], needle: &str| hay.windows(needle.len()).any(|w| w == needle.as_bytes());
    // One field at a time: the original's bytes carry the marker string, the washed copy's do not.
    for (sentinel, set) in fields {
        let mut p = three_generations();
        set(&mut p, sentinel);
        assert!(contains(&bincode::serialize(&p).unwrap(), sentinel), "{sentinel}: the original carries it");
        let w = bincode::serialize(&washed(&p)).unwrap();
        assert!(!contains(&w, sentinel), "{sentinel} survived the wash");
    }
    // And all at once.
    let mut p = three_generations();
    for (sentinel, set) in fields {
        set(&mut p, sentinel);
    }
    let w = bincode::serialize(&washed(&p)).unwrap();
    for (sentinel, _) in fields {
        assert!(!contains(&w, sentinel), "{sentinel} survived the wash of every field at once");
    }
    assert!(!contains(&w, "SENTINEL"), "no part of any typed string");
}

#[test]
fn washing_is_idempotent() {
    let mut empty_chain = one_cell();
    empty_chain.authored_in = "workshop".into();
    let mut latent = three_generations();
    latent.develop_state = DevelopState::Latent { exposure_ticks: 7 };
    for p in [three_generations(), empty_chain, latent, crate::satoshi::starter_hut_plan()] {
        let once = washed(&p);
        assert_eq!(washed(&once), once);
        assert!(is_washed(&once));
        assert!(!is_washed(&p), "a Plan with a typed title is not its own wash");
    }
}

#[test]
fn washing_keeps_the_design_the_sizes_the_cell_order_and_every_links_hash() {
    let mut licence = three_generations();
    licence.is_master = false;
    let mut latent = three_generations();
    latent.develop_state = DevelopState::Latent { exposure_ticks: 100 };
    latent.cells.swap(0, 8);
    for p in [three_generations(), licence, latent] {
        let w = washed(&p);
        assert_eq!((w.version, w.width, w.depth, w.height, w.kind), (p.version, p.width, p.depth, p.height, p.kind));
        assert_eq!(w.cells, p.cells, "the same cells in the same order");
        let hashes = |q: &PlanData| q.derivation_chain.iter().map(|l| l.plan_hash).collect::<Vec<_>>();
        assert_eq!(hashes(&w), hashes(&p), "the same chain hashes in the same order");
        assert_eq!(crate::plan_builds::build_key(&w), crate::plan_builds::build_key(&p));
        assert_eq!(crate::plan_builds::ancestors_of(&w), crate::plan_builds::ancestors_of(&p));
        assert_eq!(design_hash(&w), design_hash(&p));
    }
}

#[test]
fn each_link_is_named_from_its_own_hash() {
    let mut p = one_cell();
    p.derivation_chain = vec![
        link("first", "", hash(0, 0, 1)),
        link("second", "", hash(7, 11, 2)),
        link("third", "", hash(0x3F, 0x1F, 3)),
    ];
    let w = washed(&p);
    assert_eq!(w.name, "Wren Hall", "the title from the design hash");
    let names: Vec<&str> = w.derivation_chain.iter().map(|l| l.plan_name.as_str()).collect();
    assert_eq!(names, ["Long Hollow", "Amber Wood", "Sunny Steading"], "each link from its own hash");
}

#[test]
fn washing_sets_every_links_timestamp_to_zero_and_licence_to_the_default() {
    let mut p = three_generations();
    p.license = PlanLicense::Ccbynd;
    p.derivation_chain[1].captured_at = 1_700_000_000;
    p.derivation_chain[1].license = PlanLicense::AllRightsReserved;
    p.derivation_chain[0].captured_at = 5;
    p.derivation_chain[0].license = PlanLicense::CC0;
    let before = p.clone();
    let before_marker = marker(&p);
    let w = washed(&p);
    for (i, l) in w.derivation_chain.iter().enumerate() {
        assert_eq!(l.captured_at, 0, "link {i}");
        assert_eq!(l.license, PlanLicense::default(), "link {i}");
        assert!(l.author_npub.is_empty(), "link {i}");
    }
    assert_eq!(w.license, PlanLicense::default(), "the body's own licence");
    assert_eq!(p, before, "the original is untouched");
    assert_eq!(marker(&p), before_marker, "and so is its marker");
    assert_ne!(marker(&w), before_marker, "the washed body has its own");
}

#[test]
fn a_latent_wall_capture_washes_to_a_developed_art_plan() {
    let mut world = crate::world::World::new();
    for dx in 0..3 {
        for dy in 0..2 {
            world.set_block(5, 70 + dy, dx, block::STONE);
        }
    }
    let capture = crate::plan::capture_art(&world, (5, 70, 1), [1, 0, 0], "survival").expect("a wall capture");
    let p = capture.data;
    assert_eq!((p.kind, p.develop_state), (PlanKind::Art, DevelopState::Latent { exposure_ticks: 0 }));
    let w = washed(&p);
    assert_eq!((w.kind, w.develop_state), (PlanKind::Art, DevelopState::Developed));
    assert!(is_keepable(&w, blocks()), "and it is keepable");
}

#[test]
fn an_empty_chain_plan_washes_to_one_self_link_holding_its_original_content_hash() {
    let p = one_cell();
    let w = washed(&p);
    assert_eq!(w.derivation_chain.len(), 1);
    assert_eq!(w.derivation_chain[0].plan_hash, content_hash(&p));
    assert_eq!(crate::plan_builds::build_key(&w), crate::plan_builds::build_key(&p));
}

#[test]
fn a_copy_with_sixty_five_ancestors_keeps_all_sixty_five_links_and_credits_the_same_sixty_four_as_the_original() {
    let mut p = one_cell();
    p.derivation_chain = (0..65u8).map(|i| link(&format!("ancestor {i}"), "npub1someone", hash(i, i, i))).collect();
    p.derivation_chain.push(link("me", "", content_hash(&p)));
    let w = washed(&p);
    assert_eq!(w.derivation_chain.len(), 66, "all sixty-five ancestors and the self link");
    let credited = crate::plan_builds::ancestors_of(&w);
    assert_eq!(credited.len(), crate::plan_builds::MAX_ANCESTORS);
    assert_eq!(credited, crate::plan_builds::ancestors_of(&p), "the same sixty-four as the original");
}

#[test]
fn a_master_and_its_licence_copy_that_share_a_frozen_key_wash_to_one_body() {
    let master = three_generations();
    let mut licence = master.clone();
    licence.is_master = false; // as a vendor's Licence sale makes it (`vendor.rs`)
    assert_ne!(marker(&master), marker(&licence), "two bodies");
    assert_eq!(crate::plan_builds::build_key(&master), crate::plan_builds::build_key(&licence), "one frozen key");
    assert_eq!(washed(&master), washed(&licence));
    assert_eq!(marker(&washed(&master)), marker(&washed(&licence)));
}

#[test]
fn an_empty_chain_master_and_its_licence_copy_wash_to_two_bodies_with_their_own_keys() {
    let master = one_cell();
    let mut licence = master.clone();
    licence.is_master = false;
    let (wm, wl) = (washed(&master), washed(&licence));
    assert_ne!(marker(&wm), marker(&wl));
    assert_eq!(crate::plan_builds::build_key(&wm), crate::plan_builds::build_key(&master));
    assert_eq!(crate::plan_builds::build_key(&wl), crate::plan_builds::build_key(&licence));
    assert_ne!(crate::plan_builds::build_key(&wm), crate::plan_builds::build_key(&wl));
}

#[test]
fn a_creative_plan_washes_to_a_creative_origin_and_anything_else_to_survival() {
    for (origin, want) in [("creative", "creative"), ("survival", "survival"), ("Creative", "survival"), ("", "survival"), ("adventure", "survival")] {
        let mut p = one_cell();
        p.authored_in = origin.into();
        assert_eq!(washed(&p).authored_in, want, "{origin:?}");
    }
}

#[test]
fn the_design_hash_ignores_everything_a_person_typed() {
    let p = three_generations();
    let mut q = p.clone();
    q.name = "Another".into();
    q.author_npub = "npub1x".into();
    q.license = PlanLicense::CC0;
    q.derivation_chain.clear();
    q.is_master = false;
    q.authored_in = "creative".into();
    q.develop_state = DevelopState::Latent { exposure_ticks: 3 };
    q.kind = PlanKind::Art;
    assert_eq!(design_hash(&p), design_hash(&q));
    assert_eq!(design_hash(&p), design_hash(&washed(&p)));
}

#[test]
fn the_design_hash_of_a_fixed_plan_is_this_digest() {
    // SHA-256("AxeNStax/plan-design/v1" || 01 02 01 01 || 00 00 00 0100 || 01 00 00 2c01), computed outside
    // the engine (Python hashlib).
    let mut p = one_cell();
    p.width = 2;
    p.cells = vec![
        CapturedCell { rx: 0, ry: 0, rz: 0, block_id: 1, meta: 0 },
        CapturedCell { rx: 1, ry: 0, rz: 0, block_id: 300, meta: 0 },
    ];
    assert_eq!(hex::encode(design_hash(&p)), "d6a483ed022d2fcd18f1e4555e4c44c266da7fc0f10532ab7f0e3c63884d3732");
}

#[test]
fn it_changes_with_each_size_and_with_the_order_of_two_repeated_cells() {
    let base = one_cell();
    let h = design_hash(&base);
    for change in [|p: &mut PlanData| p.width += 1, |p: &mut PlanData| p.depth += 1, |p: &mut PlanData| p.height += 1, |p: &mut PlanData| p.version += 1] {
        let mut p = base.clone();
        change(&mut p);
        assert_ne!(design_hash(&p), h);
    }
    let mut a = base.clone();
    a.cells = vec![
        CapturedCell { rx: 0, ry: 0, rz: 0, block_id: block::STONE, meta: 0 },
        CapturedCell { rx: 0, ry: 0, rz: 0, block_id: block::OAK_PLANKS, meta: 0 },
    ];
    let mut b = a.clone();
    b.cells.reverse();
    assert_ne!(design_hash(&a), design_hash(&b), "two entries at one cell, in the other order");
}

#[test]
fn every_bundled_and_builtin_plan_is_sound_and_its_awarded_form_is_keepable() {
    let shipped = shipped_plans();
    assert_eq!(shipped.len(), 22, "18 bundled and 4 built in");
    for p in &shipped {
        assert!(is_sound(p, blocks()), "{} is sound", p.name);
        let a = award_shipped(p);
        assert!(is_award(&a), "{}", p.name);
        assert!(is_keepable(&a, blocks()), "{}'s awarded form is keepable", p.name);
        assert!(!is_award(p) || !p.is_master, "{}: a Master is never an award", p.name);
    }
}

/// `p` encoded and decoded again: a body as the keep would read it (`marker` is skipped by serde).
fn from_bytes(p: &PlanData) -> PlanData {
    bincode::deserialize(&bincode::serialize(p).unwrap()).unwrap()
}

#[test]
fn a_zero_size_an_empty_an_out_of_bounds_an_unknown_block_or_an_air_cell_body_is_unsound() {
    let good = washed(&one_cell());
    assert!(is_sound(&from_bytes(&good), blocks()));
    let cases: [(&str, fn(&mut PlanData)); 9] = [
        ("zero width", |p| p.width = 0),
        ("zero depth", |p| p.depth = 0),
        ("zero height", |p| p.height = 0),
        ("no cells", |p| p.cells.clear()),
        ("out of bounds in x", |p| p.cells[0].rx = 1),
        ("out of bounds in y", |p| p.cells[0].ry = 1),
        ("out of bounds in z", |p| p.cells[0].rz = 1),
        ("an unknown block", |p| p.cells[0].block_id = u16::MAX),
        ("an air cell", |p| p.cells[0].block_id = block::AIR),
    ];
    for (what, spoil) in cases {
        let mut p = good.clone();
        spoil(&mut p);
        let p = from_bytes(&p);
        assert!(!is_sound(&p, blocks()), "{what}");
        assert!(!is_keepable(&p, blocks()), "{what}");
    }
    let mut stand_in = good.clone();
    stand_in.marker = Some([1; 32]);
    assert!(!is_sound(&stand_in, blocks()), "a marker stand-in is no body");
}

#[test]
fn a_size_of_32_is_sound_and_33_is_not_on_each_axis() {
    for axis in 0..3 {
        for (n, want) in [(32u8, true), (33, false)] {
            let mut p = one_cell();
            match axis {
                0 => p.width = n,
                1 => p.depth = n,
                _ => p.height = n,
            }
            assert_eq!(is_sound(&from_bytes(&p), blocks()), want, "axis {axis} at {n}");
        }
    }
}

/// A washed one-cell body whose store encoding is exactly `target` bytes: a long chain of links named
/// "Long Hollow" (71 bytes each), with up to 4 bytes more on some links from longer names.
fn award_of_len(target: u64) -> PlanData {
    let with = |n: usize, extra: u64| {
        let mut p = one_cell();
        let mut left = extra;
        p.derivation_chain = (0..n)
            .map(|i| {
                let inc = left.min(4);
                left -= inc;
                // Name lengths from "Long Hollow" (11): Birch +1, Bright +2, Birch Steading +3, Bright Steading +4.
                let (a, b) = [(0, 0), (3, 0), (2, 0), (3, 15), (2, 15)][inc as usize];
                let mut h = hash(a, b, 0);
                h[2..10].copy_from_slice(&(i as u64).to_le_bytes());
                link("typed", "", h)
            })
            .collect();
        washed(&p)
    };
    let one = encoded_len(&with(1, 0));
    let per_link = encoded_len(&with(2, 0)) - one;
    assert_eq!(per_link, 71);
    let n = 1 + ((target - one) / per_link) as usize;
    let body = with(n, (target - one) % per_link);
    assert_eq!(encoded_len(&body), target);
    body
}

#[test]
fn a_body_one_byte_over_one_mib_is_not_keepable_and_one_at_it_is() {
    let at = award_of_len(MAX_KEEPABLE_BYTES);
    assert!(is_sound(&at, blocks()) && is_award(&at));
    assert!(is_keepable(&at, blocks()), "exactly 1 MiB is keepable");
    let over = award_of_len(MAX_KEEPABLE_BYTES + 1);
    assert!(is_sound(&over, blocks()) && is_award(&over));
    assert!(!is_keepable(&over, blocks()), "one byte over is not");
}

#[test]
fn an_awarded_shipped_plan_keeps_its_name_and_is_no_master_and_the_asset_is_unchanged() {
    let registry_hash = crate::plan_registry::PlanRegistry::bundled().content_hash();
    let before = shipped_plans();
    for p in &before {
        let a = award_shipped(p);
        assert_eq!(a.name, p.name, "the name we gave it");
        assert!(!a.is_master);
        assert_eq!(PlanData { is_master: p.is_master, ..a.clone() }, *p, "{}: nothing else changed", p.name);
        assert!(is_award(&a));
    }
    assert_eq!(shipped_plans(), before, "the shipped Plans are untouched");
    assert_eq!(crate::plan_registry::PlanRegistry::bundled().content_hash(), registry_hash, "and so is the registry");
}
