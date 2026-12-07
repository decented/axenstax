//! Tier 3 S6b-2 (Agent 4a) — capture credit through the real ingress: a signed joiner on a dedicated Survival
//! server reports a capture commit (`ItemAction::PlanMinted { CaptureCommit }`, the outer seq its `mint_seq`), the
//! authority scans the same paper tiles it then takes (`capture_and_take`), and the joiner's `Capture { mint_seq }`
//! upload over packet 86 may credit the maker. Plan final §7, §R.4f.

use super::*;
use crate::authorship::AuthorKey;
use crate::plan_mark::Mark;
use crate::plan_tables::{Drew, MarkRow};
use crate::world::FaceAttachment;

fn top() -> usize {
    crate::mesh::Face::Top.index()
}

/// A capture rig: a keeping world, a signed joiner, and a 2 x 1 paper patch two east of it with a small build on it.
fn capture_rig(tag: &str) -> (crate::save::WorldsRootGuard, HostedServer, Up, (i32, i32, i32)) {
    let (g, mut hs, u) = setup(tag);
    hs.server.world.plan_keep.set_role(crate::plan_keep::KeepRole::Keeps);
    let floor = cell_beside(&hs, u.j.slot, 2, -1, 0);
    patch(&mut hs, floor, &[crate::block::STONE, crate::block::OAK_PLANKS]);
    (g, hs, u, floor)
}

/// Paper on a stone floor at `floor` and `floor + x`, the `blocks` stacked on the first tile.
fn patch(hs: &mut HostedServer, floor: (i32, i32, i32), blocks: &[u16]) {
    for dx in 0..2 {
        let t = (floor.0 + dx, floor.1, floor.2);
        hs.server.world.set_block(t.0, t.1, t.2, crate::block::STONE);
        hs.server.world.set_face_attachment(t, top(), FaceAttachment::BlueprintBlank);
        for y in 1..=8 {
            hs.server.world.set_block(t.0, t.1 + y, t.2, crate::block::AIR);
        }
    }
    for (k, &b) in blocks.iter().enumerate() {
        hs.server.world.set_block(floor.0, floor.1 + 1 + k as i32, floor.2, b);
    }
}

fn has_paper(hs: &HostedServer, t: (i32, i32, i32)) -> bool {
    matches!(hs.server.world.face_attachment_at(t, top()), Some(FaceAttachment::BlueprintBlank))
}

/// The joiner reports a capture commit at `floor`, the outer seq `mint_seq`; one tick.
fn report(hs: &mut HostedServer, u: &mut Up, mint_seq: u32, floor: (i32, i32, i32)) {
    send_report(u, mint_seq, floor);
    run(hs, &mut [u], 1);
}

fn send_report(u: &Up, mint_seq: u32, floor: (i32, i32, i32)) {
    let pkt = protocol::ItemActionPacket {
        seq: mint_seq,
        action: protocol::ItemAction::PlanMinted {
            source: crate::plan_mint::MintSource::CaptureCommit.to_wire(),
            x: floor.0,
            y: floor.1,
            z: floor.2,
            face: top() as u8,
            hotbar_slot: 0,
            spent: None,
            plan: protocol::WireItem::Plan { marker: [1; 32], developed: false },
        },
        events_applied: 0,
        hand: crate::hands::Hand::Main,
    };
    u.j.rc.send_raw(&protocol::serialize_packet(PacketType::ItemAction, &pkt));
}

/// What the client's capture of `floor` makes, on the server's world as it stands (call before the report).
fn client_capture(hs: &HostedServer, floor: (i32, i32, i32)) -> PlanData {
    crate::plan::capture(&hs.server.world, floor, "survival").expect("a capture").data
}

fn signed(design: &[u8; 32]) -> Mark {
    crate::plan_mark::sign_mark(&crate::plan_mark::fresh_secret().unwrap(), design).unwrap()
}

