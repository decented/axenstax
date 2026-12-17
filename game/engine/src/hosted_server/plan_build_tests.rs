//! Tier 3 S6b-2 (Agent 2a) — a joined auto-build judged and served through the real ingress: a signed joiner on a
//! dedicated Survival server uploads a Plan over packet 86, gets `Ready`, and presses `PlanBuild`. Plan final §4.3,
//! §4.4, §5.1, §6, §R.1, §R.2 (a), §R.4b to e, §R.5b.

use super::*;
use crate::authorship::AuthorKey;
use crate::item::ItemStack;
use crate::item_actions::ItemNote;
use crate::plot::{PlotData, PlotOwner};

/// A stone floor at `feet.y - 1` round the anchor two east of the joiner, air above it; the anchor (the foundation
/// cell under the Plan's first cell).
fn site(hs: &mut HostedServer, slot: usize) -> [i32; 3] {
    let (x, y, z) = cell_beside(hs, slot, 2, -1, 0);
    for dx in -1..=4 {
        for dz in -3..=3 {
            hs.server.world.set_block(x + dx, y, z + dz, crate::block::STONE);
            for dy in 1..=9 {
                hs.server.world.set_block(x + dx, y + dy, z + dz, crate::block::AIR);
            }
        }
    }
    [x, y, z]
}

fn give(hs: &mut HostedServer, slot: usize, block: u16, n: u8) {
    hs.server.players[slot].inventory.add_item(ItemStack::new_block(block, n));
}

fn held(hs: &HostedServer, slot: usize, block: u16) -> u32 {
    crate::plan::inventory_block_count(&hs.server.players[slot].inventory, block)
}

fn key_of(hs: &HostedServer, slot: usize) -> AuthorKey {
    AuthorKey::Npub(crate::hosted_server::pubkey_to_npub(&hs.server.players[slot].verified_pubkey.unwrap()))
}

/// Upload [`body`] as a Build at `anchor` turned `rot`, holding `slot`: its `Ready` (marker, rows), or the refusal.
fn quote(hs: &mut HostedServer, u: &mut Up, seq: u32, anchor: [i32; 3], rot: u8, slot: u8) -> Result<([u8; 32], Vec<(u16, u32)>), UploadRefusal> {
    quote_with(hs, u, seq, anchor, rot, slot, body())
}

/// A 1 x 1 x 8 stone column: at two cells a tick it is still building after `press`'s ticks.
fn tall() -> (Vec<u8>, [u8; 32]) {
    body_of((1, 1, 8), (0..8).map(|ry| crate::plan::CapturedCell { rx: 0, ry, rz: 0, block_id: crate::block::STONE, meta: 0 }).collect())
}

/// A stone column four high with one plank beside its top: the plank is the last of five cells, so at two a beat
/// the build is still under way after `press`'s ticks (a two-cell Plan can finish inside them).
fn spill_body() -> (Vec<u8>, [u8; 32]) {
    let mut cells: Vec<_> = (0..4).map(|ry| crate::plan::CapturedCell { rx: 0, ry, rz: 0, block_id: crate::block::STONE, meta: 0 }).collect();
    cells.push(crate::plan::CapturedCell { rx: 1, ry: 3, rz: 0, block_id: crate::block::OAK_PLANKS, meta: 0 });
    body_of((2, 1, 4), cells)
}

/// [`quote`] for the body `(blob, form)`.
#[allow(clippy::too_many_arguments)]
fn quote_with(hs: &mut HostedServer, u: &mut Up, seq: u32, anchor: [i32; 3], rot: u8, slot: u8, (blob, form): (Vec<u8>, [u8; 32])) -> Result<([u8; 32], Vec<(u16, u32)>), UploadRefusal> {
    let chunks = crate::plan_upload_wire::chunk_count(blob.len()) as u16;
    u.send(&PlanUploadUp::Head(UploadHead { seq, purpose: UploadPurpose::Build { anchor, rot, hotbar_slot: slot }, form_marker: form, len: blob.len() as u32, chunks }));
    run(hs, &mut [u], 1);
    for (index, bytes) in blob.chunks(CHUNK).enumerate() {
        u.send(&PlanUploadUp::Chunk { seq, index: index as u16, bytes: bytes.to_vec() });
        run(hs, &mut [u], 1);
    }
    run(hs, &mut [u], 2);
    let r = u.take();
    if let Some(PlanUploadDown::Ready { marker, rows, .. }) = r.iter().find(|d| matches!(d, PlanUploadDown::Ready { .. })).cloned() {
        return Ok((marker, rows.0));
    }
    Err(nones(&r).first().map(|n| n.1).unwrap_or_else(|| panic!("no answer in {r:?}")))
}

/// Press `PlanBuild` and return the outcome.
#[allow(clippy::too_many_arguments)]
fn press(hs: &mut HostedServer, u: &mut Up, seq: u32, upload_seq: u32, anchor: [i32; 3], rot: u8, marker: [u8; 32], slot: u8, rows: &[(u16, u32)]) -> protocol::ItemActionOutcomePacket {
    let quote = crate::plan_upload_wire::quote_digest(rows);
    let action = protocol::ItemAction::PlanBuild { upload_seq, anchor, rot, marker, hotbar_slot: slot, quote };
    u.j.rc.send_item_action(&protocol::ItemActionPacket { seq, action, events_applied: 0, hand: crate::hands::Hand::Main });
    run(hs, &mut [u], 2);
    let mut o = std::mem::take(&mut *u.outcomes.lock().unwrap());
    o.retain(|p| p.seq == seq);
    o.pop().expect("an outcome")
}

fn refused(o: &protocol::ItemActionOutcomePacket) -> Option<ItemNote> {
    (!o.accepted).then(|| ItemNote::from_wire(o.note))
}

fn anchor_at(hs: &HostedServer, a: [i32; 3]) -> Option<&crate::plan::ConstructionAnchorData> {
    hs.server.world.construction_anchors.get(&(a[0], a[1], a[2]))
}

/// A one-column Plot of someone else at `(x, z)`.
fn foreign_plot(hs: &mut HostedServer, x: i32, z: i32) {
    hs.server.world.plots.push(PlotData { owner: PlotOwner::Npub("npub1someoneelse".into()), marker: (x, 0, z), min_x: x, max_x: x, min_z: z, max_z: z });
}

fn ready_rig(tag: &str) -> (crate::save::WorldsRootGuard, HostedServer, Up, [i32; 3]) {
    let (g, mut hs, u) = setup(tag);
    let a = site(&mut hs, u.j.slot);
    (g, hs, u, a)
}

#[test]
fn a_survival_build_debits_the_raw_copy_at_commit_and_lock_materials_at_n_is_a_no_op() {
    let (_g, mut hs, mut u, a) = ready_rig("b-commit");
    let slot = u.j.slot;
    give(&mut hs, slot, crate::block::STONE, 3);
    give(&mut hs, slot, crate::block::OAK_PLANKS, 3);
    let (marker, rows) = quote(&mut hs, &mut u, 1, a, 0, 0).expect("Ready");
    assert_eq!(rows, vec![(crate::block::STONE, 1), (crate::block::OAK_PLANKS, 1)].into_iter().collect::<std::collections::BTreeMap<_, _>>().into_iter().collect::<Vec<_>>());
    let out = press(&mut hs, &mut u, 2, 1, a, 0, marker, 0, &rows);
    assert!(out.accepted, "{:?}", refused(&out));
    assert!(out.window_event > 0, "LockMaterials is numbered for the client");
    assert_eq!((held(&hs, slot, crate::block::STONE), held(&hs, slot, crate::block::OAK_PLANKS)), (2, 2), "the raw copy is debited at the commit");
    let data = anchor_at(&hs, a).expect("an anchor");
    assert!(!data.is_creative_build);
    let locked: u32 = data.locked_materials.iter().map(|s| u32::from(s.count)).sum();
    assert_eq!(locked, 2, "a Survival anchor carries its paid quote's lock");
    assert_eq!(hs.server.world.authors.starter((a[0], a[1], a[2])), Some(&key_of(&hs, slot)));
    // The client applies N: the host's copy changes no further.
    run(&mut hs, &mut [&mut u], 4);
    crate::window_events::apply_through(&mut hs.server.players[slot], out.window_event, 0);
    assert_eq!((held(&hs, slot, crate::block::STONE), held(&hs, slot, crate::block::OAK_PLANKS)), (2, 2), "LockMaterials at N is a host no-op");
}

