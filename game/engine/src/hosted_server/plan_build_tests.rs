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
    let (blob, form) = body();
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
    // At the edge: the same pure rule as a block edit.
    let admitted = crate::plan_file::Admitted { plan: crate::plan::PlanData::debug_3x3_stone(), mark: None, ancestors: Vec::new() };
    hs.server.players[slot].player.pos.x += 40.0;
    let eye = hs.server.players[slot].player.eye_pos();
    let centre = glam::Vec3::new(a[0] as f32 + 0.5, a[1] as f32 + 0.5, a[2] as f32 + 0.5);
    let empty = protocol::ItemRef::Empty.to_wire();
    let edge = (centre - eye).length_squared();
    let within = crate::hosted_server::block_change_within_reach(edge, empty.0, empty.1, false);
    assert_eq!(hs.judge_build(slot, a, 0, 0, &admitted).err() == Some((UploadRefusal::OutOfReach, 0)), !within);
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
    let (_g, mut hs, mut u, a) = ready_rig("b-creative");
    let slot = u.j.slot;
    hs.server.set_play_mode(crate::play_mode::PlayMode::Creative);
    let mut anchors = Vec::new();
    for (k, dz) in [-2, 0, 2].into_iter().enumerate() {
        let at = [a[0], a[1], a[2] + dz];
        let seq = k as u32 * 2 + 1;
        let (marker, rows) = quote(&mut hs, &mut u, seq, at, 0, 0).expect("Ready");
        assert!(rows.is_empty(), "Creative quotes nothing");
        let out = press(&mut hs, &mut u, seq + 1, seq, at, 0, marker, 0, &rows);
        if k < 2 {
            assert!(out.accepted, "{:?}", refused(&out));
            assert_eq!(out.window_event, 0, "Creative numbers no event");
            let data = anchor_at(&hs, at).expect("an anchor");
            assert!(data.is_creative_build && data.locked_materials.is_empty());
            anchors.push(at);
        } else {
            assert_eq!(refused(&out), Some(ItemNote::TooManyBuilds), "the third unfinished build of one key");
        }
    }
    // A finished build frees a place.
    hs.server.world.construction_anchors.remove(&(anchors[0][0], anchors[0][1], anchors[0][2]));
    let at = [a[0], a[1], a[2] + 2];
    let (marker, rows) = quote(&mut hs, &mut u, 9, at, 0, 0).expect("Ready");
    assert!(press(&mut hs, &mut u, 10, 9, at, 0, marker, 0, &rows).accepted);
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
    give(&mut hs, slot, crate::block::STONE, 1);
    give(&mut hs, slot, crate::block::OAK_PLANKS, 1);
    let (marker, rows) = quote(&mut hs, &mut u, 1, a, 0, 0).expect("Ready");
    assert!(press(&mut hs, &mut u, 2, 1, a, 0, marker, 0, &rows).accepted);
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
    assert_eq!(hs.server.world.get_block(a[0], a[1] + 1, a[2]), crate::block::STONE, "the stone was stamped");
    assert_ne!(hs.server.world.get_block(a[0] + 1, a[1] + 1, a[2]), crate::block::OAK_PLANKS, "the Plot cell was skipped");
    let spilt: u32 = hs
        .server
        .ecs
        .query::<&crate::entity::ItemEntity>()
        .iter()
        .filter(|(_, e)| e.stack.item == crate::item::Item::Block(crate::block::OAK_PLANKS))
        .map(|(_, e)| u32::from(e.stack.count))
        .sum();
    assert_eq!(spilt, 1, "the unused lock lies at the anchor");
    assert_eq!(hs.server.players[slot].inventory.slots_iter().count(), bag.slots_iter().count(), "no bag was touched");
}