/// `plan`'s file-form body as the client uploads it, with `mark` and `ancestors`, deflated, and its form marker.
fn marked_body(plan: &PlanData, mark: Option<Mark>, ancestors: Vec<Option<([u8; 32], Mark)>>) -> (Vec<u8>, [u8; 32]) {
    let incoming = crate::plan_file::Incoming { plan: crate::plan_file::file_form(plan, &ancestors), mark, ancestors };
    let form = crate::plan::marker(&incoming.plan);
    (crate::plan_keep::deflate(&bincode::serialize(&incoming).unwrap()).to_vec(), form)
}

/// Upload `blob` as `Capture { mint_seq }`, seq `seq`; the replies.
fn upload_capture(hs: &mut HostedServer, u: &mut Up, seq: u32, mint_seq: u32, (blob, form): (Vec<u8>, [u8; 32])) -> Vec<PlanUploadDown> {
    let chunks = crate::plan_upload_wire::chunk_count(blob.len()) as u16;
    u.send(&PlanUploadUp::Head(UploadHead { seq, purpose: UploadPurpose::Capture { mint_seq }, form_marker: form, len: blob.len() as u32, chunks }));
    run(hs, &mut [u], 1);
    for (index, bytes) in blob.chunks(CHUNK).enumerate() {
        u.send(&PlanUploadUp::Chunk { seq, index: index as u16, bytes: bytes.to_vec() });
        run(hs, &mut [u], 1);
    }
    run(hs, &mut [u], 2);
    u.take()
}

fn pending(hs: &HostedServer, slot: usize) -> Vec<PendingCapture> {
    hs.upload_seat_for_test(slot).map(|s| s.pending.clone()).unwrap_or_default()
}

fn drew(hs: &HostedServer, design: &[u8; 32]) -> Option<Drew> {
    hs.server.world.plan_tables.makers.get(design).and_then(|r| r.drew.clone())
}

fn joiner_key(hs: &HostedServer, slot: usize) -> Drew {
    Drew::Key(AuthorKey::Npub(crate::hosted_server::verified_npub(hs.server.players[slot].verified_pubkey).unwrap()))
}

fn scans_run(hs: &HostedServer) -> u32 {
    hs.plan_uploads.scans_run
}

/// The whole path: a report, then an upload of the client's capture, marked by `mark`.
fn capture_and_upload(hs: &mut HostedServer, u: &mut Up, floor: (i32, i32, i32), mint_seq: u32) -> (PlanData, Mark, Vec<PlanUploadDown>) {
    let plan = client_capture(hs, floor);
    let mark = signed(&crate::plan_wash::design_hash(&plan));
    report(hs, u, mint_seq, floor);
    let r = upload_capture(hs, u, 1, mint_seq, marked_body(&plan, Some(mark), Vec::new()));
    (plan, mark, r)
}

#[test]
fn a_joined_capture_credits_its_maker_and_writes_the_mark_row() {
    let (_g, mut hs, mut u, floor) = capture_rig("c-credit");
    let slot = u.j.slot;
    let (plan, mark, r) = capture_and_upload(&mut hs, &mut u, floor, 5);
    assert!(r.contains(&PlanUploadDown::Taken { seq: 1 }), "{r:?}");
    let design = crate::plan_wash::design_hash(&plan);
    assert_eq!(drew(&hs, &design), Some(joiner_key(&hs, slot)));
    assert_eq!(hs.server.world.plan_tables.marks.get(&mark.key).map(|row| row.design_hash), Some(design));
    assert!(pending(&hs, slot).is_empty(), "the pending capture is consumed");
}

#[test]
fn paper_out_of_reach_parks_nothing() {
    let (_g, mut hs, mut u, floor) = capture_rig("c-reach");
    let slot = u.j.slot;
    let plan = client_capture(&hs, floor);
    hs.server.players[slot].player.pos.x += 20.0;
    report(&mut hs, &mut u, 5, floor);
    assert!(has_paper(&hs, floor), "the paper stays");
    assert!(pending(&hs, slot).is_empty());
    let mark = signed(&crate::plan_wash::design_hash(&plan));
    let r = upload_capture(&mut hs, &mut u, 1, 5, marked_body(&plan, Some(mark), Vec::new()));
    assert_eq!(nones(&r), vec![(1, UploadRefusal::NotNow)]);
    assert!(hs.server.world.plan_tables.marks.is_empty() && hs.server.world.plan_tables.makers.is_empty());
}