#[test]
fn a_placement_between_commit_and_ack_cannot_spend_the_lock() {
    let (_g, mut hs, mut u, a) = ready_rig("b-race");
    let slot = u.j.slot;
    give(&mut hs, slot, crate::block::STONE, 1);
    give(&mut hs, slot, crate::block::OAK_PLANKS, 1);
    let (marker, rows) = quote(&mut hs, &mut u, 1, a, 0, 0).expect("Ready");
    let before = hs.server.players[slot].possession.mismatched;
    let out = press(&mut hs, &mut u, 2, 1, a, 0, marker, 0, &rows);
    assert!(out.accepted, "{:?}", refused(&out));
    assert_eq!(held(&hs, slot, crate::block::STONE), 0, "the copy holds no stone once the lock is taken");
    // A plain stone placement before the ack: accepted (log-only), unpaid, a mismatch.
    let spot = cell_beside(&hs, slot, -2, 0, 0);
    hs.server.world.set_block(spot.0, spot.1 - 1, spot.2, crate::block::STONE);
    crate::test_integration::places_joined::wire(&mut u.j, &mut hs, crate::test_integration::places_joined::edit(spot, crate::block::STONE));
    assert_eq!(hs.server.players[slot].possession.mismatched, before + 1, "the placement is a mismatch, not a spend of the lock");
    crate::window_events::apply_through(&mut hs.server.players[slot], out.window_event, 0);
    assert_eq!(held(&hs, slot, crate::block::STONE), 0, "at N nothing more is taken");
    let locked: u32 = anchor_at(&hs, a).unwrap().locked_materials.iter().map(|s| u32::from(s.count)).sum();
    assert_eq!(locked, 2);
}

#[test]
fn a_lock_that_would_starve_a_waiting_take_is_needs_materials() {
    let (_g, mut hs, mut u, a) = ready_rig("b-starve");
    let slot = u.j.slot;
    give(&mut hs, slot, crate::block::STONE, 1);
    give(&mut hs, slot, crate::block::OAK_PLANKS, 1);
    let (marker, rows) = quote(&mut hs, &mut u, 1, a, 0, 0).expect("Ready");
    let sp = &mut hs.server.players[slot];
    let take = crate::window_events::WindowEvent::Take { slot: 0, hand: crate::hands::Hand::Main, item: crate::item::Item::Block(crate::block::STONE), n: 1, how: "test" };
    crate::window_events::queue(sp, take, 0);
    let out = press(&mut hs, &mut u, 2, 1, a, 0, marker, 0, &rows);
    assert_eq!(refused(&out), Some(ItemNote::NeedsMaterials));
    assert!(anchor_at(&hs, a).is_none());
    assert_eq!(held(&hs, slot, crate::block::OAK_PLANKS), 1, "nothing taken");
}

#[test]
fn a_lock_needing_a_waiting_grant_is_needs_materials() {
    let (_g, mut hs, mut u, a) = ready_rig("b-grant");
    let slot = u.j.slot;
    give(&mut hs, slot, crate::block::OAK_PLANKS, 1);
    let (marker, rows) = quote(&mut hs, &mut u, 1, a, 0, 0).expect("Ready");
    crate::window_events::queue(&mut hs.server.players[slot], crate::window_events::WindowEvent::Grant(ItemStack::new_block(crate::block::STONE, 1)), 0);
    let out = press(&mut hs, &mut u, 2, 1, a, 0, marker, 0, &rows);
    assert_eq!(refused(&out), Some(ItemNote::NeedsMaterials), "the lock is judged on the raw copy (O-B19)");
    assert!(anchor_at(&hs, a).is_none());
}

