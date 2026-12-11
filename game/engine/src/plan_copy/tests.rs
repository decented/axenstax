//! Tier 3 S6b-1 (B1) — the canonical unmarked copy a joined seat is handed, and the client's check of it.

use super::*;
use crate::plan::{content_hash, marker, CapturedCell, DerivationLink, DevelopState, PlanKind, PlanLicense};
use crate::plan_wash::{award_shipped, design_hash, is_washed, link_hash, shipped_plans, unpaired_link_hash, washed};

fn link(name: &str, author: &str, hash: [u8; 32]) -> DerivationLink {
    DerivationLink { author_npub: author.into(), plan_name: name.into(), license: PlanLicense::default(), captured_at: 7, plan_hash: hash }
}

/// A two-cell player Plan with a typed title, an author and no chain.
fn player_plan() -> PlanData {
    PlanData {
        mark: None,
        version: 1,
        name: "My Lovely House".into(),
        author_npub: "npub1maker".into(),
        license: PlanLicense::default(),
        derivation_chain: Vec::new(),
        is_master: true,
        width: 2,
        depth: 1,
        height: 1,
        cells: vec![
            CapturedCell { rx: 0, ry: 0, rz: 0, block_id: crate::block::STONE, meta: 0 },
            CapturedCell { rx: 1, ry: 0, rz: 0, block_id: crate::block::OAK_PLANKS, meta: 0 },
        ],
        authored_in: "survival".into(),
        develop_state: DevelopState::Developed,
        kind: PlanKind::Building,
        marker: None,
    }
}

/// The player's Plan with a twelve-link chain of typed ancestors (eleven and itself).
fn twelve_links() -> PlanData {
    let mut p = player_plan();
    p.derivation_chain = (0..11u8).map(|i| link(&format!("Ancestor {i}"), "npub1someone", [i; 32])).collect();
    let own = content_hash(&p);
    p.derivation_chain.push(link("My Lovely House", "", own));
    p
}

/// The fixtures a keep can hold: every awarded shipped Plan, a washed player body with no chain, one with a
/// twelve-link chain, and one at version 2 with no mark.
fn kept_fixtures() -> Vec<PlanData> {
    let mut v2 = washed(&player_plan());
    v2.version = crate::plan::MARKED_PLAN_VERSION;
    let v2 = washed(&v2);
    let mut out: Vec<PlanData> = shipped_plans().iter().map(award_shipped).collect();
    out.extend([washed(&player_plan()), washed(&twelve_links()), v2]);
    out
}

#[test]
fn the_canonical_copy_is_idempotent_over_every_kept_fixture() {
    for kept in kept_fixtures() {
        let once = canonical_copy(&kept);
        assert_eq!(canonical_copy(&once), once, "{}", kept.name);
    }
}

#[test]
fn every_shipped_award_is_a_canonical_copy() {
    for award in shipped_plans().iter().map(award_shipped) {
        assert_eq!(canonical_copy(&award), award, "an award is handed as kept: {}", award.name);
        assert!(is_canonical_copy(&award), "{}", award.name);
    }
}

#[test]
fn every_kept_fixtures_canonical_copy_passes_the_clients_check() {
    for kept in kept_fixtures() {
        let copy = canonical_copy(&kept);
        assert!(is_canonical_copy(&copy), "{}", kept.name);
        assert!(copy.mark.is_none() && !copy.is_master && copy.marker.is_none());
    }
}

#[test]
fn a_washed_bodys_copy_is_the_unmarked_plaque_copy() {
    for kept in [washed(&player_plan()), washed(&twelve_links())] {
        assert_eq!(canonical_copy(&kept), handed_unmarked(&kept));
    }
}

#[test]
fn every_link_hash_of_a_canonical_copy_comes_from_its_own_design_hash() {
    let copy = canonical_copy(&washed(&twelve_links()));
    let design = design_hash(&copy);
    assert_eq!(copy.derivation_chain.len(), 12);
    for (i, l) in copy.derivation_chain.iter().enumerate() {
        let expected = if i == 11 { link_hash(&design) } else { unpaired_link_hash(&design, i as u32) };
        assert_eq!(l.plan_hash, expected, "link {i}");
        assert!(l.author_npub.is_empty() && l.captured_at == 0);
        assert_ne!(l.plan_name, format!("Ancestor {i}"));
    }
    assert!(!copy.name.contains("Lovely") && copy.author_npub.is_empty());
}

/// The client refuses each body that is not exactly a canonical copy.
#[test]
fn a_body_that_is_not_a_canonical_copy_is_refused() {
    let good = canonical_copy(&washed(&twelve_links()));
    assert!(is_canonical_copy(&good));
    let design = design_hash(&good);
    let bad: Vec<(&str, PlanData)> = vec![
        ("marked", {
            let mut b = good.clone();
            b.set_mark(crate::plan_mark::MarkKey([3; 32]));
            b
        }),
        ("a Master", PlanData { is_master: true, ..good.clone() }),
        ("a typed name", PlanData { name: "My Lovely House".into(), ..good.clone() }),
        ("an author", PlanData { author_npub: "npub1maker".into(), ..good.clone() }),
        ("a stand-in", PlanData { marker: Some([1; 32]), ..good.clone() }),
        ("a forged link hash (still washed)", {
            let mut b = good.clone();
            let forged = [0xa5; 32];
            b.derivation_chain[0].plan_hash = forged;
            b.derivation_chain[0].plan_name = crate::plan_wash::name_of(&forged);
            assert!(is_washed(&b), "only the chain compare can catch it");
            b
        }),
        ("washed with the supplied hashes", washed(&twelve_links())),
        ("a version newer than this build reads", {
            let mut b = good.clone();
            b.version = crate::plan::NEWEST_PLAN_VERSION + 1;
            let mut b = washed(&b);
            crate::plan_wash::rebuild_chain(&mut b, &[]);
            let b = washed(&b);
            assert_eq!(canonical_copy(&b), b, "canonical in every other way");
            b
        }),
        ("unsound", PlanData { cells: Vec::new(), ..good.clone() }),
    ];
    for (why, b) in bad {
        assert!(!is_canonical_copy(&b), "{why}");
    }
    assert_ne!(design, [0; 32]);
}

#[test]
fn versions_2_and_3_with_no_mark_are_canonical_copies_and_a_newer_one_is_not() {
    let mut v = washed(&player_plan());
    v.version = crate::plan::MARKED_PLAN_VERSION;
    let at = canonical_copy(&washed(&v));
    assert!(is_canonical_copy(&at));
    v.version = crate::plan::META_PLAN_VERSION;
    let stated = canonical_copy(&washed(&v));
    assert!(is_canonical_copy(&stated), "a Plan that carries block state");
    v.version = crate::plan::NEWEST_PLAN_VERSION + 1;
    let over = canonical_copy(&washed(&v));
    assert!(!is_canonical_copy(&over));
}

#[test]
fn a_joined_copys_marker_is_its_own_and_not_a_marked_local_copys() {
    let kept = washed(&twelve_links());
    let copy = canonical_copy(&kept);
    let mut marked = copy.clone();
    marked.set_mark(crate::plan_mark::MarkKey([9; 32]));
    assert_ne!(marker(&copy), marker(&marked), "two Plans of one design");
    assert_eq!(design_hash(&copy), design_hash(&washed(&twelve_links())));
}