#[test]
fn paper_in_a_foreign_plot_parks_nothing() {
    let (_g, mut hs, mut u, floor) = capture_rig("c-plot");
    let slot = u.j.slot;
    hs.server.world.plots.push(crate::plot::PlotData {
        owner: crate::plot::PlotOwner::Npub("npub1someoneelse".into()),
        marker: (floor.0 + 1, 0, floor.2),
        min_x: floor.0 + 1,
        max_x: floor.0 + 1,
        min_z: floor.2,
        max_z: floor.2,
    });
    let plan = client_capture(&hs, floor);
    report(&mut hs, &mut u, 5, floor);
    assert!(has_paper(&hs, floor) && has_paper(&hs, (floor.0 + 1, floor.1, floor.2)), "the paper stays");
    assert!(pending(&hs, slot).is_empty());
    assert_eq!(scans_run(&hs), 0);
    let mark = signed(&crate::plan_wash::design_hash(&plan));
    let r = upload_capture(&mut hs, &mut u, 1, 5, marked_body(&plan, Some(mark), Vec::new()));
    assert_eq!(nones(&r), vec![(1, UploadRefusal::NotNow)]);
    assert!(hs.server.world.plan_tables.marks.is_empty() && hs.server.world.plan_tables.makers.is_empty());
}

#[test]
fn a_duplicate_mint_report_parks_once() {
    let (_g, mut hs, mut u, floor) = capture_rig("c-dup-report");
    let slot = u.j.slot;
    report(&mut hs, &mut u, 5, floor);
    report(&mut hs, &mut u, 5, floor);
    report(&mut hs, &mut u, 6, floor);
    assert!(!has_paper(&hs, floor));
    assert_eq!(pending(&hs, slot).iter().map(|p| p.mint_seq).collect::<Vec<_>>(), vec![5], "the second report finds no paper");
    assert_eq!(scans_run(&hs), 1);
}

#[test]
fn a_duplicate_capture_upload_credits_once() {
    let (_g, mut hs, mut u, floor) = capture_rig("c-dup-upload");
    let slot = u.j.slot;
    let (plan, mark, _) = capture_and_upload(&mut hs, &mut u, floor, 5);
    let design = crate::plan_wash::design_hash(&plan);
    assert_eq!(drew(&hs, &design), Some(joiner_key(&hs, slot)));
    // Replay the same capture upload after the entry was consumed: NotNow, and nothing is written again.
    hs.server.world.plan_tables.makers.clear();
    hs.server.world.plan_tables.marks.clear();
    let r = upload_capture(&mut hs, &mut u, 2, 5, marked_body(&plan, Some(mark), Vec::new()));
    assert_eq!(nones(&r), vec![(2, UploadRefusal::NotNow)]);
    assert!(hs.server.world.plan_tables.marks.is_empty() && hs.server.world.plan_tables.makers.is_empty());
}

#[test]
fn a_capture_with_fewer_ancestors_never_shrinks_a_row() {
    let (_g, mut hs, mut u, floor) = capture_rig("c-ancestors");
    let slot = u.j.slot;
    let plan = client_capture(&hs, floor);
    let design = crate::plan_wash::design_hash(&plan);
    let mark = signed(&design);
    let a = Some(([1; 32], signed(&[1; 32])));
    let b = Some(([2; 32], signed(&[2; 32])));
    hs.server.world.plan_tables.marks.insert(mark.key, MarkRow { design_hash: design, sig: mark.sig, ancestors: vec![a, b] });
    report(&mut hs, &mut u, 5, floor);
    let r = upload_capture(&mut hs, &mut u, 1, 5, marked_body(&plan, Some(mark), vec![a]));
    assert!(r.contains(&PlanUploadDown::Taken { seq: 1 }), "{r:?}");
    assert_eq!(hs.server.world.plan_tables.marks[&mark.key].ancestors, vec![a, b], "the row keeps A and B");
    assert_eq!(drew(&hs, &design), Some(joiner_key(&hs, slot)));
}