#[test]
fn a_mark_refused_after_ready_starts_nothing() {
    let (_g, mut hs, mut u, a) = ready_rig("b-refused");
    let slot = u.j.slot;
    give(&mut hs, slot, crate::block::STONE, 1);
    give(&mut hs, slot, crate::block::OAK_PLANKS, 1);
    let (marker, rows) = quote(&mut hs, &mut u, 1, a, 0, 0).expect("Ready");
    // The offer carries an ancestor whose mark the operator refuses after `Ready`.
    let ancestor = crate::plan_mark::Mark { key: crate::plan_mark::MarkKey([7; 32]), sig: [0; 64] };
    hs.plan_uploads.seats.get_mut(&slot).unwrap().offer.as_mut().unwrap().ancestors = vec![Some(([1; 32], ancestor))];
    let dir = crate::save::world_dir(&hs.server.world_name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(crate::refused_marks::path(&dir), format!("{}\n", hex::encode([7u8; 32]))).unwrap();
    let out = press(&mut hs, &mut u, 2, 1, a, 0, marker, 0, &rows);
    assert_eq!(refused(&out), Some(ItemNote::LookAgain));
    assert!(anchor_at(&hs, a).is_none());
    assert_eq!((held(&hs, slot, crate::block::STONE), held(&hs, slot, crate::block::OAK_PLANKS)), (1, 1));
}

/// S6b-2 review major 3: a mark this world cannot record (here its key is already bound to another design) is
/// cleared from the Plan before the anchor binds it: the build starts, its Plan carries no mark, and the foreign
/// row is left as it was (no row written for this design).
#[test]
fn a_mark_the_world_cannot_record_is_cleared_before_the_build_binds_it() {
    let (_g, mut hs, mut u, a) = ready_rig("b-foreign-mark");
    let slot = u.j.slot;
    give(&mut hs, slot, crate::block::STONE, 1);
    give(&mut hs, slot, crate::block::OAK_PLANKS, 1);
    let (marker, rows) = quote(&mut hs, &mut u, 1, a, 0, 0).expect("Ready");
    let key = crate::plan_mark::MarkKey([5; 32]);
    let offer = hs.plan_uploads.seats.get_mut(&slot).unwrap().offer.as_mut().unwrap();
    offer.mark = Some(crate::plan_mark::Mark { key, sig: [0; 64] });
    offer.plan.set_mark(key);
    let foreign = crate::plan_tables::MarkRow { design_hash: [9; 32], sig: [1; 64], ancestors: Vec::new() };
    hs.server.world.plan_tables.marks.insert(key, foreign.clone());
    let out = press(&mut hs, &mut u, 2, 1, a, 0, marker, 0, &rows);
    assert!(out.accepted, "{:?}", refused(&out));
    let data = anchor_at(&hs, a).expect("an anchor");
    assert_eq!(data.plan.mark, None, "the anchor's Plan names no row this world could not write");
    assert_eq!(hs.server.world.plan_tables.marks.get(&key), Some(&foreign), "the foreign row is untouched");
    assert_eq!(hs.server.world.plan_tables.marks.len(), 1, "no row written");
}

#[test]
fn a_mark_the_world_can_record_stays_on_the_anchor() {
    // Control for the test above: the same press with no foreign row writes the row and keeps the mark.
    let (_g, mut hs, mut u, a) = ready_rig("b-own-mark");
    let slot = u.j.slot;
    give(&mut hs, slot, crate::block::STONE, 1);
    give(&mut hs, slot, crate::block::OAK_PLANKS, 1);
    let (marker, rows) = quote(&mut hs, &mut u, 1, a, 0, 0).expect("Ready");
    let key = crate::plan_mark::MarkKey([5; 32]);
    let offer = hs.plan_uploads.seats.get_mut(&slot).unwrap().offer.as_mut().unwrap();
    offer.mark = Some(crate::plan_mark::Mark { key, sig: [0; 64] });
    offer.plan.set_mark(key);
    let out = press(&mut hs, &mut u, 2, 1, a, 0, marker, 0, &rows);
    assert!(out.accepted, "{:?}", refused(&out));
    let data = anchor_at(&hs, a).expect("an anchor");
    assert_eq!(data.plan.mark, Some(key), "the anchor's Plan names the row this world wrote");
    assert!(hs.server.world.plan_tables.marks.get(&key).is_some(), "the row is written");
}

#[test]
fn a_fuller_row_refuses_a_thin_upload() {
    let (_g, mut hs, _u, _a) = ready_rig("b-fuller");
    let own = crate::plan_mark::Mark { key: crate::plan_mark::MarkKey([3; 32]), sig: [0; 64] };
    let refused_one = crate::plan_mark::Mark { key: crate::plan_mark::MarkKey([9; 32]), sig: [0; 64] };
    let thin = crate::plan_file::Admitted { plan: crate::plan::PlanData::debug_3x3_stone(), mark: Some(own), ancestors: Vec::new() };
    let list = crate::refused_marks::Refused::parse(&format!("{}\n", hex::encode([9u8; 32])));
    assert!(!crate::plan_file::ancestry_refused(&hs.server.world, &thin, &list), "no row yet: nothing names the ancestor");
    hs.server.world.plan_tables.marks.insert(own.key, crate::plan_tables::MarkRow { design_hash: [5; 32], sig: [0; 64], ancestors: vec![Some(([6; 32], refused_one))] });
    assert!(crate::plan_file::ancestry_refused(&hs.server.world, &thin, &list), "the world's row for the key names the refused ancestor");
}

#[test]
fn a_rotated_footprint_straddling_a_plot_is_refused() {
    let (_g, mut hs, mut u, a) = ready_rig("b-rot-plot");
    foreign_plot(&mut hs, a[0], a[2] + 1);
    assert_eq!(quote(&mut hs, &mut u, 1, a, 1, 0).err(), Some(UploadRefusal::ForeignPlot), "rot 1 reaches the Plot");
    run(&mut hs, &mut [&mut u], 1);
    assert!(quote(&mut hs, &mut u, 2, a, 0, 0).is_ok(), "rot 0 is clear");
}

#[test]
fn a_sparse_rotated_plan_whose_plaque_column_is_in_a_foreign_plot_is_refused() {
    let (_g, mut hs, u, a) = ready_rig("b-plaque");
    // A 3 x 3 Plan with one corner cell: its plaque column (the centre) is outside every stamp column.
    let mut plan = crate::plan::PlanData::debug_3x3_stone();
    plan.cells.retain(|c| (c.rx, c.ry, c.rz) == (0, 0, 0));
    let admitted = crate::plan_file::Admitted { plan, mark: None, ancestors: Vec::new() };
    assert!(hs.judge_build(u.j.slot, a, 1, 0, &admitted).is_ok());
    foreign_plot(&mut hs, a[0] + 1, a[2] + 1);
    assert_eq!(hs.judge_build(u.j.slot, a, 1, 0, &admitted).err(), Some((UploadRefusal::ForeignPlot, 0)));
}

#[test]
fn a_creative_joined_build_on_a_foreign_plot_is_refused_at_the_quote() {
    let (_g, mut hs, mut u, a) = ready_rig("b-creative-plot");
    hs.server.set_play_mode(crate::play_mode::PlayMode::Creative);
    foreign_plot(&mut hs, a[0] + 1, a[2]);
    assert_eq!(quote(&mut hs, &mut u, 1, a, 0, 0).err(), Some(UploadRefusal::ForeignPlot), "the stamp's Plot rule, in Creative too (O-B22)");
}

#[test]
fn a_plot_claimed_between_ready_and_build_is_look_again() {
    let (_g, mut hs, mut u, a) = ready_rig("b-plot-late");
    let slot = u.j.slot;
    give(&mut hs, slot, crate::block::STONE, 1);
    give(&mut hs, slot, crate::block::OAK_PLANKS, 1);
    let (marker, rows) = quote(&mut hs, &mut u, 1, a, 0, 0).expect("Ready");
    foreign_plot(&mut hs, a[0], a[2]);
    let out = press(&mut hs, &mut u, 2, 1, a, 0, marker, 0, &rows);
    assert_eq!(refused(&out), Some(ItemNote::LookAgain));
    assert!(anchor_at(&hs, a).is_none());
    assert_eq!((held(&hs, slot, crate::block::STONE), held(&hs, slot, crate::block::OAK_PLANKS)), (1, 1));
    assert!(hs.upload_seat_for_test(slot).and_then(|s| s.offer.as_ref()).is_none(), "the offer is spent");
}

#[test]
fn the_anchor_reach_is_the_edit_rule() {
    let (_g, mut hs, mut u, a) = ready_rig("b-reach");
    let slot = u.j.slot;
    let (marker, rows) = quote(&mut hs, &mut u, 1, a, 0, 0).expect("Ready within reach");
    hs.server.players[slot].player.pos.x -= 40.0;
    let out = press(&mut hs, &mut u, 2, 1, a, 0, marker, 0, &rows);
    assert_eq!(refused(&out), Some(ItemNote::LookAgain), "out of reach at the press");
    // At the edge, plus or minus 0.01: the same limit as a block edit (reach, its margin and the held item's bonus).
    let admitted = crate::plan_file::Admitted { plan: crate::plan::PlanData::debug_3x3_stone(), mark: None, ancestors: Vec::new() };
    let centre = glam::Vec3::new(a[0] as f32 + 0.5, a[1] as f32 + 0.5, a[2] as f32 + 0.5);
    let edge = crate::REACH_DISTANCE + 0.87 + 0.5;
    let claw = edge + crate::REACH_CLAW_BONUS;
    hs.server.players[slot].inventory.set_slot(3, Some(ItemStack::new_material(crate::item::MaterialId::ReachClaw, 1)));
    // Stand so the eye is `d` from the anchor's centre, and judge holding `hotbar`: within reach?
    let at = |hs: &mut HostedServer, d: f32, hotbar: u8| {
        let p = &mut hs.server.players[slot].player;
        let lift = p.eye_pos() - p.pos;
        p.pos = centre - lift - glam::Vec3::new(d, 0.0, 0.0);
        assert!(((centre - p.eye_pos()).length() - d).abs() < 1e-3);
        hs.judge_build(slot, a, 0, hotbar, &admitted).err() != Some((UploadRefusal::OutOfReach, 0))
    };
    assert!(at(&mut hs, edge - 0.01, 0), "just inside the reach, empty hand");
    assert!(!at(&mut hs, edge + 0.01, 0), "just outside the reach, empty hand");
    assert!(at(&mut hs, claw - 0.01, 3), "a Reach Claw in the copy's hotbar slot counts");
    assert!(!at(&mut hs, claw + 0.01, 3), "just outside the Claw's reach");
    assert!(!at(&mut hs, edge + 0.01, 0), "the Claw in another slot does not count");
}

#[test]
fn anchor_bounds_before_arithmetic() {
    let (_g, mut hs, u, _a) = ready_rig("b-bounds");
    let slot = u.j.slot;
    let admitted = crate::plan_file::Admitted { plan: crate::plan::PlanData::debug_3x3_stone(), mark: None, ancestors: Vec::new() };
    assert_eq!(hs.judge_build(slot, [i32::MAX - 3, 64, 0], 0, 0, &admitted).err(), Some((UploadRefusal::OutOfReach, 0)));
    assert_eq!(hs.judge_build(slot, [0, -1, 0], 0, 0, &admitted).err(), Some((UploadRefusal::OutOfReach, 0)));
    assert_eq!(hs.judge_build(slot, [0, 64, 0], 4, 0, &admitted).err(), Some((UploadRefusal::Malformed, 0)));
    // The top edge: the player stands at the top so the reach passes; the Plan would leave the world.
    let top = crate::world::WORLD_HEIGHT - 2;
    hs.server.players[slot].player.pos = glam::Vec3::new(0.5, top as f32, -1.5);
    assert_eq!(hs.judge_build(slot, [0, top, 0], 0, 0, &admitted).err(), Some((UploadRefusal::Placement, crate::hosted_server::plan_upload::build::OUT_OF_WORLD)));
}

#[test]
fn a_build_with_a_different_hotbar_slot_is_look_again() {
    let (_g, mut hs, mut u, a) = ready_rig("b-slot");
    let slot = u.j.slot;
    give(&mut hs, slot, crate::block::STONE, 1);
    give(&mut hs, slot, crate::block::OAK_PLANKS, 1);
    let (marker, rows) = quote(&mut hs, &mut u, 1, a, 0, 0).expect("Ready");
    let out = press(&mut hs, &mut u, 2, 1, a, 0, marker, 3, &rows);
    assert_eq!(refused(&out), Some(ItemNote::LookAgain));
    assert!(anchor_at(&hs, a).is_none());
}

#[test]
fn a_mode_change_between_ready_and_build_is_look_again() {
    let (_g, mut hs, mut u, a) = ready_rig("b-mode");
    let slot = u.j.slot;
    give(&mut hs, slot, crate::block::STONE, 1);
    give(&mut hs, slot, crate::block::OAK_PLANKS, 1);
    let (marker, rows) = quote(&mut hs, &mut u, 1, a, 0, 0).expect("Ready");
    hs.server.set_play_mode(crate::play_mode::PlayMode::Creative);
    let out = press(&mut hs, &mut u, 2, 1, a, 0, marker, 0, &rows);
    assert_eq!(refused(&out), Some(ItemNote::LookAgain));
    assert!(anchor_at(&hs, a).is_none());
    assert_eq!(held(&hs, slot, crate::block::STONE), 1);
}

#[test]
fn a_creative_joined_build_is_a_creative_anchor_and_builds_per_key_counts_exactly() {
    // A tall Plan (eight cells at two a beat outlives `press`'s ticks: a two-cell Plan can finish inside them, which
    // is what failed here at 4b6e3e90), and each accepted build held on its first beat so the count sees it
    // unfinished.
    let (_g, mut hs, mut u, a) = ready_rig("b-creative");
    hs.server.set_play_mode(crate::play_mode::PlayMode::Creative);
    let mut anchors = Vec::new();
    for (k, dz) in [-2, 0, 2].into_iter().enumerate() {
        let at = [a[0], a[1], a[2] + dz];
        let seq = k as u32 * 2 + 1;
        let (marker, rows) = quote_with(&mut hs, &mut u, seq, at, 0, 0, tall()).expect("Ready");
        assert!(rows.is_empty(), "Creative quotes nothing");
        let out = press(&mut hs, &mut u, seq + 1, seq, at, 0, marker, 0, &rows);
        if k < 2 {
            assert!(out.accepted, "{:?}", refused(&out));
            assert_eq!(out.window_event, 0, "Creative numbers no event");
            let data = hs.server.world.construction_anchors.get_mut(&(at[0], at[1], at[2])).expect("an anchor");
            assert!(data.is_creative_build && data.locked_materials.is_empty());
            data.pace_divider = u8::MAX; // held unfinished (its next beat is 255 ticks away)
            anchors.push(at);
        } else {
            assert_eq!(refused(&out), Some(ItemNote::TooManyBuilds), "the third unfinished build of one key");
            assert!(anchor_at(&hs, at).is_none());
        }
    }
    // A finished build frees a place.
    hs.server.world.construction_anchors.remove(&(anchors[0][0], anchors[0][1], anchors[0][2]));
    let at = [a[0], a[1], a[2] + 2];
    let (marker, rows) = quote_with(&mut hs, &mut u, 9, at, 0, 0, tall()).expect("Ready");
    let out = press(&mut hs, &mut u, 10, 9, at, 0, marker, 0, &rows);
    assert!(out.accepted, "{:?}", refused(&out));
    assert!(anchor_at(&hs, at).is_some_and(|d| d.is_creative_build));
}

#[test]
fn a_full_author_table_refuses_before_the_debit() {
    let (_g, mut hs, mut u, a) = ready_rig("b-authors");
    let slot = u.j.slot;
    give(&mut hs, slot, crate::block::STONE, 1);
    give(&mut hs, slot, crate::block::OAK_PLANKS, 1);
    let (marker, rows) = quote(&mut hs, &mut u, 1, a, 0, 0).expect("Ready");
    for n in 0..crate::authorship::MAX_KEYS {
        if !hs.server.world.authors.can_record(&AuthorKey::Npub(format!("npub1filler{n}"))) {
            break;
        }
        hs.server.world.authors.set_starter((n as i32, -500, 0), Some(&AuthorKey::Npub(format!("npub1filler{n}"))));
    }
    let out = press(&mut hs, &mut u, 2, 1, a, 0, marker, 0, &rows);
    assert_eq!(refused(&out), Some(ItemNote::NoRoomForBuilder));
    assert!(anchor_at(&hs, a).is_none());
    assert_eq!((held(&hs, slot, crate::block::STONE), held(&hs, slot, crate::block::OAK_PLANKS)), (1, 1));
}

#[test]
fn a_guest_cannot_start_a_joined_build() {
    let (_g, mut hs, j, _) = crate::test_integration::places_joined::rig("pu-b-guest", false);
    let mut u = Up::tap(&mut hs, j);
    let a = site(&mut hs, u.j.slot);
    assert_eq!(quote(&mut hs, &mut u, 1, a, 0, 0).err(), Some(UploadRefusal::SignIn));
    assert_eq!(hs.upload_charged_for_test(), 0, "nothing reserved");
    let out = press(&mut hs, &mut u, 2, 1, a, 0, [0; 32], 0, &[]);
    assert!(!out.accepted && anchor_at(&hs, a).is_none());
}

#[test]
fn plan_build_queued_in_a_freeze_is_look_again() {
    let (_g, mut hs, mut u, a) = ready_rig("b-freeze");
    let slot = u.j.slot;
    give(&mut hs, slot, crate::block::STONE, 1);
    give(&mut hs, slot, crate::block::OAK_PLANKS, 1);
    let (marker, rows) = quote(&mut hs, &mut u, 1, a, 0, 0).expect("Ready");
    hs.freeze_plan_uploads_for_test();
    let out = press(&mut hs, &mut u, 2, 1, a, 0, marker, 0, &rows);
    assert_eq!(refused(&out), Some(ItemNote::LookAgain), "the freeze retired the offer");
    assert!(anchor_at(&hs, a).is_none());
}

#[test]
fn a_joined_build_spills_its_unused_lock_at_the_anchor() {
    let (_g, mut hs, mut u, a) = ready_rig("b-spill");
    let slot = u.j.slot;
    give(&mut hs, slot, crate::block::STONE, 4);
    give(&mut hs, slot, crate::block::OAK_PLANKS, 1);
    let (marker, rows) = quote_with(&mut hs, &mut u, 1, a, 0, 0, spill_body()).expect("Ready");
    assert!(press(&mut hs, &mut u, 2, 1, a, 0, marker, 0, &rows).accepted);
    assert!(anchor_at(&hs, a).is_some_and(|d| d.placed_index < 5), "the plank is not stamped yet");
    // A Plot claimed after the start over the plank's column: that cell is skipped and its item spills.
    foreign_plot(&mut hs, a[0] + 1, a[2]);
    // The starter leaves with a full bag; the build finishes anyway.
    for s in 0..36 {
        hs.server.players[slot].inventory.set_slot(s, Some(ItemStack::new_block(crate::block::DIRT, 64)));
    }
    let bag = hs.server.players[slot].inventory.clone();
    hs.release_slot_for_test(slot);
    for _ in 0..200 {
        hs.tick();
        if anchor_at(&hs, a).is_none() {
            break;
        }
    }
    assert!(anchor_at(&hs, a).is_none(), "the build completed");
    assert!((1..=4).all(|dy| hs.server.world.get_block(a[0], a[1] + dy, a[2]) == crate::block::STONE), "the stone was stamped");
    assert_ne!(hs.server.world.get_block(a[0] + 1, a[1] + 4, a[2]), crate::block::OAK_PLANKS, "the Plot cell was skipped");
    let spilt: u32 = hs
        .server
        .ecs
        .query::<&crate::entity::ItemEntity>()
        .iter()
        .filter(|(_, e)| e.stack.item == crate::item::Item::Block(crate::block::OAK_PLANKS))
        .map(|(_, e)| u32::from(e.stack.count))
        .sum();
    assert_eq!(spilt, 1, "the unused lock lies at the anchor");
    assert!(hs.server.players[slot].inventory.slots_iter().eq(bag.slots_iter()), "no bag was touched");
}

/// Press a paid tall build for the rig's joiner and return its anchor still building.
fn a_tall_build_under_way(hs: &mut HostedServer, u: &mut Up, a: [i32; 3]) {
    give(hs, u.j.slot, crate::block::STONE, 8);
    let (marker, rows) = quote_with(hs, u, 1, a, 0, 0, tall()).expect("Ready");
    let out = press(hs, u, 2, 1, a, 0, marker, 0, &rows);
    assert!(out.accepted, "{:?}", refused(&out));
    assert!(anchor_at(hs, a).is_some_and(|d| d.placed_index < 8), "still building");
}

/// Everything a Stop could change: the anchor's progress and lock, the column's blocks, every bag.
fn snapshot(hs: &HostedServer, a: [i32; 3]) -> (Option<(usize, Vec<ItemStack>)>, Vec<u16>, Vec<Vec<Option<ItemStack>>>) {
    let anchor = anchor_at(hs, a).map(|d| (d.placed_index, d.locked_materials.clone()));
    let column = (0..=9).map(|dy| hs.server.world.get_block(a[0], a[1] + dy, a[2])).collect();
    let bags = hs.server.players.iter().map(|sp| (0..36).map(|s| sp.inventory.slot(s).cloned()).collect()).collect();
    (anchor, column, bags)
}

/// The Great Works Stop still needs a Work stone's stage anchor.
/// An ordinary Auto job has its own chest route.
#[test]
fn a_works_stop_never_stops_a_joined_auto_build() {
    let (_g, mut hs, mut u, a) = ready_rig("b-nostop");
    let other = another(&mut hs, u.j.slot, 9);
    a_tall_build_under_way(&mut hs, &mut u, a);
    let cell = (a[0], a[1], a[2]);
    let starter = key_of(&hs, u.j.slot);
    let other_key = key_of(&hs, other.j.slot);
    let before = snapshot(&hs, a);
    let mut bag = crate::inventory::Inventory::new();
    let host = crate::works::keys::local(0, None);
    let raw = |k: &AuthorKey| match k {
        AuthorKey::Npub(n) => crate::works::state::WorkKey::Npub(n.clone()),
        _ => unreachable!(),
    };
    for (who, payer, raw_key) in [("the host", AuthorKey::Local(0), host), ("another joiner", other_key.clone(), raw(&other_key)), ("the starter", starter.clone(), raw(&starter))] {
        assert_eq!(crate::works::build::may_stop(&hs.server.world, cell, &payer, &raw_key), None, "{who}: no stage build here");
        assert_eq!(crate::works::build::stop(&mut hs.server.world, cell, &payer, &raw_key, &mut bag).err(), Some(crate::works::build::StopRefusal::LookAgain), "{who}'s Stop");
    }
    assert_eq!(snapshot(&hs, a), before, "nothing reached cancel_build: the anchor, its lock, the world and every bag unchanged");
    assert!(bag.slots_iter().flatten().next().is_none(), "nothing refunded");
}

#[test]
fn a_repeated_works_stop_changes_nothing() {
    let (_g, mut hs, mut u, a) = ready_rig("b-stop-twice");
    a_tall_build_under_way(&mut hs, &mut u, a);
    let starter = key_of(&hs, u.j.slot);
    let AuthorKey::Npub(n) = &starter else { unreachable!() };
    let raw = crate::works::state::WorkKey::Npub(n.clone());
    let before = snapshot(&hs, a);
    let mut bag = crate::inventory::Inventory::new();
    for _ in 0..2 {
        assert_eq!(crate::works::build::stop(&mut hs.server.world, (a[0], a[1], a[2]), &starter, &raw, &mut bag).err(), Some(crate::works::build::StopRefusal::LookAgain));
        assert_eq!(snapshot(&hs, a), before, "the world unchanged");
    }
    assert!(bag.slots_iter().flatten().next().is_none());
}

/// §R.4b: the mode is read once, at the quote; a Survival anchor always carries exactly its quote's lock.
#[test]
fn a_survival_anchor_never_has_an_empty_lock_for_a_paid_quote() {
    let (_g, mut hs, mut u, a) = ready_rig("b-paid-lock");
    let slot = u.j.slot;
    give(&mut hs, slot, crate::block::STONE, 20);
    let (marker, rows) = quote_with(&mut hs, &mut u, 1, a, 0, 0, tall()).expect("Ready");
    assert_eq!(rows, vec![(crate::block::STONE, 8)], "a paid quote");
    let out = press(&mut hs, &mut u, 2, 1, a, 0, marker, 0, &rows);
    assert!(out.accepted, "{:?}", refused(&out));
    let data = anchor_at(&hs, a).expect("still building");
    assert!(!data.is_creative_build, "a Survival anchor");
    let stamped = data.placed_index as u32;
    let locked: u32 = data.locked_materials.iter().filter(|s| s.item == crate::item::Item::Block(crate::block::STONE)).map(|s| u32::from(s.count)).sum();
    assert!(locked > 0, "never an empty lock for a paid quote");
    assert_eq!(locked + stamped, 8, "the lock is the quote, less what has been stamped");
    assert_eq!(held(&hs, slot, crate::block::STONE), 12, "the quote was taken from the bag");
}

/// [`a_joined_build_spills_its_unused_lock_at_the_anchor`] on a lending host: the same upload, press and commit,
/// served inside the lent window on the host's own world; the starter disconnects and the build completes and
/// spills at the anchor in the host's world (§6, the authority on dedicated and lent alike).
#[test]
fn a_joined_build_spills_its_unused_lock_at_the_anchor_on_a_lent_world() {
    let _g = crate::save::WorldsRootGuard::new("pu-b-spill-lent");
    let (mut hs, mut host) = crate::test_integration::gate_join::start_lent("pu-b-spill-lent");
    hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
    let mut j = Joiner::join_signed_with(&mut hs, 2, [0x41; 32], |hs| host.lend_tick(hs));
    j.settle_with(&mut hs, |hs| host.lend_tick(hs));
    let mut u = Up::tap(&mut hs, j);
    let slot = u.j.slot;
    // The rig's site, in the host's world (the server holds none of it outside the window).
    let (x, y, z) = cell_beside(&hs, slot, 2, -1, 0);
    for dx in -1..=4 {
        for dz in -3..=3 {
            host.world.set_block(x + dx, y, z + dz, crate::block::STONE);
            for dy in 1..=9 {
                host.world.set_block(x + dx, y + dy, z + dz, crate::block::AIR);
            }
        }
    }
    let a = [x, y, z];
    u.host = Some(host);
    give(&mut hs, slot, crate::block::STONE, 4);
    give(&mut hs, slot, crate::block::OAK_PLANKS, 1);
    let (marker, rows) = quote_with(&mut hs, &mut u, 1, a, 0, 0, spill_body()).expect("Ready on a lent world");
    let out = press(&mut hs, &mut u, 2, 1, a, 0, marker, 0, &rows);
    assert!(out.accepted, "{:?}", refused(&out));
    let mut host = u.host.take().expect("the host");
    assert!(host.world.construction_anchors.get(&(x, y, z)).is_some_and(|d| d.placed_index < 5 && !d.is_creative_build), "the build is under way in the host's world");
    // A Plot over the plank's column after the start, then the starter leaves.
    host.world.plots.push(PlotData { owner: PlotOwner::Npub("npub1someoneelse".into()), marker: (x + 1, 0, z), min_x: x + 1, max_x: x + 1, min_z: z, max_z: z });
    drop(u);
    for _ in 0..200 {
        host.lend_tick(&mut hs);
        if !host.world.construction_anchors.contains_key(&(x, y, z)) {
            break;
        }
    }
    assert!(!host.world.construction_anchors.contains_key(&(x, y, z)), "the build completed with its starter gone");
    assert!((1..=4).all(|dy| host.world.get_block(x, y + dy, z) == crate::block::STONE), "the stone was stamped");
    assert_ne!(host.world.get_block(x + 1, y + 4, z), crate::block::OAK_PLANKS, "the Plot cell was skipped");
    let spilt: Vec<(glam::Vec3, u32)> = host
        .ecs
        .query::<(&crate::entity::ItemEntity, &crate::entity::Position)>()
        .iter()
        .filter(|(_, (e, _))| e.stack.item == crate::item::Item::Block(crate::block::OAK_PLANKS))
        .map(|(_, (e, p))| (p.0, u32::from(e.stack.count)))
        .collect();
    assert_eq!(spilt.iter().map(|s| s.1).sum::<u32>(), 1, "the unused lock spilt once, in the host's world");
    assert!(spilt.iter().all(|(p, _)| (p.x - (x as f32 + 0.5)).abs() < 2.0 && (p.z - (z as f32 + 0.5)).abs() < 2.0), "at the anchor: {spilt:?}");
}


/// `fold_probe` judges the lock itself first: a lock the raw copy cannot cover is short with nothing waiting (the
/// commit's own guard would only catch it later, after the probe let it through).
#[test]
fn the_probe_refuses_a_lock_the_raw_copy_cannot_cover() {
    let (_g, mut hs, u, _a) = ready_rig("b-probe-short");
    let slot = u.j.slot;
    give(&mut hs, slot, crate::block::STONE, 1);
    let sp = &hs.server.players[slot];
    assert!(crate::window_events::fold_probe(sp, &[(crate::block::STONE, 1)]).is_ok(), "a lock the copy holds");
    assert!(crate::window_events::fold_probe(sp, &[(crate::block::STONE, 2)]).is_err(), "one more than the copy holds");
    assert!(crate::window_events::fold_probe(sp, &[(crate::block::STONE, 1), (crate::block::OAK_PLANKS, 1)]).is_err(), "a row the copy lacks");
}

#[path = "plan_build_settle_tests.rs"]
mod settle;

#[path = "plan_stop_recovery_tests.rs"]
mod stop_recovery;

/// Plan final §8 (Mirror-only) — a Strict seat's `PlanBuild` is refused `NotHere` before the offer is touched,
/// the seat stays, nothing is debited or anchored, and the panel says "Auto build isn't open to this seat here.
/// Use Guided."
#[test]
fn a_strict_seat_cannot_auto_build() {
    // A seat that joined Strict: a legacy packet would tear it down, so the press is the typed `PlanBuild` its
    // client would send. The Strict arm runs before the offer, so no `Ready` is needed (none is ever given to it).
    use crate::action_identity::ActionFate;
    use crate::action_wire::ActionIntent;
    let mut r = crate::hosted_server::c3d_strict_tests::strict_rig("plan-build-strict");
    let a = [40, 80, 42];
    let action = r.next();
    let quote = crate::plan_upload_wire::quote_digest(&[(crate::block::STONE, 1)]);
    let req = protocol::ItemActionPacket {
        seq: action.seq as u32,
        action: protocol::ItemAction::PlanBuild { upload_seq: 1, anchor: a, rot: 0, marker: [7; 32], hotbar_slot: 0, quote },
        events_applied: action.events_applied,
        hand: crate::hands::Hand::Main,
    };
    let seats = r.hs.server.players.len();
    r.send(action, ActionIntent::Item(req));
    r.hs.tick();
    let row = r.row(action).expect("a terminal result");
    assert_eq!(row.fate, ActionFate::Refused);
    assert_eq!(r.sp().strict_refusals.world_fact, 1, "a world-fact refusal, nothing corrected");
    assert!(!r.hs.disconnected[r.i] && r.sp().connected, "the seat stays");
    assert_eq!(r.hs.server.players.len(), seats, "the seat stays");
    assert!(r.hs.server.world.construction_anchors.get(&(a[0], a[1], a[2])).is_none(), "no anchor");
    let (outs, _) = crate::hosted_server::c3d_strict_tests::outcomes(&r.client);
    let out = outs.iter().find(|o| o.seq == action.seq as u32).expect("the outcome");
    assert_eq!((out.accepted, ItemNote::from_wire(out.note)), (false, ItemNote::NotHere));
    assert_eq!(crate::plan_build_panel::build_refusal_words(ItemNote::from_wire(out.note)), "Auto build isn't open to this seat here. Use Guided.");
}

/// A 3 x 1 x 8 stone wall: 24 cells, so a few beats of either pace are still under way after `press`'s ticks.
fn wall() -> (Vec<u8>, [u8; 32]) {
    body_of((3, 1, 8), (0..3).flat_map(|rx| (0..8).map(move |ry| crate::plan::CapturedCell { rx, ry, rz: 0, block_id: crate::block::STONE, meta: 0 })).collect())
}

/// A Village-stage Place (Food, Wood, Stone and Iron plentiful), alive, over the anchor's chunk column, founded by
/// someone else; `member` adds a member row for the joiner's key. The world has a pace and is out of Creative.
fn village(hs: &mut HostedServer, a: [i32; 3], member: Option<AuthorKey>) {
    use crate::places::state::{Member, PlaceKey, RungState, Stage, FULL};
    let w = &mut hs.server.world;
    w.pace = 2;
    w.places.creative = false;
    let key = PlaceKey::new(a[0].div_euclid(16), a[2].div_euclid(16));
    let hearth = (a[0] + 6, a[1] + 1, a[2]);
    w.set_block(hearth.0, hearth.1, hearth.2, crate::block::HEARTH);
    w.places.found_hearth(key, Some(AuthorKey::Npub("npub1someoneelse".into())), hearth, 0).expect("founded");
    let p = w.places.places.get_mut(&key).unwrap();
    if let Some(k) = member {
        p.members.insert(k, Member { joined_seq: 9, joined_lived_day: 1, last_name: "Sam".into() });
    }
    for (i, r) in p.rungs.iter_mut().enumerate() {
        let on = i < 4;
        *r = RungState { progress: if on { FULL } else { 0 }, plentiful: on };
    }
    p.life = 800;
    p.life_known = true;
    p.was_alive = true;
    assert!(p.alive());
    assert_eq!(p.stage(), Stage::Village);
}

/// Start the joiner's wall at `a` and return the largest stride its cursor makes on any one tick after the start.
fn joined_wall_stride(hs: &mut HostedServer, u: &mut Up, a: [i32; 3]) -> usize {
    let slot = u.j.slot;
    give(hs, slot, crate::block::STONE, 24);
    let (marker, rows) = quote_with(hs, u, 1, a, 0, 0, wall()).expect("Ready");
    let out = press(hs, u, 2, 1, a, 0, marker, 0, &rows);
    assert!(out.accepted, "{:?}", refused(&out));
    let mut before = anchor_at(hs, a).expect("still building").placed_index;
    let mut stride = 0;
    for _ in 0..4 {
        run(hs, &mut [u], 1);
        let Some(now) = anchor_at(hs, a).map(|d| d.placed_index) else { break };
        stride = stride.max(now - before);
        before = now;
    }
    stride
}

/// Tier 3 S7 joined (T §8): a joiner who is a member of a Village over the site gets the crew for its Plan build
/// (its npub key, the anchor's column, its own Survival build) and the build stamps at crew pace.
#[test]
fn a_member_joiners_plan_build_gets_the_crew() {
    let (_g, mut hs, mut u, a) = ready_rig("b-crew-member");
    let k = key_of(&hs, u.j.slot);
    village(&mut hs, a, Some(k));
    let stride = joined_wall_stride(&mut hs, &mut u, a);
    assert!(hs.server.world.places.crews.contains(&(a[0], a[1], a[2])), "the crew row is granted");
    assert_eq!(stride, crate::places::crews::CREW_CELLS_PER_BEAT, "a beat stamps at crew pace");
}

/// The same Village with the joiner a guest (no member row): no crew, the ordinary pace.
#[test]
fn a_guest_joiners_plan_build_gets_no_crew() {
    let (_g, mut hs, mut u, a) = ready_rig("b-crew-guest");
    village(&mut hs, a, None);
    let stride = joined_wall_stride(&mut hs, &mut u, a);
    assert!(!hs.server.world.places.crews.contains(&(a[0], a[1], a[2])), "no crew row for a guest");
    assert_eq!(stride, crate::plan::BLOCKS_PER_BUILD_TICK, "the ordinary pace");
}

fn chest_beside(hs: &mut HostedServer, slot: usize) -> [i32; 3] {
    let c = cell_beside(hs, slot, 1, 0, -1);
    hs.server.world.set_block(c.0, c.1, c.2, crate::block::CHEST);
    hs.server.world.insert_chest(c, crate::chest::ChestData::new());
    c.into()
}

fn open_stop(hs: &mut HostedServer, slot: usize, chest: [i32; 3]) -> [u8; 16] {
    hs.open_joiner_container(slot, chest);
    hs.server.players[slot].container_sent.plan_stops[0].expect("a stop for this job").offer.ticket
}

#[test]
fn stop_spends_one_chest_offer_and_survives_disconnect_and_restart() {
    let (_g, mut hs, mut u, a) = ready_rig("b-stop-save");
    let slot = u.j.slot;
    a_tall_build_under_way(&mut hs, &mut u, a);
    let at = (a[0], a[1], a[2]);
    let data = hs.server.world.construction_anchors.get_mut(&at).unwrap();
    data.pace_divider = u8::MAX;
    data.pace_counter = 1;
    let placed = data.placed_index;
    let chest = chest_beside(&mut hs, slot);
    let ticket = open_stop(&mut hs, slot, chest);
    for seq in [3, 4] {
        let action = protocol::ItemAction::PlanStop { ticket };
        u.j.rc.send_item_action(&protocol::ItemActionPacket { seq, action, events_applied: 0, hand: crate::hands::Hand::Main });
        run(&mut hs, &mut [&mut u], 2);
        let outcomes = u.outcomes.lock().unwrap();
        let result = outcomes.iter().find(|o| o.seq == seq).expect("an outcome");
        assert_eq!(result.accepted, seq == 3, "{result:?}");
        assert_eq!(result.consume_held, 0);
        assert_eq!(held(&hs, slot, crate::block::STONE), 0);
        assert!(anchor_at(&hs, a).is_none());
    }
    let (name, seed) = (hs.server.world_name.clone(), hs.server.biome_gen.seed);
    hs.release_slot_for_test(slot);
    hs.server.try_save().unwrap();
    drop(u);
    drop(hs);
    let hs = HostedServer::start(0, name, seed, 0, crate::hosted_server::RemoteTransport::WebSocket { port: 0 }).unwrap();
    let w = &hs.server.world;
    assert!(!w.construction_anchors.contains_key(&at));
    let left = w.chest_at(chest.into()).unwrap();
    assert_eq!(left.occupied(), 1);
    assert_eq!(left.slots[0], Some(ItemStack::new_block(crate::block::STONE, (8 - placed) as u8)));
    assert!((1..=placed as i32).all(|n| w.get_block(at.0, at.1 + n, at.2) == crate::block::STONE));
}

#[test]
fn stop_only_accepts_the_starters_current_chest_and_exact_job() {
    let (_g, mut hs, mut u, a) = ready_rig("b-stop-check");
    let slot = u.j.slot;
    let other = another(&mut hs, slot, 9);
    a_tall_build_under_way(&mut hs, &mut u, a);
    let chest = chest_beside(&mut hs, slot);
    let stale = open_stop(&mut hs, slot, chest);
    let ticket = open_stop(&mut hs, slot, chest);
    let before = snapshot(&hs, a);
    assert_eq!(hs.serve_plan_stop(slot, stale), Err(ItemNote::LookAgain));
    hs.open_joiner_container(other.j.slot, chest);
    assert!(hs.server.players[other.j.slot].container_sent.plan_stops.iter().all(Option::is_none));
    assert_eq!(hs.serve_plan_stop(other.j.slot, ticket), Err(ItemNote::LookAgain));
    hs.server.players[slot].open_container = None;
    assert_eq!(hs.serve_plan_stop(slot, ticket), Err(ItemNote::LookAgain));
    let ticket = open_stop(&mut hs, slot, chest);
    let c = hs.server.world.chest_at_mut(chest.into()).unwrap();
    c.slots.fill(Some(ItemStack::new_block(crate::block::DIRT, 64)));
    assert_eq!(hs.serve_plan_stop(slot, ticket), Err(ItemNote::InventoryFull));
    hs.server.world.chest_at_mut(chest.into()).unwrap().slots.fill(None);
    assert_eq!(hs.serve_plan_stop(slot, ticket), Err(ItemNote::LookAgain));
    let ticket = open_stop(&mut hs, slot, chest);
    let key = key_of(&hs, slot);
    hs.server.world.authors.set_starter(a.into(), Some(&key));
    assert_eq!(hs.serve_plan_stop(slot, ticket), Err(ItemNote::LookAgain), "same starter, new job");
    let ticket = open_stop(&mut hs, slot, chest);
    hs.server.players[slot].respawns += 1;
    assert_eq!(hs.serve_plan_stop(slot, ticket), Err(ItemNote::LookAgain), "a fresh life needs a fresh opening");
    hs.server.players[slot].respawns -= 1;
    let ticket = open_stop(&mut hs, slot, chest);
    hs.server.players[slot].attach_gen += 1;
    assert_eq!(hs.serve_plan_stop(slot, ticket), Err(ItemNote::LookAgain), "a fresh connection needs a fresh opening");
    hs.server.players[slot].attach_gen -= 1;
    let ticket = open_stop(&mut hs, slot, chest);
    foreign_plot(&mut hs, chest[0], chest[2]);
    assert_eq!(hs.serve_plan_stop(slot, ticket), Err(ItemNote::LookAgain));
    assert_eq!(snapshot(&hs, a), before);
    assert_eq!(hs.server.world.chest_at(chest.into()).unwrap().occupied(), 0);
}

/// The final security review, L8: on a dedicated server (no host seat) the plans-from-outside refusal says that the
/// server's operator has not opened it to Plans from outside; a home host's refusal keeps the plain words. An older
/// client reads the detail as nothing.
#[test]
fn a_dedicated_servers_closed_plans_from_outside_says_who_decides() {
    use crate::plan_upload_wire::{OUTSIDE_CLOSED, OUTSIDE_CLOSED_WORDS};
    use crate::plans_from_outside::PlansFromOutside;
    let (_g, mut hs, u, a) = ready_rig("b-outside-words");
    hs.server.plans_from_outside = PlansFromOutside::Host;
    let plan = crate::plan::PlanData::debug_3x3_stone();
    let admitted = crate::plan_file::Admitted { plan, mark: None, ancestors: Vec::new() };
    // The rig has no host seat: a dedicated server.
    assert_eq!(hs.num_local_players, 0);
    assert_eq!(
        hs.judge_build(u.j.slot, a, 0, 0, &admitted).err(),
        Some((UploadRefusal::RefusedMark, OUTSIDE_CLOSED)),
        "a dedicated server"
    );
    // A home host (a seat on the host's own computer) gives no detail.
    hs.num_local_players = 1;
    assert_eq!(hs.outside_detail(), 0, "a home host");
    hs.num_local_players = 0;
    assert_eq!(UploadRefusal::RefusedMark.words_with(OUTSIDE_CLOSED), OUTSIDE_CLOSED_WORDS);
    assert_eq!(UploadRefusal::RefusedMark.words_with(0), UploadRefusal::RefusedMark.words());
    assert!(OUTSIDE_CLOSED_WORDS.contains("Plans from outside"));
}

/// 2026-12 security review (A4): a joiner's Build of a design from outside is judged against the host's
/// `plans_from_outside`. Under `host` (a dedicated server's default) or `members` (a joiner on a dedicated server
/// is nobody's contact) it is refused; under `anyone` it is quoted; and a design this world keeps behind a plaque
/// is not from outside, so it is quoted under `host` too.
#[test]
fn a_joiners_build_upload_is_refused_under_host_policy() {
    use crate::plans_from_outside::PlansFromOutside;
    let (_g, mut hs, mut u, a) = ready_rig("b-outside");
    let slot = u.j.slot;
    give(&mut hs, slot, crate::block::STONE, 3);
    give(&mut hs, slot, crate::block::OAK_PLANKS, 3);
    hs.server.plans_from_outside = PlansFromOutside::Host;
    assert_eq!(quote(&mut hs, &mut u, 1, a, 0, 0).err(), Some(UploadRefusal::RefusedMark), "host: refused");
    hs.server.plans_from_outside = PlansFromOutside::Members;
    assert_eq!(quote(&mut hs, &mut u, 2, a, 0, 0).err(), Some(UploadRefusal::RefusedMark), "members: a stranger is refused");
    hs.server.plans_from_outside = PlansFromOutside::Anyone;
    assert!(quote(&mut hs, &mut u, 3, a, 0, 0).is_ok(), "anyone: quoted");

    // The same design kept behind a plaque here is no Plan from outside.
    let (blob, _) = body();
    let payload = crate::plan_keep::inflate_bounded(&blob, crate::plan_upload_wire::MAX_BODY).expect("inflates");
    let incoming = crate::bounded::decode::<crate::plan_file::Incoming>(&payload, crate::plan_upload_wire::MAX_BODY, crate::bounded::Trailing::Reject)
        .expect("decodes");
    let kept = crate::plan_wash::washed(&incoming.plan);

    // Fix round 2 (R1-L6): another design kept here is read once per change of the keep, not again for every
    // refused upload.
    let (other_blob, _) = body_of(
        (2, 1, 1),
        vec![
            CapturedCell { rx: 0, ry: 0, rz: 0, block_id: crate::block::GLASS, meta: 0 },
            CapturedCell { rx: 1, ry: 0, rz: 0, block_id: crate::block::OAK_PLANKS, meta: 0 },
        ],
    );
    let other_payload = crate::plan_keep::inflate_bounded(&other_blob, crate::plan_upload_wire::MAX_BODY).expect("inflates");
    let other_incoming =
        crate::bounded::decode::<crate::plan_file::Incoming>(&other_payload, crate::plan_upload_wire::MAX_BODY, crate::bounded::Trailing::Reject)
            .expect("decodes");
    let other = crate::plan_wash::washed(&other_incoming.plan);
    // A binding stands only on a plaque (`plan_keep::sweep` retires one whose cell holds none).
    hs.server.world.set_block(a[0] + 44, a[1], a[2], crate::block::ARCHITECT_PLAQUE);
    assert!(crate::plan_keep::bind(&mut hs.server.world, (a[0] + 44, a[1], a[2]), &other, false), "the keep binds another design");
    hs.server.plans_from_outside = PlansFromOutside::Host;
    assert_eq!(quote(&mut hs, &mut u, 4, a, 0, 0).err(), Some(UploadRefusal::RefusedMark), "another design: still refused");
    let counting = crate::plan_keep::InflateForTest::set(u64::MAX);
    assert!(!hs.design_kept_here(&kept), "not kept here");
    assert_eq!(crate::plan_keep::InflateForTest::inflations(), 0, "the keep was read at the refusal, not again");
    drop(counting);

    hs.server.world.set_block(a[0] + 40, a[1], a[2], crate::block::ARCHITECT_PLAQUE);
    assert!(crate::plan_keep::bind(&mut hs.server.world, (a[0] + 40, a[1], a[2]), &kept, false), "the keep binds it");
    assert!(quote(&mut hs, &mut u, 5, a, 0, 0).is_ok(), "a design kept here is quoted under host (the keep is read again)");
}
