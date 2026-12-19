use super::*;
use crate::trials::{TrialRef, TRIAL_ORDER};
use crate::trials_diorama::{element_bounds, fit_scene};

/// The gallery card's picture, in pixels, and how large it lets a scene grow
/// (`trials_gallery_ui`: `CARD_W` x `ART_H`, `DIORAMA_MAX_SCALE`).
const CARD: [f32; 2] = [200.0, 104.0];
const CARD_MAX_SCALE: f32 = 0.36;

/// The smallest a card's subject may be drawn, in pixels (the art review: "at
/// least 40 x 40 pixels of recognisable space" in the 200 x 104 picture).
const SUBJECT_AREA: f32 = 40.0 * 40.0;
const SUBJECT_SIDE: f32 = 30.0;

fn tokens() -> Vec<&'static str> {
    TRIAL_ORDER
        .iter()
        .map(|(_, r)| match r {
            TrialRef::Race(t) | TrialRef::Challenge(t) => *t,
        })
        .collect()
}

fn card_art(token: &str) -> Option<crate::trials_diorama::CardArtDef> {
    crate::scenario::named_builtin_def(token).and_then(|d| d.card_art)
}

#[test]
fn the_scene_file_parses() {
    let parsed: Result<BTreeMap<String, SceneDef>, _> = serde_json::from_str(SCENES_JSON);
    let parsed = parsed.unwrap_or_else(|e| panic!("assets/trials/card_scenes.json: {e}"));
    assert_eq!(parsed.len(), all().len());
}

#[test]
fn every_trial_has_a_scene_and_every_scene_a_trial() {
    let tokens = tokens();
    let missing: Vec<&str> = tokens.iter().copied().filter(|t| scene(t).is_none()).collect();
    assert!(missing.is_empty(), "no card scene for {missing:?} (add one to assets/trials/card_scenes.json)");
    let strays: Vec<&String> = all().keys().filter(|k| !tokens.contains(&k.as_str())).collect();
    assert!(strays.is_empty(), "card scenes for no trial: {strays:?}");
}

