//! Tier 3 S6b-1 (B7, Round 2 fix 6: O6) — a world promoted by a handover reads copies under the RECIPIENT's own
//! refused-marks list (its world folder's), never the source's: an empty list there refuses nothing, and a list
//! refusing the same ancestor refuses the plaque as before. Rig D, with the world's folder changed to the
//! recipient's as a promotion does.

use super::*;

/// The plaque carries `own`, whose row names `parent` as an ancestor; the source world refuses `parent`.
fn refused_at_source(tag: &str) -> (WorldsRootGuard, HostedServer, Reader, (i32, i32, i32), MarkKey) {
    let (g, mut hs, a, cell, kept) = setup(tag, &typed_plan(2));
    let (own, parent) = (MarkKey([0x51; 32]), MarkKey([0x52; 32]));
    hs.server.world.architect_plaques.get_mut(&cell).unwrap().mark = Some(own);
    let design = crate::plan_wash::design_hash(&kept);
    hs.server.world.plan_tables.marks.insert(
        own,
        crate::plan_tables::MarkRow { design_hash: design, sig: [0; 64], ancestors: vec![None, Some(([5; 32], Mark { key: parent, sig: [0; 64] }))] },
    );
    refuse_file(&hs, &[parent]);
    (g, hs, a, cell, parent)
}

#[test]
fn a_promoted_world_with_an_empty_list_of_its_own_refuses_nothing() {
    let (_g, mut hs, mut a, cell, _) = refused_at_source("o6-empty");
    let seq = a.read(cell);
    run(&mut hs, &mut [&mut a], 4);
    assert_eq!(nones(&a.take()), vec![(seq, NoBody::RefusedMark)], "the source refuses it");
    // Promoted: the world now lives in the recipient's folder, which has no list.
    hs.server.world_name = format!("{}-recipient", hs.server.world_name);
    run(&mut hs, &mut [&mut a], READ_REFILL_TICKS);
    let seq = a.read(cell);
    run(&mut hs, &mut [&mut a], 6);
    let replies = a.take();
    assert!(nones(&replies).is_empty(), "the recipient's empty list refuses nothing: {:?}", nones(&replies));
    assert!(chunks(&replies) > 0, "the copy is read ({seq})");
}

#[test]
fn a_promoted_world_whose_own_list_refuses_the_same_ancestor_still_refuses_it() {
    let (_g, mut hs, mut a, cell, parent) = refused_at_source("o6-same");
    hs.server.world_name = format!("{}-recipient", hs.server.world_name);
    refuse_file(&hs, &[parent]);
    let seq = a.read(cell);
    run(&mut hs, &mut [&mut a], 6);
    let replies = a.take();
    assert_eq!(nones(&replies), vec![(seq, NoBody::RefusedMark)]);
    assert_eq!(chunks(&replies), 0);
}