#[test]
fn a_capture_whose_row_names_a_refused_ancestor_is_not_credited() {
    let (_g, mut hs, mut u, floor) = capture_rig("c-refused");
    let plan = client_capture(&hs, floor);
    let design = crate::plan_wash::design_hash(&plan);
    let mark = signed(&design);
    let a = Some(([1; 32], signed(&[1; 32])));
    let b_mark = signed(&[2; 32]);
    hs.server.world.plan_tables.marks.insert(mark.key, MarkRow { design_hash: design, sig: mark.sig, ancestors: vec![a, Some(([2; 32], b_mark))] });
    let dir = crate::save::world_dir(&hs.server.world_name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(crate::refused_marks::path(&dir), format!("{}\n", hex::encode(b_mark.key.0))).unwrap();
    report(&mut hs, &mut u, 5, floor);
    let r = upload_capture(&mut hs, &mut u, 1, 5, marked_body(&plan, Some(mark), vec![a]));
    assert!(r.contains(&PlanUploadDown::Taken { seq: 1 }), "{r:?}");
    assert_eq!(drew(&hs, &design), None, "a refused B gives no credit");
}

#[test]
fn an_existing_maker_row_is_never_overwritten() {
    let (_g, mut hs, mut u, floor) = capture_rig("c-maker");
    let design = crate::plan_wash::design_hash(&client_capture(&hs, floor));
    assert!(hs.server.world.plan_tables.credit_maker(&design, Drew::Key(AuthorKey::Local(0))));
    let (_, mark, r) = capture_and_upload(&mut hs, &mut u, floor, 5);
    assert!(r.contains(&PlanUploadDown::Taken { seq: 1 }), "{r:?}");
    assert_eq!(drew(&hs, &design), Some(Drew::Key(AuthorKey::Local(0))));
    assert!(hs.server.world.plan_tables.marks.contains_key(&mark.key), "the mark row is still merged");
}

#[test]
fn capture_scan_work_is_bounded_under_repeated_reports() {
    let (_g, mut hs, mut u, floor) = capture_rig("c-bounded");
    let slot = u.j.slot;
    // Twenty-five separate patches round the joiner, fifty reports in one tick.
    let mut floors = vec![floor];
    for dz in [-4, -2, 2, 4] {
        for dx in [-4, -2, 2] {
            let f = cell_beside(&hs, slot, dx, -1, dz);
            patch(&mut hs, f, &[crate::block::STONE]);
            floors.push(f);
        }
    }
    let _ = crate::plan::take_scan_counts();
    for k in 0..50u32 {
        send_report(&u, 100 + k, floors[k as usize % floors.len()]);
    }
    run(&mut hs, &mut [&mut u], 1);
    assert!(scans_run(&hs) <= CAPTURE_SCANS_PER_TICK, "{} scans in one tick", scans_run(&hs));
    assert!(pending(&hs, slot).len() <= PENDING_CAPTURES);
    // One scan's work: a full 32 x 32 x 32 box above a 32 x 32 patch, far off.
    let base = (floor.0 + 200, floor.1, floor.2 + 200);
    for x in 0..32 {
        for z in 0..32 {
            let t = (base.0 + x, base.1, base.2 + z);
            hs.server.world.set_block(t.0, t.1, t.2, crate::block::STONE);
            hs.server.world.set_face_attachment(t, top(), FaceAttachment::BlueprintBlank);
            for y in 1..=33 {
                hs.server.world.set_block(t.0, t.1 + y, t.2, crate::block::STONE);
            }
        }
    }
    let tiles = crate::plan::checked_capture_tiles(&hs.server.world, base, |_| true).expect("a 32 x 32 patch");
    let _ = crate::plan::take_scan_counts();
    let _ = crate::plan::capture_from_tiles(&hs.server.world, &tiles, "survival");
    let (unique, reads) = crate::plan::take_scan_counts();
    assert!(unique > 0 && unique <= 32 * 32 * 32, "{unique} unique cells");
    assert!(reads <= 7 * 32 * 32 * 32, "{reads} block reads");
    // The seat's bucket refills one every 200 ticks.
    let mut b = ScanBucket::default();
    for _ in 0..CAPTURE_SCANS_DEEP {
        assert!(b.try_take(1, 1000));
    }
    assert!(!b.try_take(1, 1199));
    assert!(b.try_take(1, 1200));
    assert!(!b.try_take(1, 1200));
}

#[test]
fn a_valid_capture_after_the_budget_is_spent_parks_nothing() {
    let (_g, mut hs, mut u, floor) = capture_rig("c-spent");
    let slot = u.j.slot;
    let now = hs.server_tick;
    let seat = hs.upload_seat_mut_for_test(slot).unwrap();
    for _ in 0..CAPTURE_SCANS_DEEP {
        assert!(seat.scans.try_take(1, now));
    }
    let (plan, _, r) = capture_and_upload(&mut hs, &mut u, floor, 5);
    assert!(!has_paper(&hs, floor), "the paper is consumed");
    assert_eq!(nones(&r), vec![(1, UploadRefusal::NotNow)]);
    assert_eq!(drew(&hs, &crate::plan_wash::design_hash(&plan)), None);
    assert!(hs.server.world.plan_tables.marks.is_empty());
}

#[test]
fn the_capture_scan_matches_the_client_capture() {
    // Blocks, a taller build over a wider patch, and a derivative (its chain is not part of the design).
    let fixtures: [&[u16]; 3] = [
        &[crate::block::STONE],
        &[crate::block::STONE, crate::block::OAK_PLANKS, crate::block::COBBLESTONE, crate::block::GLASS],
        &[crate::block::OAK_PLANKS, crate::block::OAK_PLANKS],
    ];
    for (k, blocks) in fixtures.iter().enumerate() {
        let (_g, mut hs, mut u, floor) = capture_rig(&format!("c-match-{k}"));
        let slot = u.j.slot;
        patch(&mut hs, floor, blocks);
        let mut plan = client_capture(&hs, floor);
        if k == 2 {
            plan.derivation_chain.push(crate::plan::DerivationLink {
                author_npub: String::new(),
                plan_name: "parent".into(),
                license: PlanLicense::default(),
                captured_at: 0,
                plan_hash: [9; 32],
            });
        }
        report(&mut hs, &mut u, 5, floor);
        assert_eq!(pending(&hs, slot).iter().map(|p| p.design_hash).collect::<Vec<_>>(), vec![crate::plan_wash::design_hash(&plan)], "fixture {k}");
    }
}

#[test]
fn a_strict_capture_is_never_credited() {
    let (_g, mut hs, mut u, floor) = capture_rig("c-strict");
    let slot = u.j.slot;
    hs.server.players[slot].inventory_mode = crate::action_identity::InventoryMode::Strict;
    report(&mut hs, &mut u, 5, floor);
    // (A Strict seat's report does not reach the paper take: the paper is left as it was before S6b-2.)
    assert!(pending(&hs, slot).is_empty());
    assert_eq!(scans_run(&hs), 0);
}

#[test]
fn a_signed_out_capture_is_never_credited() {
    let (_g, mut hs, mut u, floor) = capture_rig("c-signed-out");
    let slot = u.j.slot;
    hs.server.players[slot].verified_pubkey = None;
    report(&mut hs, &mut u, 5, floor);
    assert!(!has_paper(&hs, floor), "the paper is spent as before");
    assert!(pending(&hs, slot).is_empty());
    assert_eq!(scans_run(&hs), 0);
}

#[test]
fn reporting_a_held_plan_as_a_capture_never_writes_a_maker_row() {
    let (_g, mut hs, mut u, floor) = capture_rig("c-held");
    report(&mut hs, &mut u, 5, floor);
    // The upload is some other Plan the joiner holds, not the design the authority scanned.
    let held = PlanData::debug_3x3_stone();
    let mark = signed(&crate::plan_wash::design_hash(&held));
    let r = upload_capture(&mut hs, &mut u, 1, 5, marked_body(&held, Some(mark), Vec::new()));
    assert!(r.contains(&PlanUploadDown::Taken { seq: 1 }), "{r:?}");
    assert!(hs.server.world.plan_tables.makers.is_empty() && hs.server.world.plan_tables.marks.is_empty());
}

#[test]
fn a_build_upload_never_credits_the_uploader() {
    let (_g, mut hs, mut u, floor) = capture_rig("c-build");
    let plan = client_capture(&hs, floor);
    let mark = signed(&crate::plan_wash::design_hash(&plan));
    report(&mut hs, &mut u, 5, floor);
    let _judge = Judge::ready(vec![(crate::block::STONE, 1)]);
    let (blob, form) = marked_body(&plan, Some(mark), Vec::new());
    upload(&mut hs, &mut u, 1, &blob, form);
    let r = u.take();
    assert!(r.iter().any(|d| matches!(d, PlanUploadDown::Ready { .. })), "{r:?}");
    assert!(hs.server.world.plan_tables.makers.is_empty(), "a build upload writes no maker row");
}

#[test]
fn a_capture_upload_of_another_design_is_not_credited() {
    // The pending capture holds the scanned design; an upload of a different Plan, validly marked for that other
    // design, spends the pending entry and credits nothing (the design-hash compare, §7.2).
    let (_g, mut hs, mut u, floor) = capture_rig("c-other-design");
    let slot = u.j.slot;
    let scanned = client_capture(&hs, floor);
    let elsewhere = cell_beside(&hs, slot, -2, -1, 2);
    patch(&mut hs, elsewhere, &[crate::block::OAK_PLANKS, crate::block::STONE, crate::block::OAK_PLANKS]);
    let other = client_capture(&hs, elsewhere);
    let (scanned_design, other_design) = (crate::plan_wash::design_hash(&scanned), crate::plan_wash::design_hash(&other));
    assert_ne!(scanned_design, other_design, "the fixture needs two designs");
    report(&mut hs, &mut u, 5, floor);
    assert_eq!(pending(&hs, slot).len(), 1, "the scan parked its design");
    let r = upload_capture(&mut hs, &mut u, 1, 5, marked_body(&other, Some(signed(&other_design)), Vec::new()));
    assert!(r.contains(&PlanUploadDown::Taken { seq: 1 }), "{r:?}");
    assert_eq!(drew(&hs, &other_design), None, "another design is never credited");
    assert_eq!(drew(&hs, &scanned_design), None);
    assert!(hs.server.world.plan_tables.marks.is_empty(), "no mark row is written");
    assert!(pending(&hs, slot).is_empty(), "the pending capture is spent either way");
}

#[test]
fn a_report_past_the_host_scans_spends_no_seat_token() {
    // Three reports in one tick from one seat: the host scans CAPTURE_SCANS_PER_TICK (2); the third must not spend
    // the seat's own token, because the host budget is asked first (§R.4f).
    let (_g, mut hs, mut u, floor) = capture_rig("c-host-first");
    let slot = u.j.slot;
    let mut floors = vec![floor];
    for dz in [-2, 2] {
        let f = cell_beside(&hs, slot, 2, -1, dz);
        patch(&mut hs, f, &[crate::block::STONE]);
        floors.push(f);
    }
    for (k, f) in floors.iter().enumerate() {
        send_report(&u, 10 + k as u32, *f);
    }
    run(&mut hs, &mut [&mut u], 1);
    assert_eq!(scans_run(&hs), CAPTURE_SCANS_PER_TICK, "the host scanned its two");
    let now = hs.server_tick;
    let seat = hs.upload_seat_mut_for_test(slot).unwrap();
    let mut left = 0;
    while seat.scans.try_take(1, now) {
        left += 1;
    }
    assert_eq!(left, CAPTURE_SCANS_DEEP - CAPTURE_SCANS_PER_TICK, "only the two scans the host ran cost the seat");
}