#[test]
fn every_scene_resolves_whole() {
    let mut bad = Vec::new();
    for (token, def) in all() {
        let (cubes, errors) = resolve(def, card_art(token).as_ref());
        if !errors.is_empty() {
            bad.push(format!("{token}: {}", errors.join("; ")));
        }
        if cubes.is_empty() {
            bad.push(format!("{token}: an empty picture"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Every card's picture has a recognisable subject, drawn large enough to read
/// at the gallery's own size.
#[test]
fn every_card_subject_is_large_enough_to_read() {
    let mut small = Vec::new();
    for (token, def) in all() {
        let (cubes, _) = resolve(def, card_art(token).as_ref());
        let f = fit_scene(&cubes, [0.0, 0.0], CARD, CARD_MAX_SCALE).expect("a picture");
        let subject: Vec<[f32; 4]> =
            cubes.iter().filter(|c| names(c, &def.subject)).filter_map(element_bounds).collect();
        let Some(b) = subject.into_iter().reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])
        else {
            small.push(format!("{token}: no {:?} in the scene", def.subject));
            continue;
        };
        let (w, h) = ((b[2] - b[0]) * f.scale, (b[3] - b[1]) * f.scale);
        if w * h < SUBJECT_AREA || w.min(h) < SUBJECT_SIDE {
            small.push(format!("{token}: its {} is {w:.0} x {h:.0} px", def.subject));
        }
    }
    assert!(small.is_empty(), "subjects too small to read at 200 x 104:\n{}", small.join("\n"));
}

/// Every picture keeps a clear border round its scene.
#[test]
fn every_scene_keeps_its_margin() {
    for (token, def) in all() {
        let (cubes, _) = resolve(def, card_art(token).as_ref());
        let f = fit_scene(&cubes, [0.0, 0.0], CARD, CARD_MAX_SCALE).expect("a picture");
        let b = crate::trials_diorama::scene_bounds(&cubes).expect("bounds");
        let (lo, hi) = (f.at([b[0], b[1]]), f.at([b[2], b[3]]));
        let m = crate::trials_diorama::MARGIN_PX - 0.01;
        assert!(
            lo[0] >= m && lo[1] >= m && hi[0] <= CARD[0] - m && hi[1] <= CARD[1] - m,
            "{token}: {lo:?}..{hi:?} leaves less than {m} px"
        );
    }
}

/// Animals, machines, the blimp, books and tools: a card about one of them
/// draws it, never a stand-in block.
#[test]
fn the_living_subjects_are_figures_or_pictures() {
    for token in ["tame-wolf", "ride", "fish", "farmhand", "rancher", "funny-farm", "up-and-away", "bookbinder"] {
        let def = scene(token).unwrap_or_else(|| panic!("{token}"));
        let (cubes, _) = resolve(def, card_art(token).as_ref());
        assert!(
            cubes.iter().any(|c| names(c, &def.subject) && matches!(c.shape, Shape::Figure(_) | Shape::Item(_) | Shape::Mark(_))),
            "{token}: its subject {:?} is not drawn as itself",
            def.subject
        );
    }
}

#[test]
fn a_fence_joins_its_neighbours_and_a_door_stands_two_high() {
    let b = |block: &str, at: [i32; 3]| SceneBlock { block: block.into(), at, facing: None, open: false };
    let cubes = resolve_blocks(&[b("fence_post", [0, 0, 0]), b("fence_post", [1, 0, 0]), b("oak_door", [3, 0, 0])], &mut Vec::new());
    let Shape::Boxes { meta, .. } = cubes[0].shape else { panic!("{:?}", cubes[0].shape) };
    assert_eq!(meta, crate::block_shape::CONN_E);
    assert_eq!(cubes.len(), 4, "the door's upper half is added");
    assert!(cubes.iter().any(|c| c.pos == [3, 1, 0]));
}

#[test]
fn shaped_blocks_draw_their_own_boxes() {
    for name in ["fence_post", "oak_fence_gate", "lever", "oak_door", "stone_slab", "cobblestone_wall"] {
        let c = resolve_block(name, [0, 0, 0]).unwrap_or_else(|| panic!("{name}"));
        assert!(matches!(c.shape, Shape::Boxes { .. }), "{name}: {:?}", c.shape);
    }
    assert_eq!(resolve_block("stone", [0, 0, 0]).unwrap().shape, Shape::Cube);
    assert_eq!(resolve_block("water", [0, 0, 0]).unwrap().shape, Shape::Fluid);
    assert_eq!(resolve_block("track", [0, 0, 0]).unwrap().shape, Shape::Flat);
}

#[test]
fn colours_come_from_the_palette_or_hex() {
    assert_eq!(colour_named("lantern"), Some([0xf4, 0xc1, 0x6f]));
    assert_eq!(colour_named("#102030"), Some([0x10, 0x20, 0x30]));
    assert_eq!(colour_named("#1020"), None);
    assert_eq!(colour_named("sky"), None);
}

/// Prints each figure's reach about its foot (unit scale, at scale 100) for
/// every turn in steps of 5 degrees, for tuning the scenes by hand:
/// `cargo test --lib -- --ignored --nocapture figure_reach_table`.
#[test]
#[ignore]
fn figure_reach_table() {
    use crate::trials_diorama::figure::{bounds, Figure, FigureKind};
    let mut kinds = vec![("mannequin", FigureKind::Mannequin)];
    for name in ["wolf", "horse", "cow", "sheep", "parrot", "brigand", "berserker", "villager", "fish", "blimp"] {
        kinds.push((name, FigureKind::Mob(crate::mob::MobType::from_name(name).expect(name))));
    }
    for (name, kind) in kinds {
        for face in (0..360).step_by(5) {
            let b = bounds(&Figure { kind, at: [0, 0, 0], face: face as i16, scale: 100, order: 0 });
            println!("REACH {name} {face} {:.4} {:.4} {:.4} {:.4}", b[0], b[1], b[2], b[3]);
        }
    }
}
