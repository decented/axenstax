//! Tier 3 S6a step F2a — the keep in a save (`WorldSave` field 65, `plan_keep`): the plan's "Saved field"
//! group except the export, archive and handover-packer tests (step F2b), and the reopen legs the earlier
//! steps left. Worlds are written and opened through the real writers and openers (`GameServer::try_save` /
//! `initial_load`, `save::save_world` / `load_world`, `save::autosave_world` / `load_autosave`); an older
//! save is the body this build wrote cut back to its first 64 fields (`save::body_before_plan_keep`) under
//! footer 76. A copy is looked up through `plan_copy::body_for` (taking one is step F3).

use super::plan_keep::{anchor_data, build, design, link, plaque_of};
use super::plan_keep_budget::{cost, site, try_auto, try_confirm, wall};
use crate::block;
use crate::plan::{self, marker, ArchitectPlaqueData, BuildStartError, PlanData};
use crate::plan_copy::{body_for, CopyRefusal};
use crate::plan_keep::{self, KeepRole, PlaquePlan, ShareForTest};
use crate::plan_keep_save::{SavedKeptPlan, SavedPlanKeep, SavedPlaquePlan};
use crate::plan_wash::{award_shipped, washed};
use crate::save::{self, world_dir, WorldSave, WorldsRootGuard};
use crate::save_format::{
    allowed_field_counts, encode_world_save, footer_bytes, split_save_footer, SAVE_FORMAT_VERSION, WORLD_SAVE_FIELD_COUNT,
};
use crate::server::GameServer;
use crate::test_harness::TestHost;
use crate::world::World;

type Cell = (i32, i32, i32);
const Y: i32 = 64;

/// A new world named `name` in the current worlds root, its machines running.
pub(super) fn fresh(name: &str) -> TestHost {
    let mut s = GameServer::new(0, name.into(), 42);
    s.simulates_block_machines = true;
    TestHost::adopt(s)
}

/// The world `name` opened again by the real opener, in a world whose role is `role` (fixed before the
/// load, as entry fixes it).
pub(super) fn open_as(name: &str, role: KeepRole) -> TestHost {
    let mut s = GameServer::new(0, name.into(), 42);
    s.world.plan_keep.set_role(role);
    s.initial_load().expect("the world opens");
    s.simulates_block_machines = true;
    TestHost::adopt(s)
}

pub(super) fn reopen(name: &str) -> TestHost {
    open_as(name, KeepRole::Keeps)
}

fn dat(name: &str) -> std::path::PathBuf {
    world_dir(name).join("world.dat")
}

pub(super) fn saved(name: &str) -> WorldSave {
    save::read_world_save(&std::fs::read(dat(name)).unwrap()).expect("world.dat reads")
}

pub(super) fn write_saved(name: &str, s: &WorldSave) {
    std::fs::write(dat(name), encode_world_save(s).unwrap()).unwrap();
}

/// The field's encoding in `name`'s `world.dat`.
fn field_bytes(name: &str) -> Vec<u8> {
    bincode::serialize(&saved(name).plan_keep).unwrap()
}

/// `name`'s `world.dat` as a build before field 65 wrote it: the first 64 fields, under footer 76.
pub(super) fn as_footer_76(name: &str) {
    let bytes = std::fs::read(dat(name)).unwrap();
    let (body, version) = split_save_footer(&bytes);
    assert_eq!(version, Some(SAVE_FORMAT_VERSION));
    let mut body = save::body_before_plan_keep(body);
    body.extend_from_slice(&footer_bytes(76));
    std::fs::write(dat(name), body).unwrap();
}

pub(super) fn hut() -> PlanData {
    crate::satoshi::starter_hut_plan()
}

/// A plaque block at `cell` with `row` as its lineage row, as an older engine left it.
pub(super) fn old_row(w: &mut World, cell: Cell, row: ArchitectPlaqueData) {
    w.set_block(cell.0, cell.1 - 1, cell.2, block::STONE);
    w.set_block(cell.0, cell.1, cell.2, block::ARCHITECT_PLAQUE);
    w.architect_plaques.insert(cell, row);
}

/// A pristine column streamed in again: whatever copy is loaded is dropped (side tables untouched) and the
/// column is generated afresh, as streaming generates a column no save holds.
fn regenerate(w: &mut World, c: Cell, bg: &crate::biome::BiomeGenerator) {
    let (cx, cz) = (c.0.div_euclid(16), c.2.div_euclid(16));
    w.discard_column(cx, cz);
    w.generate_column(cx, cz, bg);
}

/// A kept body's stored bytes, as the engine writes them.
pub(super) fn blob(award: &PlanData) -> Vec<u8> {
    plan_keep::deflate(&plan_keep::encode(award)).to_vec()
}

// ── The field ───────────────────────────────────────────────────────

/// Does the plaque window drawn for `cell` (its view built as `GameState::draw_plaque_window` builds it: the
/// cell's row, and the origin flag read from `procgen_plaque_sources`) paint the "Sampled by village procgen"
/// line? Drawn by the real `plan_ui::show_plaque_dialog` in a bare egui context (review of S6a, finding 11
/// row 5: the rendered line, not only the flag under it).
fn draws_village_line(w: &World, cell: Cell) -> bool {
    const LINE: &str = "Sampled by village procgen";
    let view = crate::plan_ui::PlaqueView {
        plaque: w.architect_plaques.get(&cell),
        tip_eligible: false,
        tips_visible: false,
        procgen_source: w.procgen_plaque_sources.contains(&cell),
        counts: None,
        offer: crate::plan_ui::CopyOffer::Nothing,
        maker_lines: Vec::new(),
        claim: false,
        refuse: None,
    };
    assert!(view.plaque.is_some(), "{cell:?} has its row");
    let ctx = egui::Context::default();
    let viewport = crate::screen::ViewportRect::full(1280, 720);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0));
    let mut texts = Vec::new();
    for _ in 0..4 {
        let out = ctx.run(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ctx| {
            crate::plan_ui::show_plaque_dialog(ctx, &viewport, 0, &view, &mut None, None);
        });
        texts = out.shapes.iter().filter_map(|s| match &s.shape { egui::Shape::Text(t) => Some(t.galley.text().to_string()), _ => None }).collect();
    }
    assert!(texts.iter().any(|t| t.starts_with("Original plan authored in")), "the window was drawn: {texts:?}");
    texts.iter().any(|t| t == LINE)
}

#[test]
fn a_world_written_now_has_65_fields_and_an_older_footer_still_loads() {
    // 86 since Tier 3 S9-2 (layout revision 17, blocks 389 to 392, and field 69, the Works); 84 since Tier 3 S8a (layout revision 16, block 388, no field); 83 since Tier 3 S12a (layout revision 15, blocks 386 and 387, and field 68, the lines); 81 since Tier 3
    // S11 (layout revision 14, the mark key, and fields 66 and 67, the Plan tables); 78 since
    // main 0.2.42 merged in (layout revision 13, no new field); 77 was S6a's own footer.
    assert_eq!((WORLD_SAVE_FIELD_COUNT, SAVE_FORMAT_VERSION), (69, 87));
    assert_eq!(allowed_field_counts(84), &[68]);
    assert_eq!(allowed_field_counts(83), &[68]);
    assert_eq!(allowed_field_counts(81), &[67]);
    assert_eq!(allowed_field_counts(78), &[65]);
    assert_eq!(allowed_field_counts(77), &[65]);
    assert_eq!(allowed_field_counts(76), &[64], "the newest older footer keeps its row");
    let _g = WorldsRootGuard::new("keep-footer");
    let mut h = fresh("w");
    let mine = design("Mine", 3);
    let cell = build(&mut h, &mine, (6, Y, 6));
    h.server.try_save().unwrap();
    assert_eq!(split_save_footer(&std::fs::read(dat("w")).unwrap()).1, Some(87), "written now: footer 87");
    let now = saved("w").plan_keep.expect("a keeping world writes the field");
    assert_eq!(now.plaques, vec![SavedPlaquePlan { x: cell.0, y: cell.1, z: cell.2, marker: marker(&washed(&mine)), generated: false }]);

    as_footer_76("w");
    let (old, damaged) = save::read_world_save_reporting(&std::fs::read(dat("w")).unwrap()).expect("footer 76 loads");
    assert!(!damaged, "no damage reported");
    assert!(old.plan_keep.is_none(), "the absent field reads as None: migration pending");
    let mut back = reopen("w");
    assert!(back.server.world.architect_plaques.contains_key(&cell), "the row as saved");
    assert_eq!(back.server.world.plan_keep.bindings().count() + back.server.world.plan_keep.bodies().count(), 0, "an empty keep after migration");
    assert_eq!(body_for(&mut back.server.world, cell), Err(CopyRefusal::NotKept), "an old player build of no shipped Plan");
    back.server.try_save().unwrap();
    assert_eq!(saved("w").plan_keep, Some(SavedPlanKeep::default()), "migrated: Some, and empty");
    assert_eq!(split_save_footer(&std::fs::read(dat("w")).unwrap()).1, Some(87));
}

/// Through each writer and its opener: the server's (`try_save` / `initial_load`), the folder writer
/// (`save_world` / `load_world`), the autosave (`autosave_world` / `load_autosave`), and the record builder
/// (`build_world_save`) the selected-player snapshot and handover use.
#[test]
fn the_keep_survives_a_save_and_reopen_and_an_autosave() {
    let _g = WorldsRootGuard::new("keep-survives");
    let mut h = fresh("w");
    let (a, b) = (design("Kept A", 3), design("Kept B", 2));
    let ca = build(&mut h, &a, (6, Y, 6));
    let cb = build(&mut h, &b, (20, Y, 6));
    let village = hut();
    let cv = build(&mut h, &village, (40, Y, 6));
    h.server.world.plan_keep.bind_raw(cv, PlaquePlan { marker: marker(&washed(&village)), generated: true });
    h.server.world.procgen_plaque_sources.insert(cv);
    let want = crate::plan_keep_save::capture(&h.server.world).expect("Some");
    assert_eq!(want.plaques.len(), 3);
    assert_eq!(want.bodies.len(), 3);
    let check = |w: &mut World, how: &str| {
        assert_eq!(crate::plan_keep_save::capture(w).as_ref(), Some(&want), "{how}: the keep");
        assert_eq!(body_for(w, ca), Ok(washed(&a)), "{how}: A copies");
        assert_eq!(body_for(w, cb), Ok(washed(&b)), "{how}: B copies");
        assert!(w.procgen_plaque_sources.contains(&cv), "{how}: the generated flag");
    };

    // The record builder.
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(0.0, 80.0, 0.0), 1.0);
    let record = save::build_world_save(&h.server.world, std::slice::from_ref(&slot), 42, &[], &[], None, None).expect("a record");
    assert_eq!(record.plan_keep.as_ref(), Some(&want), "the record builder");

    // The server's writer and opener.
    h.server.try_save().unwrap();
    assert_eq!(saved("w").plan_keep.as_ref(), Some(&want), "the server's writer");
    let mut back = reopen("w");
    check(&mut back.server.world, "the server's opener");

    // The folder writer and opener.
    save::save_world("folder", &h.server.world, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    assert_eq!(saved("folder").plan_keep.as_ref(), Some(&want), "the folder writer");
    let mut w = World::new();
    save::load_world("folder", &mut w).unwrap();
    check(&mut w, "the folder opener");

    // The autosave.
    save::autosave_world("auto", &h.server.world, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    let mut w = World::new();
    let (auto, _) = save::load_autosave("auto", &mut w).unwrap();
    assert_eq!(auto.plan_keep.as_ref(), Some(&want), "the autosave writer");
    check(&mut w, "the autosave opener");
}

#[test]
fn a_binding_to_a_missing_body_is_dropped_on_load() {
    let _g = WorldsRootGuard::new("keep-missing-body");
    let mut h = fresh("w");
    let (a, b) = (design("Has Body", 3), design("Lost Body", 2));
    let ca = build(&mut h, &a, (6, Y, 6));
    let cb = build(&mut h, &b, (20, Y, 6));
    h.server.try_save().unwrap();
    let mut s = saved("w");
    s.plan_keep.as_mut().unwrap().bodies.retain(|k| k.marker != marker(&washed(&b)));
    write_saved("w", &s);
    let mut back = reopen("w");
    assert_eq!(back.server.world.plan_keep.binding(cb), None, "the binding with no body is gone");
    assert!(back.server.world.architect_plaques.contains_key(&cb), "its row stays");
    assert_eq!(body_for(&mut back.server.world, cb), Err(CopyRefusal::NotKept));
    assert_eq!(body_for(&mut back.server.world, ca), Ok(washed(&a)), "the other plaque is untouched");
}

#[test]
fn a_valid_body_that_no_binding_names_is_dropped_on_load() {
    let _g = WorldsRootGuard::new("keep-unnamed-body");
    let (a, b, c) = (wall("Named A"), wall("Unnamed B"), wall("Candidate C"));
    let mut h = fresh("w");
    let ca = build(&mut h, &a, (6, Y, 6));
    h.server.try_save().unwrap();
    let mut s = saved("w");
    let keep = s.plan_keep.as_mut().unwrap();
    keep.bodies.push(SavedKeptPlan { marker: marker(&washed(&b)), body: blob(&washed(&b)) });
    keep.bodies.sort_by_key(|k| k.marker);
    write_saved("w", &s);
    let mut back = reopen("w");
    let w = &back.server.world;
    assert!(w.plan_keep.stored(&marker(&washed(&b))).is_none(), "the unreferenced body is gone");
    assert!(w.plan_keep.stored(&marker(&washed(&a))).is_some(), "the referenced one survives");
    assert_eq!(body_for(&mut back.server.world, ca), Ok(washed(&a)));
    back.server.try_save().unwrap();
    let again = saved("w").plan_keep.unwrap();
    assert_eq!(again.bodies.iter().map(|k| k.marker).collect::<Vec<_>>(), vec![marker(&washed(&a))], "an immediate save holds only A");
    // It counts at neither admission site: room for A and C exactly admits C at both.
    let _share = ShareForTest::set(cost(&a) + cost(&c));
    assert_eq!(try_auto(&mut reopen("w"), &c, site(2)), Ok(site(2)), "auto-build");
    assert!(try_confirm(&mut reopen("w"), &c, site(3)).is_ok(), "Confirm");
}

/// Washed at rest (review 2 of S6a: the session's privacy decision, which replaces "the load decodes no kept
/// body"): a blob that would inflate past 1 MiB and a body with a typed title under its own marker are both
/// read at the open, under the copy check's bound, and dropped with their bindings; neither is ever given as
/// a copy, and an immediate save holds neither.
#[test]
fn a_world_open_washes_every_kept_body() {
    let _g = WorldsRootGuard::new("keep-load-washes");
    let mut h = fresh("w");
    let (cbig, ctyped) = ((6, Y + 1, 6), (9, Y + 1, 6));
    let big = plan_keep::deflate(&vec![0u8; 3 << 20]).to_vec();
    let typed = design("A Typed Title", 3);
    let tm = marker(&typed);
    for c in [cbig, ctyped] {
        old_row(&mut h.server.world, c, ArchitectPlaqueData::from_plan(&typed));
    }
    h.server.world.plan_keep.store_raw([7; 32], big.clone().into_boxed_slice());
    h.server.world.plan_keep.bind_raw(cbig, PlaquePlan { marker: [7; 32], generated: false });
    h.server.world.plan_keep.store_raw(tm, blob(&typed).into_boxed_slice());
    h.server.world.plan_keep.bind_raw(ctyped, PlaquePlan { marker: tm, generated: false });
    h.server.try_save().unwrap();
    let before = saved("w").plan_keep.unwrap();
    assert_eq!(before.bodies.len(), 2, "both were saved");
    let mut back = reopen("w");
    let w = &back.server.world;
    assert!(w.plan_keep.stored(&[7; 32]).is_none() && w.plan_keep.stored(&tm).is_none(), "the open dropped both bodies");
    assert!(w.plan_keep.binding(cbig).is_none() && w.plan_keep.binding(ctyped).is_none(), "and their bindings");
    assert_eq!(body_for(&mut back.server.world, cbig), Err(CopyRefusal::NotKept), "the bomb is never a copy");
    assert_eq!(body_for(&mut back.server.world, ctyped), Err(CopyRefusal::NotKept), "nor the typed title");
    back.server.try_save().unwrap();
    assert_eq!(saved("w").plan_keep, Some(SavedPlanKeep::default()), "an immediate save holds neither");
}

/// Review 2 of S6a (washed at rest, the plain open): an author's npub sits in a kept body's derivation link
/// while its title is the canonical two words, stored uncompressed beside a real award. Opening the world and
/// saving it leaves no byte of the npub in `world.dat`; the authored body and its binding are gone, the award
/// still copies.
#[test]
fn a_plain_open_and_save_leaves_no_author_in_the_keep() {
    use crate::plan_keep_save::fixtures::{author_in_a_link, has};
    let _g = WorldsRootGuard::new("keep-open-washes-author");
    let npub = crate::world_export::tests::key_npub();
    let good_plan = design("Open Good", 3);
    let mut h = fresh("w");
    let good = build(&mut h, &good_plan, (6, Y, 6));
    h.server.try_save().unwrap();
    drop(h);
    let (_, am, ablob) = author_in_a_link(&npub);
    let ac = (20, Y + 1, 6);
    let mut s = saved("w");
    let keep = s.plan_keep.as_mut().unwrap();
    keep.bodies.push(SavedKeptPlan { marker: am, body: ablob });
    keep.plaques.push(SavedPlaquePlan { x: ac.0, y: ac.1, z: ac.2, marker: am, generated: false });
    write_saved("w", &s);
    assert!(has(&std::fs::read(dat("w")).unwrap(), npub.as_bytes()), "the save holds the npub");
    let mut back = reopen("w");
    assert!(back.server.world.plan_keep.binding(ac).is_none(), "the authored binding is gone at the open");
    assert_eq!(body_for(&mut back.server.world, ac), Err(CopyRefusal::NotKept));
    assert_eq!(body_for(&mut back.server.world, good), Ok(washed(&good_plan)), "the award still copies");
    back.server.try_save().unwrap();
    assert!(!has(&std::fs::read(dat("w")).unwrap(), npub.as_bytes()), "no byte of the npub after the save");
    let keep = saved("w").plan_keep.unwrap();
    assert!(keep.bodies.iter().all(|b| b.marker != am) && keep.plaques.iter().all(|p| p.marker != am), "nor its body or binding");
}

/// Review 3 of S6a (finding 1, the engine's own write path): when native open selects a returning player's
/// personal record it writes the world's loaded snapshot back (`chunk_stream`, through
/// `personal_adapter::write_world_snapshot`). A `world.dat` holding an author's npub in a kept body, opened by
/// the real opener and written back through that funnel, holds no byte of the npub on disk after the write;
/// the authored body and binding are gone and the built award's binding stays.
#[test]
fn the_personal_record_write_at_open_carries_the_washed_keep() {
    use crate::plan_keep_save::fixtures::{author_in_a_link, has};
    let _g = WorldsRootGuard::new("keep-personal-write-washes");
    let npub = crate::world_export::tests::key_npub();
    let mut h = fresh("w");
    let good = build(&mut h, &design("Personal Good", 3), (6, Y, 6));
    h.server.try_save().unwrap();
    drop(h);
    let (_, am, ablob) = author_in_a_link(&npub);
    let ac = (20, Y + 1, 6);
    let mut s = saved("w");
    let keep = s.plan_keep.as_mut().unwrap();
    keep.bodies.push(SavedKeptPlan { marker: am, body: ablob });
    keep.plaques.push(SavedPlaquePlan { x: ac.0, y: ac.1, z: ac.2, marker: am, generated: false });
    write_saved("w", &s);
    assert!(has(&std::fs::read(dat("w")).unwrap(), npub.as_bytes()), "the save holds the npub");
    let mut w = World::new();
    let opened = crate::world_open::open_world("w", &mut w, crate::world_open::AutosavePolicy::Prefer).expect("the world opens");
    let crate::world_open::OpenedWorld::Loaded { save: snapshot, .. } = opened else { panic!("a saved world loads") };
    let mut snapshot = *snapshot;
    let dir = world_dir("w");
    crate::handover::live::personal_adapter::write_world_snapshot(&dir, &dir, &mut snapshot).expect("the snapshot write");
    assert!(!has(&std::fs::read(dat("w")).unwrap(), npub.as_bytes()), "no byte of the npub after the write");
    let keep = saved("w").plan_keep.unwrap();
    assert!(keep.bodies.iter().all(|b| b.marker != am) && keep.plaques.iter().all(|p| p.marker != am), "nor its body or binding");
    assert!(keep.plaques.iter().any(|p| (p.x, p.y, p.z) == good), "the award's binding stays");
}

/// Review of F6 (finding 4) — the personal-record write keeps a clean keep byte for byte. A clean field 65 (a
/// valid body stored uncompressed, which a re-encode would change, and the plaque rows reversed, out of the
/// order the wash sorts them into) is opened by the real opener and written back through
/// `personal_adapter::write_world_snapshot`: the field on disk is byte-identical to the one given, so the
/// writer kept the original field rather than the wash's sorted clone.
#[test]
fn the_personal_record_write_carries_a_clean_keep_byte_for_byte() {
    use crate::plan_keep_save::fixtures::loose_award;
    let _g = WorldsRootGuard::new("keep-personal-write-clean");
    let mut h = fresh("w");
    build(&mut h, &design("Personal Clean", 3), (6, Y, 6));
    h.server.try_save().unwrap();
    drop(h);
    let (_, lm, lblob) = loose_award(&design("Loose Clean", 2));
    let mut s = saved("w");
    let keep = s.plan_keep.as_mut().unwrap();
    keep.bodies.push(SavedKeptPlan { marker: lm, body: lblob });
    keep.plaques.push(SavedPlaquePlan { x: 20, y: Y + 1, z: 6, marker: lm, generated: false });
    keep.plaques.reverse();
    write_saved("w", &s);
    let clean = field_bytes("w");
    let mut sorted = s.plan_keep.clone();
    assert!(!crate::plan_keep_save::wash_at_rest(&mut sorted), "the keep is clean: the wash drops nothing");
    assert_ne!(bincode::serialize(&sorted).unwrap(), clean, "but its rows are not in the order the wash would write them");
    let mut w = World::new();
    let opened = crate::world_open::open_world("w", &mut w, crate::world_open::AutosavePolicy::Prefer).expect("the world opens");
    let crate::world_open::OpenedWorld::Loaded { save: snapshot, .. } = opened else { panic!("a saved world loads") };
    let mut snapshot = *snapshot;
    assert_eq!(bincode::serialize(&snapshot.plan_keep).unwrap(), clean, "the snapshot carries the field as written");
    let dir = world_dir("w");
    crate::handover::live::personal_adapter::write_world_snapshot(&dir, &dir, &mut snapshot).expect("the snapshot write");
    assert_eq!(field_bytes("w"), clean, "the written field 65 is the given one, byte for byte");
}

/// Review 2 of S6a (washed at rest, asleep): a sleeping world is washed too. Clean (a valid body stored
/// uncompressed, which a re-encode would change, rows out of the engine's order): the asleep save writes the
/// field back byte for byte. Dirty (an author's npub in a kept body's link): the asleep save writes the washed
/// field, with no byte of the npub, the authored body and binding gone and the rest kept as it was.
#[test]
fn an_asleep_world_is_washed_and_carries_its_keep_byte_for_byte_only_when_nothing_was_dropped() {
    use crate::plan_keep_save::fixtures::{author_in_a_link, has, loose_award};
    let _g = WorldsRootGuard::new("keep-asleep-wash");
    let npub = crate::world_export::tests::key_npub();
    let mut h = fresh("w");
    let good = build(&mut h, &design("Asleep Good", 3), (6, Y, 6));
    h.server.try_save().unwrap();
    drop(h);
    let (_, lm, lblob) = loose_award(&design("Loose", 2));
    let lc = (20, Y + 1, 6);
    let mut s = saved("w");
    let keep = s.plan_keep.as_mut().unwrap();
    keep.bodies.push(SavedKeptPlan { marker: lm, body: lblob.clone() });
    keep.plaques.push(SavedPlaquePlan { x: lc.0, y: lc.1, z: lc.2, marker: lm, generated: false });
    keep.plaques.reverse();
    write_saved("w", &s);
    let clean = field_bytes("w");
    open_as("w", KeepRole::Asleep).server.try_save().unwrap();
    assert_eq!(field_bytes("w"), clean, "clean: carried byte for byte");

    let (_, am, ablob) = author_in_a_link(&npub);
    let ac = (34, Y + 1, 6);
    let mut s = saved("w");
    let keep = s.plan_keep.as_mut().unwrap();
    keep.bodies.push(SavedKeptPlan { marker: am, body: ablob });
    keep.plaques.push(SavedPlaquePlan { x: ac.0, y: ac.1, z: ac.2, marker: am, generated: false });
    write_saved("w", &s);
    assert!(has(&std::fs::read(dat("w")).unwrap(), npub.as_bytes()), "the save holds the npub");
    open_as("w", KeepRole::Asleep).server.try_save().unwrap();
    assert!(!has(&std::fs::read(dat("w")).unwrap(), npub.as_bytes()), "dirty: no byte of the npub after the asleep save");
    let keep = saved("w").plan_keep.unwrap();
    assert!(keep.bodies.iter().all(|b| b.marker != am) && keep.plaques.iter().all(|p| p.marker != am), "the authored body and binding are gone");
    assert!(keep.bodies.iter().any(|b| b.marker == lm && b.body == lblob), "the loose body is kept byte for byte");
    assert!(keep.plaques.iter().any(|p| (p.x, p.y, p.z) == lc && p.marker == lm), "and its binding");
    assert!(keep.plaques.iter().any(|p| (p.x, p.y, p.z) == good), "and the built plaque's");
}

// ── The migration (decision 6) ──────────────────────────────────────

/// Old plaques: an old village plaque and old player builds of the Starter Hut (Master-built and
/// Licence-built) are bound to the award with `generated` clear; a commissioned build, a lineage that only
/// ends in a shipped hash, an exact chain whose origin alone differs, and any other build are not. A
/// pristine village column, which no save holds, is bound by its installer once it is generated again.
/// Saving and loading again changes nothing. The same save restored into a joined client's world binds
/// nothing.
#[test]
fn old_plaques_are_bound_once_on_load_and_only_where_the_whole_row_is_a_shipped_plans() {
    let _g = WorldsRootGuard::new("keep-migration");
    let mut h = fresh("w");
    let hut = hut();
    let master = crate::plan::PlanData { is_master: true, ..hut.clone() };
    let licence = crate::plan::PlanData { is_master: false, ..hut.clone() };
    let cm = build(&mut h, &master, (6, Y, 6));
    let cl = build(&mut h, &licence, (30, Y, 6));
    // A village, one of its columns edited (so saved) and the rest pristine.
    let (bg, village) = super::plan_keep::generate_village(&mut h.server.world);
    let edited = village[0];
    h.server.world.place_player_block(edited.0 + 1, edited.1 + 3, edited.2, block::STONE);
    let pristine: Vec<Cell> =
        village.iter().copied().filter(|c| (c.0.div_euclid(16), c.2.div_euclid(16)) != (edited.0.div_euclid(16), edited.2.div_euclid(16))).collect();
    assert!(!pristine.is_empty(), "the village spans more than one column");
    // The rows that must not bind.
    let w = &mut h.server.world;
    let credit = crate::builder::BuilderCredit {
        villager_name: "Bob".into(),
        village_name: Some("Oakvale".into()),
        commissioner_npub: "local-player-0".into(),
    };
    let commissioned = (60, Y + 1, 6);
    old_row(w, commissioned, ArchitectPlaqueData::from_plan_with_credit(&hut, Some(credit)));
    let longer = (63, Y + 1, 6);
    let mut row = ArchitectPlaqueData::from_plan(&hut);
    row.chain.insert(0, link("An ancestor", [3; 32]));
    old_row(w, longer, row);
    let origin = (66, Y + 1, 6);
    let mut row = ArchitectPlaqueData::from_plan(&hut);
    row.authored_in = if hut.authored_in == "creative" { "survival".into() } else { "creative".into() };
    old_row(w, origin, row);
    let other = (69, Y + 1, 6);
    old_row(w, other, ArchitectPlaqueData::from_plan(&design("Other", 2)));
    h.server.try_save().unwrap();
    let with_keep = saved("w");
    assert!(with_keep.plan_keep.as_ref().is_some_and(|k| !k.plaques.is_empty()));
    as_footer_76("w");

    // A joined client's world takes nothing from either form of the save: the field, or the migration.
    let old = saved("w");
    assert!(old.plan_keep.is_none());
    for (what, s) in [("a save with the field", &with_keep), ("a save to migrate", &old)] {
        let mut joined = World::new();
        joined.plan_keep.set_role(KeepRole::Off);
        save::apply_world_save_state(&mut joined, s);
        assert_eq!(joined.plan_keep.bindings().count() + joined.plan_keep.bodies().count(), 0, "{what}: a joined client keeps nothing");
        assert!(crate::plan_keep_save::capture(&joined).is_none(), "{what}: and writes nothing");
    }

    let mut back = reopen("w");
    let w = &mut back.server.world;
    for (cell, what) in [(cm, "Master-built hut"), (cl, "Licence-built hut")] {
        assert_eq!(w.plan_keep.binding(cell), Some(PlaquePlan { marker: marker(&award_shipped(&hut)), generated: false }), "{what}");
        assert_eq!(body_for(w, cell), Ok(award_shipped(&hut)), "{what}: copies the shipped award");
    }
    let shipped = |w: &World, c: Cell| {
        crate::plan_wash::shipped_plans().into_iter().find(|p| ArchitectPlaqueData::from_plan(p).chain == w.architect_plaques[&c].chain).expect("shipped")
    };
    let edited_plan = shipped(w, edited);
    assert_eq!(w.plan_keep.binding(edited), Some(PlaquePlan { marker: marker(&award_shipped(&edited_plan)), generated: false }), "old village plaque, edited column");
    assert!(!w.procgen_plaque_sources.contains(&edited), "its sampled-by-village line is not claimed");
    assert!(!draws_village_line(w, edited), "and the edited column's window does not draw it");
    assert_eq!(body_for(w, edited), Ok(award_shipped(&edited_plan)));
    // A copy is taken from it, and (with the two huts above) from the migration's plaques: never a Master.
    for c in [cm, cl, edited] {
        let copy = super::plan_copy::copy_taken(w, c, "a copy from a plaque bound by the migration");
        assert!(!copy.is_master && !crate::vendor::plan_listing_allowed(crate::vendor::VendorMode::SellPlanMaster, &copy));
    }
    for &c in &pristine {
        assert_eq!(w.plan_keep.binding(c).map(|b| b.generated), Some(false), "pristine {c:?}: bound by the migration, flag clear");
        assert!(!w.procgen_plaque_sources.contains(&c));
        assert!(!draws_village_line(w, c), "pristine {c:?}: no line straight after the migration");
    }
    for (cell, what) in [(commissioned, "commissioned"), (longer, "a longer lineage"), (origin, "the other origin"), (other, "another build")] {
        assert_eq!(w.plan_keep.binding(cell), None, "{what} is not bound");
        assert_eq!(body_for(w, cell), Err(CopyRefusal::NotKept), "{what}");
    }

    // Saving and loading again changes nothing.
    back.server.try_save().unwrap();
    let first = field_bytes("w");
    let mut again = reopen("w");
    again.server.try_save().unwrap();
    assert_eq!(field_bytes("w"), first, "a second load binds nothing more");

    // The pristine columns stream in and the village is generated again: the installer's binding and flag.
    let w = &mut again.server.world;
    for &c in &pristine {
        regenerate(w, c, &bg);
    }
    for &c in &pristine {
        let p = shipped(w, c);
        assert_eq!(w.plan_keep.binding(c), Some(PlaquePlan { marker: marker(&award_shipped(&p)), generated: true }), "pristine {c:?} after generation");
        assert!(w.procgen_plaque_sources.contains(&c), "and its flag");
        assert!(draws_village_line(w, c), "pristine {c:?}: the window draws the line once the village is generated again");
        assert_eq!(body_for(w, c), Ok(award_shipped(&p)));
    }
}

/// Whole-row equality identifies a shipped Plan only where its row names that Plan alone: every bundled
/// Plan and the Starter Hut have such a row and an old plaque holding it is bound. An empty chain would be
/// the row of every legacy Plan with no lineage and that origin, so an old row with an empty chain is bound
/// to nothing. No two different awards share a row the migration uses.
#[test]
fn the_migration_binds_only_rows_that_name_one_shipped_plan() {
    let rows = crate::plan_keep_save::shipped_rows();
    let shipped = crate::plan_wash::shipped_plans();
    let named: Vec<&PlanData> = shipped.iter().filter(|p| !p.derivation_chain.is_empty()).collect();
    assert_eq!(rows.len(), named.len(), "every shipped Plan with a lineage has a row of its own");
    let mut w = World::new();
    for (i, p) in shipped.iter().enumerate() {
        old_row(&mut w, (4 * i as i32, Y + 1, 0), ArchitectPlaqueData::from_plan(p));
    }
    let mut s = save::minimal_world_save_for_tests(3);
    s.architect_plaques = w
        .architect_plaques
        .iter()
        .map(|(&(x, y, z), chain)| crate::save::SavedArchitectPlaque { x, y, z, chain: chain.clone() })
        .collect();
    let empty_row = (-8, Y + 1, 0);
    let mut legacy = design("No Lineage", 2);
    legacy.derivation_chain.clear();
    old_row(&mut w, empty_row, ArchitectPlaqueData::from_plan(&legacy));
    s.architect_plaques.push(crate::save::SavedArchitectPlaque { x: -8, y: Y + 1, z: 0, chain: ArchitectPlaqueData::from_plan(&legacy) });
    assert!(s.plan_keep.is_none());
    save::apply_world_save_state(&mut w, &s);
    assert_eq!(w.plan_keep.binding(empty_row), None, "an empty chain names no Plan");
    for (i, p) in shipped.iter().enumerate() {
        let cell = (4 * i as i32, Y + 1, 0);
        if p.derivation_chain.is_empty() {
            assert_eq!(w.plan_keep.binding(cell), None, "{}: an empty chain names no Plan", p.name);
        } else {
            assert_eq!(body_for(&mut w, cell), Ok(award_shipped(p)), "{}", p.name);
        }
    }
}

/// A world whose field is `Some` and empty holds a row that equals a shipped Plan's (a zero-cell anchor with
/// the Starter Hut's lineage and origin, finished under S6a): it stays unbound across a reopen.
#[test]
fn a_world_whose_keep_is_some_and_empty_is_not_migrated_again() {
    let _g = WorldsRootGuard::new("keep-some-empty");
    let mut h = fresh("w");
    let mut empty = hut();
    empty.cells.clear();
    let at = (6, Y, 6);
    h.set_block(at.0, at.1, at.2, block::STONE);
    h.server.world.construction_anchors.insert(at, anchor_data(empty.clone(), at));
    let cell = plan::complete_build(&mut h.server.world, at).and_then(|d| d.plaque).expect("a plaque");
    assert_eq!(
        bincode::serialize(&h.server.world.architect_plaques[&cell]).unwrap(),
        bincode::serialize(&ArchitectPlaqueData::from_plan(&hut())).unwrap(),
        "its row equals the shipped Plan's"
    );
    assert_eq!(h.server.world.plan_keep.binding(cell), None, "unbound: it was empty");
    h.server.try_save().unwrap();
    assert_eq!(saved("w").plan_keep, Some(SavedPlanKeep::default()));
    let mut back = reopen("w");
    assert_eq!(back.server.world.plan_keep.binding(cell), None, "not migrated again");
    assert_eq!(body_for(&mut back.server.world, cell), Err(CopyRefusal::NotKept));
}

// ── Asleep (decision 2) ─────────────────────────────────────────────

/// Edited columns: an old Starter Hut plaque, and one finished during an asleep session of a world that had
/// never been migrated. The asleep session saves `None` back; the awake reopen binds both (the recorded
/// exception); a second asleep-then-awake cycle binds nothing more, and an asleep save writes back what it
/// loaded byte for byte even when that is not in the order the engine writes.
#[test]
fn a_never_migrated_world_opened_asleep_saves_none_and_is_migrated_when_next_opened_awake() {
    let _g = WorldsRootGuard::new("keep-asleep-migration");
    let hut = hut();
    let mut h = fresh("w");
    let old = build(&mut h, &hut, (6, Y, 6));
    h.server.try_save().unwrap();
    as_footer_76("w");

    let mut asleep = open_as("w", KeepRole::Asleep);
    assert!(asleep.server.world.plan_keep.binding(old).is_none(), "asleep: no migration");
    let during = build(&mut asleep, &hut, (30, Y, 6));
    assert!(asleep.server.world.plan_keep.binding(during).is_none(), "asleep: nothing bound");
    asleep.server.try_save().unwrap();
    assert!(saved("w").plan_keep.is_none(), "an asleep world saves back None");

    let mut awake = reopen("w");
    for c in [old, during] {
        assert_eq!(body_for(&mut awake.server.world, c), Ok(award_shipped(&hut)), "{c:?}: bound by the migration");
    }
    awake.server.try_save().unwrap();
    let migrated = field_bytes("w");

    // A second cycle: what is finished asleep now is not migrated, and the field comes back as it went.
    let mut asleep = open_as("w", KeepRole::Asleep);
    let late = build(&mut asleep, &hut, (50, Y, 6));
    asleep.server.try_save().unwrap();
    assert_eq!(field_bytes("w"), migrated, "the asleep save writes back what it loaded");
    let mut awake = reopen("w");
    assert_eq!(body_for(&mut awake.server.world, late), Err(CopyRefusal::NotKept), "nothing more is bound");
    assert_eq!(body_for(&mut awake.server.world, old), Ok(award_shipped(&hut)));

    // Byte for byte, even out of the engine's order and with a body nothing binds (a valid one: the asleep
    // open washes too, and carries the field byte for byte only when the wash drops nothing; review 2).
    let mut s = saved("w");
    let keep = s.plan_keep.as_mut().unwrap();
    let (_, lm, lblob) = crate::plan_keep_save::fixtures::loose_award(&design("Unbound", 2));
    keep.bodies.push(SavedKeptPlan { marker: lm, body: lblob });
    keep.plaques.reverse();
    keep.plaques.push(SavedPlaquePlan { x: 1, y: 2, z: 3, marker: [9; 32], generated: true });
    write_saved("w", &s);
    let odd = field_bytes("w");
    let asleep = open_as("w", KeepRole::Asleep);
    asleep.server.try_save().unwrap();
    assert_eq!(field_bytes("w"), odd, "carried byte for byte");
}

// ── At use (decision 2) ─────────────────────────────────────────────

/// Two plaques bound to one award by real builds and a third to another; the first award's stored blob goes
/// bad in the running world in each way in turn: the copy answers "not kept" and every binding to it goes
/// at once; the third is untouched.
#[test]
fn a_kept_body_that_goes_bad_in_a_running_world_is_dropped_when_used() {
    let (a, b) = (design("Spoiled", 3), design("Untouched", 2));
    let (wa, wb) = (washed(&a), washed(&b));
    let ma = marker(&wa);
    let mut unsound = wa.clone();
    unsound.cells[0].rx = 200;
    let not_award = design("A Typed Title", 3);
    let huge = {
        let mut long = wa.clone();
        long.derivation_chain = (0..16_000u32).map(|i| link("", { let mut h = [0; 32]; h[..4].copy_from_slice(&i.to_le_bytes()); h })).collect();
        long
    };
    let mut trailing_stream = blob(&wa);
    trailing_stream.extend_from_slice(b"SENTINEL");
    let mut padded = plan_keep::encode(&wa);
    padded.extend_from_slice(b"SENTINEL");
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("an unsound body", blob(&unsound)),
        ("a body that is not an award", blob(&not_award)),
        ("a body over the bound", blob(&huge)),
        ("a body of another marker", blob(&wb)),
        ("a stream followed by a sentinel", trailing_stream),
        ("a payload followed by a sentinel", plan_keep::deflate(&padded).to_vec()),
    ];
    for (what, bad) in cases {
        let mut h = super::plan_keep::host();
        let c1 = build(&mut h, &a, (6, Y, 6));
        let c2 = build(&mut h, &a, (20, Y, 6));
        let c3 = build(&mut h, &b, (34, Y, 6));
        let w = &mut h.server.world;
        w.plan_keep.store_raw(ma, bad.into_boxed_slice());
        assert_eq!(body_for(w, c1), Err(CopyRefusal::NotKept), "{what}");
        assert_eq!(w.plan_keep.binding(c1), None, "{what}: the pressed binding went");
        assert_eq!(w.plan_keep.binding(c2), None, "{what}: and the other binding to that body, at once");
        assert!(w.plan_keep.stored(&ma).is_none(), "{what}: and the body");
        assert_eq!(body_for(w, c3), Ok(wb.clone()), "{what}: the third is untouched");
    }
}

/// Two bodies stored under their own true markers, as an imported save could hold them: a sound Plan with
/// a typed title, and a washed Plan with a cell outside its sizes. The marker check alone cannot refuse
/// them; the copy answers "not kept" and every binding to each goes. (The inventory leg is step F3's.)
#[test]
fn a_kept_body_that_matches_its_marker_but_is_not_an_award_or_not_sound_is_refused_at_use() {
    let typed = design("Mine, Typed", 3);
    // Washed after the cell is moved, so its form is an award's (its two-word title is its own) and only its
    // soundness is wrong (review of S6a, finding 11: a cell moved after washing also breaks the title, and
    // an award-form check alone would refuse that).
    let mut moved = design("Outside", 3);
    moved.cells[0].rz = 5;
    let outside = washed(&moved);
    assert!(crate::plan_wash::is_award(&outside), "an award's form");
    assert!(!crate::plan_wash::is_sound(&outside, crate::plan_wash::blocks()), "and unsound");
    assert!(crate::plan_wash::is_sound(&typed, crate::plan_wash::blocks()) && !crate::plan_wash::is_award(&typed), "typed: sound, no award");
    for (what, body) in [("a typed title", typed), ("a cell outside its sizes", outside)] {
        let mut h = super::plan_keep::host();
        let m = marker(&body);
        let cells = [(6, Y + 1, 6), (9, Y + 1, 6)];
        for c in cells {
            old_row(&mut h.server.world, c, ArchitectPlaqueData::from_plan(&body));
            h.server.world.plan_keep.bind_raw(c, PlaquePlan { marker: m, generated: false });
        }
        h.server.world.plan_keep.store_raw(m, blob(&body).into_boxed_slice());
        super::plan_copy::takes_nothing(&mut h.server.world, cells[0], CopyRefusal::NotKept, what);
        assert!(h.server.world.plan_keep.binding(cells[1]).is_none(), "{what}: every binding to it is gone");
        assert!(h.server.world.plan_keep.stored(&m).is_none(), "{what}: and the body");
    }
}

/// The copy path's inflation is a bounded read: with a small bound injected, a blob that would expand far
/// past it is refused after at most bound + 1 bytes have been read from the inflater, on the copy path and
/// on export's preflight.
#[test]
fn inflating_reads_no_more_than_its_bound_and_one_byte() {
    const BOUND: u64 = 4096;
    let mut h = super::plan_keep::host();
    let cell = build(&mut h, &design("Bomb", 3), (6, Y, 6));
    let m = h.server.world.plan_keep.binding(cell).unwrap().marker;
    h.server.world.plan_keep.store_raw(m, plan_keep::deflate(&vec![0u8; 8 << 20]));
    let _bound = plan_keep::InflateForTest::set(BOUND);
    assert_eq!(body_for(&mut h.server.world, cell), Err(CopyRefusal::NotKept));
    assert_eq!(plan_keep::InflateForTest::inflations(), 1);
    let read = plan_keep::InflateForTest::last_read();
    assert!(read > 0 && read <= BOUND + 1, "{read} bytes read from the inflater");

    // Export's preflight (its own 16 MiB bound, here the injected one): the same blob names no one, and is
    // refused after at most the bound and one byte.
    let keep = Some(SavedPlanKeep {
        bodies: vec![SavedKeptPlan { marker: m, body: plan_keep::deflate(&vec![0u8; 8 << 20]).into_vec() }],
        plaques: vec![SavedPlaquePlan { x: cell.0, y: cell.1, z: cell.2, marker: m, generated: false }],
    });
    assert!(!crate::plan_keep_save::keep_names_an_author(&keep, |_| true), "not read as a Plan");
    assert_eq!(plan_keep::InflateForTest::inflations(), 2);
    let read = plan_keep::InflateForTest::last_read();
    assert!(read > 0 && read <= BOUND + 1, "export: {read} bytes read from the inflater");
}

// ── Lifetime and the digest ─────────────────────────────────────────

#[test]
fn leaving_a_world_empties_the_keep() {
    let mut h = super::plan_keep::host();
    let a = design("Left Behind", 3);
    let cell = build(&mut h, &a, (6, Y, 6));
    let w = &mut h.server.world;
    assert!(w.plan_keep.binding(cell).is_some());
    w.clear();
    assert_eq!(w.plan_keep.bindings().count() + w.plan_keep.bodies().count(), 0, "World::clear empties it");
    assert_eq!(w.plan_keep.role(), KeepRole::Keeps, "the role is the session's");
    // Another world is entered at the same coordinates.
    save::apply_world_save_state(w, &save::minimal_world_save_for_tests(9));
    old_row(w, cell, ArchitectPlaqueData::from_plan(&a));
    assert_eq!(body_for(w, cell), Err(CopyRefusal::NotKept), "nothing at the same coordinates");
    assert!(w.plan_keep.stored(&marker(&washed(&a))).is_none());
}

/// As field 64's test does: blocks and plaque rows held fixed, the digest changes when only a binding
/// changes and when only a stored body changes.
#[test]
fn the_live_digest_covers_the_keep() {
    let _g = WorldsRootGuard::new("keep-digest");
    let mut s = GameServer::new(0, "digest".into(), 42);
    let (a, b) = (washed(&design("Digest A", 3)), washed(&design("Digest B", 3)));
    let cell = (6, Y + 1, 6);
    old_row(&mut s.world, cell, ArchitectPlaqueData::from_plan(&a));
    s.world.plan_keep.store_raw(marker(&a), blob(&a).into_boxed_slice());
    s.world.plan_keep.store_raw(marker(&b), blob(&b).into_boxed_slice());
    s.world.plan_keep.bind_raw(cell, PlaquePlan { marker: marker(&a), generated: false });
    let base = s.sim_digest();
    assert_eq!(base, s.sim_digest());
    s.world.plan_keep.bind_raw(cell, PlaquePlan { marker: marker(&b), generated: false });
    assert_ne!(base, s.sim_digest(), "only the binding changed");
    s.world.plan_keep.bind_raw(cell, PlaquePlan { marker: marker(&a), generated: true });
    assert_ne!(base, s.sim_digest(), "only the binding's generated flag changed");
    s.world.plan_keep.bind_raw(cell, PlaquePlan { marker: marker(&a), generated: false });
    assert_eq!(base, s.sim_digest());
    let mut other = blob(&a);
    other.push(0);
    s.world.plan_keep.store_raw(marker(&a), other.into_boxed_slice());
    assert_ne!(base, s.sim_digest(), "only a stored body changed");
}

// ── Budget legs that need a save ────────────────────────────────────

/// An older-footer save holds active anchors that together pass the share: each completes bound.
#[test]
fn anchors_from_an_older_save_that_together_pass_the_share_all_bind() {
    let _g = WorldsRootGuard::new("keep-old-anchors");
    let walls: Vec<PlanData> = (0..3).map(|i| wall(&format!("Old Anchor {i}"))).collect();
    let _share = ShareForTest::set(cost(&walls[0]));
    let mut h = fresh("w");
    let sites: Vec<Cell> = (0..3).map(|i| site(i as i32)).collect();
    for (p, &at) in walls.iter().zip(&sites) {
        for x in 0..32 {
            h.set_block(at.0 + x, at.1, at.2, block::STONE);
        }
        h.server.world.construction_anchors.insert(at, anchor_data(p.clone(), at));
    }
    h.server.try_save().unwrap();
    as_footer_76("w");
    let mut back = reopen("w");
    assert_eq!(try_auto(&mut back, &wall("New"), site(5)), Err(BuildStartError::KeepFull), "the share is passed");
    for _ in 0..5000 {
        if back.server.world.construction_anchors.is_empty() {
            break;
        }
        back.tick(4);
    }
    assert!(back.server.world.construction_anchors.is_empty(), "every old anchor finished");
    for (p, &at) in walls.iter().zip(&sites) {
        let cell = plaque_of(&back.server.world, p, at).expect("a plaque");
        assert_eq!(body_for(&mut back.server.world, cell), Ok(washed(p)), "each binds");
    }
}

/// Many highly compressible long-lineage bodies inside the share: no body is retained decoded at load (the
/// keep holds the deflated bytes, exactly as saved; the open's wash inflates each once, review 2 of S6a, and
/// keeps none of it), and one copy decodes one.
#[test]
fn the_keep_in_memory_is_its_deflated_bytes() {
    let _g = WorldsRootGuard::new("keep-deflated");
    let mut h = fresh("w");
    let mut cells = Vec::new();
    for i in 0..6u8 {
        let mut p = design(&format!("Long {i}"), 2);
        let own = p.derivation_chain[0].clone();
        p.derivation_chain = (0..2000u32).map(|k| link("", { let mut x = [i; 32]; x[..4].copy_from_slice(&k.to_le_bytes()); x })).chain([own]).collect();
        cells.push((build(&mut h, &p, (6 + 12 * i32::from(i), Y, 6)), washed(&p)));
    }
    h.server.try_save().unwrap();
    let saved_keep = saved("w").plan_keep.unwrap();
    let _count = plan_keep::InflateForTest::set(u64::MAX);
    let mut back = reopen("w");
    assert_eq!(plan_keep::InflateForTest::inflations(), 6, "the open's wash reads each body once");
    let w = &mut back.server.world;
    let held: usize = w.plan_keep.bodies().map(|(_, b)| b.len()).sum();
    let saved_len: usize = saved_keep.bodies.iter().map(|k| k.body.len()).sum();
    assert_eq!(held, saved_len, "what the keep holds is what it saved: deflated bytes");
    let raw: usize = cells.iter().map(|(_, award)| plan_keep::encode(award).len()).sum();
    assert!(raw > 4 * held, "decoded, they would be far larger ({raw} against {held})");
    let (cell, award) = &cells[0];
    assert_eq!(body_for(w, *cell).as_ref(), Ok(award));
    assert_eq!(plan_keep::InflateForTest::inflations(), 7, "one copy decodes one");
}

// ── Reopen legs of the Keep group ───────────────────────────────────

/// Both plaques in one world, in both build orders, and again after a reopen.
#[test]
fn a_master_and_its_licence_copy_built_side_by_side_each_copy_their_own_plaque() {
    let _g = WorldsRootGuard::new("keep-master-licence");
    let master = PlanData { is_master: true, ..design("Mastered", 3) };
    let licence = PlanData { is_master: false, ..master.clone() };
    assert_eq!(washed(&master), washed(&licence), "one design, one award");
    for (name, first, second) in [("ml", &master, &licence), ("lm", &licence, &master)] {
        let mut h = fresh(name);
        let c1 = build(&mut h, first, (6, Y, 6));
        let c2 = build(&mut h, second, (20, Y, 6));
        for c in [c1, c2] {
            assert_eq!(body_for(&mut h.server.world, c), Ok(washed(&master)), "{name}: {c:?}");
        }
        h.server.try_save().unwrap();
        let mut back = reopen(name);
        for c in [c1, c2] {
            assert_eq!(body_for(&mut back.server.world, c), Ok(washed(&master)), "{name}: {c:?} after a reopen");
        }
    }
}

/// Given the lineage and origin of a shipped Plan, so its row equals that Plan's: it still answers "not
/// kept", before and after a reopen (taking no paper is step F3's). The other ordering, the recorded
/// exception: the same anchor already finished in an older save is bound to the shipped award by the
/// migration.
#[test]
fn a_legacy_anchor_with_no_cells_completes_with_its_row_and_count_and_no_plan() {
    let _g = WorldsRootGuard::new("keep-legacy-anchor");
    let mut empty = hut();
    empty.cells.clear();
    let finish = |name: &str| {
        let mut h = fresh(name);
        let at = (6, Y, 6);
        h.set_block(at.0, at.1, at.2, block::STONE);
        h.server.world.construction_anchors.insert(at, anchor_data(empty.clone(), at));
        let cell = plan::complete_build(&mut h.server.world, at).and_then(|d| d.plaque).expect("a plaque");
        (h, cell)
    };
    let (mut h, cell) = finish("now");
    let row = bincode::serialize(&h.server.world.architect_plaques[&cell]).unwrap();
    assert_eq!(row, bincode::serialize(&ArchitectPlaqueData::from_plan(&hut())).unwrap(), "its row");
    let key = crate::plan_builds::build_key(&empty);
    assert_eq!(h.server.world.plan_builds.counts(&key).built, 1, "and its count");
    assert_eq!(body_for(&mut h.server.world, cell), Err(CopyRefusal::NotKept), "and no Plan");
    super::plan_copy::takes_nothing(&mut h.server.world, cell, CopyRefusal::NotKept, "no paper taken");
    h.server.try_save().unwrap();
    let mut back = reopen("now");
    assert_eq!(body_for(&mut back.server.world, cell), Err(CopyRefusal::NotKept), "after a reopen");
    assert_eq!(back.server.world.plan_builds.counts(&key).built, 1);

    // Finished before S6a: the older save is migrated, and the row is bound to the shipped award.
    let (h, cell) = finish("before");
    h.server.try_save().unwrap();
    as_footer_76("before");
    let mut old = reopen("before");
    assert_eq!(body_for(&mut old.server.world, cell), Ok(award_shipped(&hut())), "the recorded exception");
    assert_eq!(super::plan_copy::copy_taken(&mut old.server.world, cell, "the exception copies"), award_shipped(&hut()));
}

/// That zero-cell anchor completed over a plaque that had a binding: "not kept", the old body gone (nothing
/// else binds it), before and after a reopen. (No paper taken is step F3's.)
#[test]
fn an_unkeepable_build_finished_over_a_bound_plaque_leaves_no_plan_there() {
    let _g = WorldsRootGuard::new("keep-unkeepable-over");
    let mut h = fresh("w");
    let first = design("Bound First", 3);
    let at = (6, Y, 6);
    let cell = build(&mut h, &first, at);
    let mut empty = design("Empty Later", 3);
    empty.cells.clear();
    h.server.world.construction_anchors.insert(at, anchor_data(empty, at));
    let again = plan::complete_build(&mut h.server.world, at).and_then(|d| d.plaque).expect("a plaque");
    assert_eq!(again, cell, "installed over the bound plaque");
    let w = &mut h.server.world;
    assert_eq!(w.plan_keep.binding(cell), None);
    assert!(w.plan_keep.stored(&marker(&washed(&first))).is_none(), "the old body is gone");
    assert_eq!(body_for(w, cell), Err(CopyRefusal::NotKept));
    super::plan_copy::takes_nothing(w, cell, CopyRefusal::NotKept, "no paper taken");
    h.server.try_save().unwrap();
    let mut back = reopen("w");
    super::plan_copy::takes_nothing(&mut back.server.world, cell, CopyRefusal::NotKept, "after a reopen");
}

/// An ordinary keeping world: walk away (the column is evicted) and back (generated again), and reopen;
/// the binding is retired as the block arrives and set again by the installer, and the copy is the same
/// award.
#[test]
fn a_saved_village_plaque_keeps_its_plan_when_its_pristine_column_is_generated_again() {
    let _g = WorldsRootGuard::new("keep-village-pristine");
    let mut h = fresh("w");
    let (bg, village) = super::plan_keep::generate_village(&mut h.server.world);
    let cell = village[0];
    let award = h.server.world.plan_keep.binding(cell).expect("bound");
    let (cx, cz) = (cell.0.div_euclid(16), cell.2.div_euclid(16));
    let w = &mut h.server.world;
    assert!(!w.evict_column(cx, cz), "walked away: a pristine column is dropped, not kept");
    assert!(!w.is_column_present_at(cell.0, cell.2));
    assert_eq!(w.plan_keep.binding(cell), Some(award), "an unloaded column keeps its binding");
    w.generate_column(cx, cz, &bg);
    assert_eq!(w.plan_keep.binding(cell), Some(award), "walked back: installed again");
    let copy = body_for(w, cell).expect("copies");
    h.server.try_save().unwrap();
    let mut back = reopen("w");
    let w = &mut back.server.world;
    assert_eq!(w.plan_keep.binding(cell), Some(award), "the saved binding");
    regenerate(w, cell, &bg);
    assert_eq!(w.plan_keep.binding(cell), Some(award), "generated again after the reopen");
    assert_eq!(body_for(w, cell), Ok(copy), "the same award");
}

/// The binding, the generated flag (what the window's origin line reads) and the copy, each asserted.
#[test]
fn a_bound_village_plaque_keeps_its_generated_flag_and_its_award_after_an_edited_column_is_reloaded() {
    let _g = WorldsRootGuard::new("keep-village-edited");
    let mut h = fresh("w");
    let (_, village) = super::plan_keep::generate_village(&mut h.server.world);
    let cell = village[0];
    h.server.world.place_player_block(cell.0 + 1, cell.1 + 3, cell.2, block::STONE);
    let binding = h.server.world.plan_keep.binding(cell).expect("bound");
    assert!(binding.generated);
    let award = body_for(&mut h.server.world, cell).expect("copies");
    h.server.try_save().unwrap();
    let mut back = reopen("w");
    let w = &mut back.server.world;
    assert!(w.is_column_present_at(cell.0, cell.2), "the edited column was saved");
    assert_eq!(w.plan_keep.binding(cell), Some(binding), "the binding, generated");
    assert!(w.procgen_plaque_sources.contains(&cell), "the flag the window's origin line reads");
    assert_eq!(body_for(w, cell), Ok(award), "the award");
}

/// The recorded pre-S6a case: a row left at a cell whose plaque was broken, and a Mason's Mark hand-placed
/// there before S6a. The migration binds it; breaking the Mark retires it.
#[test]
fn an_old_stale_row_under_a_hand_placed_mark_is_bound_by_the_migration_and_retired_when_the_mark_is_broken() {
    let _g = WorldsRootGuard::new("keep-stale-mark");
    let mut h = fresh("w");
    let cell = (6, Y + 1, 6);
    old_row(&mut h.server.world, cell, ArchitectPlaqueData::from_plan(&hut()));
    h.server.try_save().unwrap();
    as_footer_76("w");
    let mut back = reopen("w");
    assert_eq!(body_for(&mut back.server.world, cell), Ok(award_shipped(&hut())), "bound by the migration");
    back.server.world.set_block(cell.0, cell.1, cell.2, block::AIR);
    let w = &back.server.world;
    assert_eq!(w.plan_keep.binding(cell), None, "retired when the Mark is broken");
    assert!(!w.architect_plaques.contains_key(&cell));
}

#[test]
fn a_forked_world_copies_from_its_own_keep() {
    let _g = WorldsRootGuard::new("keep-fork");
    let mut h = fresh("source");
    let a = design("Forked", 3);
    let cell = build(&mut h, &a, (6, Y, 6));
    h.server.try_save().unwrap();
    let fork = save::fork_world("source", "Source").expect("forked");
    let mut f = reopen(&fork);
    assert_eq!(body_for(&mut f.server.world, cell), Ok(washed(&a)), "the fork copies");
    // Its keep is its own: spoiling it leaves the source's alone.
    f.server.world.plan_keep.store_raw(marker(&washed(&a)), vec![0].into_boxed_slice());
    assert_eq!(body_for(&mut f.server.world, cell), Err(CopyRefusal::NotKept));
    f.server.try_save().unwrap();
    assert_eq!(body_for(&mut reopen("source").server.world, cell), Ok(washed(&a)), "the source still copies");
}

#[test]
fn a_long_lineage_body_just_inside_one_mib_is_built_saved_reopened_cold_and_copied_again() {
    let _g = WorldsRootGuard::new("keep-long-lineage");
    let mut p = design("Long Lineage", 2);
    let own = p.derivation_chain[0].clone();
    let ancestor = |k: u32| link("", { let mut x = [9; 32]; x[..4].copy_from_slice(&k.to_le_bytes()); x });
    let max = crate::plan_wash::MAX_KEEPABLE_BYTES;
    p.derivation_chain = (0..16_000u32).map(ancestor).chain([own]).collect();
    while crate::plan_wash::encoded_len(&washed(&p)) > max {
        let over = crate::plan_wash::encoded_len(&washed(&p)) - max;
        let drop = (over / 80).max(1) as usize;
        p.derivation_chain.drain(..drop);
    }
    let len = crate::plan_wash::encoded_len(&washed(&p));
    assert!(len <= max && len > max - 200, "just inside 1 MiB: {len}");
    let mut h = fresh("w");
    let cell = build(&mut h, &p, (6, Y, 6));
    assert_eq!(body_for(&mut h.server.world, cell), Ok(washed(&p)));
    h.server.try_save().unwrap();
    drop(h);
    let mut back = reopen("w");
    assert_eq!(body_for(&mut back.server.world, cell), Ok(washed(&p)), "copied after a cold reopen");
    assert_eq!(body_for(&mut back.server.world, cell), Ok(washed(&p)), "and again");
    // Through the purchase and the Plan store, as a seat takes it (review of S6a, finding 11 row 5): the
    // whole long lineage reaches the seat's bag and the store, twice.
    for what in ["a copy taken after the cold reopen", "and a second"] {
        let copy = super::plan_copy::copy_taken(&mut back.server.world, cell, what);
        // S11b, S11-03: the copy's links are rebuilt from design hashes; the lineage keeps its length.
        let handed = crate::plan_copy::handed_unmarked(&washed(&p));
        assert_eq!(handed.derivation_chain.len(), washed(&p).derivation_chain.len());
        assert_eq!(copy, handed, "{what}: the whole lineage");
        assert_eq!(crate::plan_store::resolve(marker(&handed)).as_ref(), Some(&handed), "{what}: stored");
    }
}

/// The save leg of the flagged dedicated server (its bind leg is
/// `a_dedicated_server_started_with_the_flag_keeps_its_world`): `--no-lend` on a dedicated server, which has
/// one world, binds and saves an award.
#[test]
fn a_dedicated_server_started_with_the_flag_binds_and_saves_an_award() {
    let _flag = crate::hosted_server::NoLendForTest::on();
    let _g = WorldsRootGuard::new("keep-dedicated-flag");
    let mut hs = super::push_joiner::start_dedicated("keep-dedicated-flag");
    assert_eq!(hs.server.world.plan_keep.role(), KeepRole::Keeps);
    let plan = design("Flagged Saved", 1);
    let at = (6, Y, 6);
    hs.server.world.set_block(at.0, at.1, at.2, block::STONE);
    hs.server.world.construction_anchors.insert(at, anchor_data(plan.clone(), at));
    for _ in 0..100 {
        hs.tick();
    }
    let cell = plaque_of(&hs.server.world, &plan, at).expect("finished");
    hs.server.try_save().unwrap();
    let name = hs.server.world_name.clone();
    let s = saved(&name).plan_keep.expect("the field");
    assert_eq!(s.plaques.iter().map(|p| p.marker).collect::<Vec<_>>(), vec![marker(&washed(&plan))], "the award is saved");
    assert_eq!(body_for(&mut reopen(&name).server.world, cell), Ok(washed(&plan)), "and copies after a reopen");
}

/// The writer's own cut seam (`save::LEGACY_CUT_AFTER_CHUNKS`): a saved plaque is broken and the next save
/// stops after its chunk is written, before `world.dat`. In one run the sweep drops the row and binding
/// once the column loads and a Mason's Mark placed afterwards has no Plan; in another the Mark is placed
/// before any sweep has run, and at once it has no row and no binding and the unshared body is gone.
#[test]
fn a_save_cut_after_the_chunks_and_before_world_dat_leaves_no_binding_under_a_broken_plaque() {
    let _g = WorldsRootGuard::new("keep-cut-broken");
    for mark_first in [false, true] {
        let name = if mark_first { "mark" } else { "sweep" };
        let mut h = fresh(name);
        let a = design("Cut", 3);
        let cell = build(&mut h, &a, (6, Y, 6));
        h.server.try_save().unwrap();
        h.server.world.place_player_block(cell.0, cell.1, cell.2, block::AIR);
        save::LEGACY_CUT_AFTER_CHUNKS.with(|c| c.set(Some(1)));
        let cut = h.server.try_save();
        save::LEGACY_CUT_AFTER_CHUNKS.with(|c| c.set(None));
        assert!(cut.is_err(), "the save was cut");
        let mut back = reopen(name);
        let w = &mut back.server.world;
        assert_eq!(w.get_block(cell.0, cell.1, cell.2), block::AIR, "{name}: the chunk shows the break");
        assert!(w.plan_keep.binding(cell).is_some(), "{name}: world.dat still holds the binding");
        if mark_first {
            w.place_player_block(cell.0, cell.1, cell.2, block::ARCHITECT_PLAQUE);
        } else {
            back.tick(8);
            assert_eq!(back.server.world.plan_keep.binding(cell), None, "the sweep dropped the binding");
            assert!(!back.server.world.architect_plaques.contains_key(&cell), "and the row");
            back.server.world.place_player_block(cell.0, cell.1, cell.2, block::ARCHITECT_PLAQUE);
        }
        let w = &mut back.server.world;
        assert_eq!(w.plan_keep.binding(cell), None, "{name}: the Mark has no binding");
        assert!(!w.architect_plaques.contains_key(&cell), "{name}: and no row");
        assert!(w.plan_keep.stored(&marker(&washed(&a))).is_none(), "{name}: the unshared body is gone");
        assert_eq!(body_for(w, cell), Err(CopyRefusal::NotKept), "{name}: no copy");
    }
}

/// The mirror cut: the plaque block is in the chunk, `world.dat` still has the anchor. The build finishes
/// again and binds.
#[test]
fn a_save_cut_after_a_build_finishes_rebinds_when_the_build_finishes_again() {
    let _g = WorldsRootGuard::new("keep-cut-finished");
    let mut h = fresh("w");
    let a = design("Cut Twice", 3);
    let at = (6, Y, 6);
    for x in 0..3 {
        h.set_block(at.0 + x, at.1, at.2, block::STONE);
    }
    h.server.world.construction_anchors.insert(at, anchor_data(a.clone(), at));
    h.server.try_save().unwrap();
    for _ in 0..200 {
        if !h.server.world.construction_anchors.contains_key(&at) {
            break;
        }
        h.tick(4);
    }
    let cell = plaque_of(&h.server.world, &a, at).expect("finished");
    save::LEGACY_CUT_AFTER_CHUNKS.with(|c| c.set(Some(1)));
    let cut = h.server.try_save();
    save::LEGACY_CUT_AFTER_CHUNKS.with(|c| c.set(None));
    assert!(cut.is_err(), "the save was cut");
    let mut back = reopen("w");
    assert_eq!(back.server.world.get_block(cell.0, cell.1, cell.2), block::ARCHITECT_PLAQUE, "the chunk has the plaque");
    assert!(back.server.world.construction_anchors.contains_key(&at), "world.dat still has the anchor");
    for _ in 0..200 {
        if !back.server.world.construction_anchors.contains_key(&at) {
            break;
        }
        back.tick(4);
    }
    assert!(!back.server.world.construction_anchors.contains_key(&at), "it finishes again");
    let cell = plaque_of(&back.server.world, &a, at).expect("a plaque");
    assert_eq!(body_for(&mut back.server.world, cell), Ok(washed(&a)), "and binds");
}

/// A design of three cells of oak planks (so a chunk written after it shows it), its own self link in its
/// chain.
fn planks(name: &str) -> PlanData {
    let mut p = design(name, 3);
    for c in &mut p.cells {
        c.block_id = block::OAK_PLANKS;
    }
    p.derivation_chain[0].plan_hash = plan::content_hash(&p);
    p
}

/// The recorded limit of decision 4 (decision 13), pinned in both forms of each cut so a later fix changes
/// them on purpose. Nothing in a chunk says which installation its plaque block is.
///
/// The writer's cut (`save::LEGACY_CUT_AFTER_CHUNKS`: the chunks are written, `world.dat` is not): (a) a
/// Mason's Mark placed by hand over a broken plaque A since the last whole save, (b) build B finished over
/// plaque A since then. Reopened, the chunk shows the newer blocks and `world.dat` still binds A: the plaque
/// serves A's Plan until a build is finished there again.
///
/// The reverse cut (a dedicated save in which the plaque's chunk write fails while `world.dat` commits,
/// `GameServer::commit_world_files`): the old chunk still holds plaque A's block, and (a) the newer
/// `world.dat` describes a hand-placed Mark there, so plaque A has no binding and no row; or (b) it describes
/// finished build B there, whose row and binding stand and are kept by the sweep.
#[test]
fn a_save_cut_after_a_plaque_was_replaced_serves_the_older_plan_until_rebuilt() {
    let _g = WorldsRootGuard::new("keep-cut-replaced");
    let at = (6, Y, 6);
    let probe = (2, Y, 2);
    for built_over in [false, true] {
        let form = if built_over { "build B over A" } else { "a Mark over broken A" };
        let name = if built_over { "cut-b" } else { "cut-mark" };
        let (a, b) = (design("Older A", 3), planks(&format!("Newer B {name}")));
        // The writer's cut.
        let mut h = fresh(name);
        let cell = build(&mut h, &a, at);
        h.server.try_save().unwrap();
        if built_over {
            assert_eq!(build(&mut h, &b, at), cell, "{form}: B's plaque is at A's cell");
            assert_eq!(body_for(&mut h.server.world, cell), Ok(washed(&b)), "{form}: B is installed in memory");
        } else {
            h.server.world.place_player_block(cell.0, cell.1, cell.2, block::AIR);
            h.server.world.place_player_block(cell.0, cell.1, cell.2, block::ARCHITECT_PLAQUE);
            assert_eq!(body_for(&mut h.server.world, cell), Err(CopyRefusal::NotKept), "{form}: the Mark has no Plan");
        }
        h.server.world.set_block(probe.0, probe.1, probe.2, block::GLASS);
        save::LEGACY_CUT_AFTER_CHUNKS.with(|c| c.set(Some(1)));
        let cut = h.server.try_save();
        save::LEGACY_CUT_AFTER_CHUNKS.with(|c| c.set(None));
        assert!(cut.is_err(), "{form}: the save was cut");
        drop(h);
        let mut back = reopen(name);
        assert_eq!(back.server.world.get_block(probe.0, probe.1, probe.2), block::GLASS, "{form}: the chunk was written");
        if built_over {
            assert_eq!(back.server.world.get_block(at.0, at.1 + 1, at.2), block::OAK_PLANKS, "{form}: the chunk shows B");
        }
        assert_eq!(back.server.world.get_block(cell.0, cell.1, cell.2), block::ARCHITECT_PLAQUE);
        back.tick(8);
        assert_eq!(body_for(&mut back.server.world, cell), Ok(washed(&a)), "{form}: the older Plan, after the sweep");
        let rebuilt = planks(&format!("Rebuilt {name}"));
        assert_eq!(build(&mut back, &rebuilt, at), cell);
        assert_eq!(body_for(&mut back.server.world, cell), Ok(washed(&rebuilt)), "{form}: until a build finishes there");

        // The reverse cut, on a dedicated server's save.
        let name = if built_over { "rev-b" } else { "rev-mark" };
        let mut h = fresh(name);
        let cell = build(&mut h, &a, at);
        h.server.world.set_block(40, Y, 5, block::STONE); // a second chunk, which saves
        h.server.try_save().unwrap();
        if built_over {
            assert_eq!(build(&mut h, &b, at), cell);
        } else {
            h.server.world.place_player_block(cell.0, cell.1, cell.2, block::AIR);
            h.server.world.place_player_block(cell.0, cell.1, cell.2, block::ARCHITECT_PLAQUE);
        }
        h.server.world.set_block(40, Y + 1, 5, block::GLASS);
        let (cx, cy, cz) = (cell.0.div_euclid(16), cell.1.div_euclid(16), cell.2.div_euclid(16));
        h.server.world.set_block(cx * 16, cy * 16, cz * 16, block::GLASS);
        let blocked = world_dir(name).join("chunks").join(format!("{cx}_{cy}_{cz}.chunk.tmp"));
        std::fs::create_dir_all(&blocked).unwrap();
        let err = h.server.try_save().expect_err("the plaque's chunk write fails");
        assert!(err.contains(".chunk.tmp"), "{form}: failed chunk: {err}");
        std::fs::remove_dir_all(&blocked).unwrap();
        let rolled_back = reopen(name);
        assert_ne!(rolled_back.server.world.get_block(40, Y + 1, 5), block::GLASS);
        drop(rolled_back);
        // Explicitly reconstruct the old server's partial commit to keep the
        // compatibility checks below, even though the writer now rolls back.
        let file = blocked.with_extension("");
        let old = std::fs::read(&file).unwrap();
        h.server.try_save().unwrap();
        std::fs::write(file, old).unwrap();
        drop(h);
        let mut back = reopen(name);
        assert_eq!(back.server.world.get_block(40, Y + 1, 5), block::GLASS, "{form}: the other chunk saved");
        if built_over {
            assert_eq!(back.server.world.get_block(at.0, at.1 + 1, at.2), block::STONE, "{form}: the old chunk has A");
        }
        assert_eq!(back.server.world.get_block(cell.0, cell.1, cell.2), block::ARCHITECT_PLAQUE, "{form}: plaque A's block");
        back.tick(8);
        let w = &mut back.server.world;
        if built_over {
            assert_eq!(w.architect_plaques[&cell].chain, b.derivation_chain, "{form}: B's row stands");
            assert_eq!(body_for(w, cell), Ok(washed(&b)), "{form}: B's binding stands, kept by the sweep");
        } else {
            assert_eq!(w.plan_keep.binding(cell), None, "{form}: plaque A has no binding");
            assert!(!w.architect_plaques.contains_key(&cell), "{form}: and no row");
            assert_eq!(body_for(w, cell), Err(CopyRefusal::NotKept), "{form}: and no copy");
        }
    }
}

// ── Two-world hosts (the keep asleep) ───────────────────────────────

/// A world opened asleep, as a two-world host's owning server opens it (`HostedServer::start_inner` fixes
/// the role before the load): a plaque bound before the session keeps its binding and its row through a
/// visit to its pristine village column, through its own break, and through a save, byte for byte; a build
/// finished there gets its row and no binding, and a one-cell build's lineage row survives a reopen;
/// admission refuses nothing. Then the same on a real two-world host's owning server
/// (`HostedServer::start`: a local seat and its own world, `HostWorld::Owned`, as `--no-lend` starts one)
/// restoring a saved world: the joiner's break arrives through the wire and the host's own edits through
/// the real loopback (the host's `ClientInput` on its local seat). The host client's own world is the GPU
/// twin's (`game_harness_a_two_world_hosts_keep_sleeps`); the window's asleep line is step F3's.
#[test]
fn a_two_world_hosts_keep_sleeps() {
    let _g = WorldsRootGuard::new("keep-two-world");
    let mut h = fresh("w");
    let (bg, village) = super::plan_keep::generate_village(&mut h.server.world);
    let vcell = village[0];
    let vbinding = h.server.world.plan_keep.binding(vcell).expect("bound before the session");
    let mine = design("Before", 3);
    let mcell = build(&mut h, &mine, (6, Y, 6));
    h.server.try_save().unwrap();
    let before = field_bytes("w");

    let _share = ShareForTest::set(0);
    let mut asleep = open_as("w", KeepRole::Asleep);
    let w = &mut asleep.server.world;
    assert_eq!(plan_keep::would_fit(w, &asleep.server.ecs, &design("Any", 2)), Ok(()), "admission is not asked");
    // The pristine village column is visited.
    regenerate(w, vcell, &bg);
    assert!(w.architect_plaques.contains_key(&vcell), "the village row");
    // The player's plaque is broken.
    w.place_player_block(mcell.0, mcell.1, mcell.2, block::AIR);
    assert!(w.architect_plaques.contains_key(&mcell), "its row, as before S6a");
    assert_eq!(body_for(w, mcell), Err(CopyRefusal::Asleep));
    // A one-cell build finished asleep.
    let one = design("One Cell", 1);
    let ocell = build(&mut asleep, &one, (30, Y, 6));
    assert!(asleep.server.world.architect_plaques.contains_key(&ocell), "a row");
    assert_eq!(asleep.server.world.plan_keep.binding(ocell), None, "and no binding");
    asleep.server.try_save().unwrap();
    assert_eq!(field_bytes("w"), before, "the keep is saved back byte for byte");
    drop(asleep);

    let again = open_as("w", KeepRole::Asleep);
    assert!(again.server.world.architect_plaques.contains_key(&ocell), "the one-cell build's row after a reopen");
    assert!(again.server.world.architect_plaques.contains_key(&mcell), "the broken plaque's row too");
    let s = saved("w").plan_keep.unwrap();
    assert!(s.plaques.iter().any(|p| (p.x, p.y, p.z) == vcell && p.marker == vbinding.marker), "the village binding");
    assert!(s.plaques.iter().any(|p| (p.x, p.y, p.z) == mcell), "and the broken plaque's");
    drop(again);
    owning_server_leg();
}

/// `a_two_world_hosts_keep_sleeps` on a real owning server of a two-world host, over a world saved awake.
fn owning_server_leg() {
    use super::joiner_authority::{join_guest, send_edits, send_host_edits};
    use crate::hosted_server::{HostedServer, RemoteTransport};
    let mut h = fresh("host");
    let (bg, village) = super::plan_keep::generate_village(&mut h.server.world);
    let vcell = village[0];
    let vbinding = h.server.world.plan_keep.binding(vcell).expect("bound before the session");
    let mine = design("Before The Host", 3);
    let mcell = build(&mut h, &mine, (6, Y, 6));
    h.server.try_save().unwrap();
    drop(h);
    let before = field_bytes("host");

    let mut hs = HostedServer::start(1, "host".into(), 42, 0, RemoteTransport::WebSocket { port: 0 }).expect("starts");
    assert!(hs.mirrors_host_plots(), "a two-world host's owning server");
    let w = &hs.server.world;
    assert_eq!(w.plan_keep.role(), KeepRole::Asleep, "fixed before its restore");
    assert_eq!(w.get_block(mcell.0, mcell.1, mcell.2), block::ARCHITECT_PLAQUE, "the saved plaque is loaded");
    assert_eq!(w.plan_keep.binding(mcell), None, "asleep: the maps stay empty, the field is carried");
    super::plan_copy::takes_nothing(&mut hs.server.world, mcell, CopyRefusal::Asleep, "no copy is taken");

    // A joiner breaks the player's plaque, through the wire.
    let (client, slot) = join_guest(&mut hs, "Visitor");
    hs.server.players[slot].player.pos = glam::Vec3::new(mcell.0 as f32 + 2.5, mcell.1 as f32, mcell.2 as f32 + 0.5);
    send_edits(&hs, &client, slot, 1, &[(mcell, block::AIR)]);
    for _ in 0..4 {
        hs.tick();
    }
    assert_eq!(hs.server.world.get_block(mcell.0, mcell.1, mcell.2), block::AIR, "the joiner's break landed");
    assert!(hs.server.world.architect_plaques.contains_key(&mcell), "its row stays, as before S6a");

    // The pristine village column is visited.
    regenerate(&mut hs.server.world, vcell, &bg);
    assert!(hs.server.world.architect_plaques.contains_key(&vcell), "the village row");
    assert_eq!(hs.server.world.plan_keep.binding(vcell), None, "and no binding: the installer binds nothing asleep");

    // A one-cell build finished there, beside the host's own seat, then the host's own stamp and plaque
    // over that cell through the real loopback, one edit at a time.
    use super::joiner_authority::cell_beside;
    let one = design("One Cell Host", 1);
    let at = cell_beside(&hs, 0, 2, -1, 0);
    hs.server.world.set_block(at.0, at.1, at.2, block::STONE);
    hs.server.world.construction_anchors.insert(at, anchor_data(one.clone(), at));
    let ocell = plan::complete_build(&mut hs.server.world, at).and_then(|d| d.plaque).expect("a plaque");
    assert_eq!(ocell, (at.0, at.1 + 1, at.2), "the stamp's cell");
    assert_eq!(hs.server.world.plan_keep.binding(ocell), None, "a row and no binding");
    for (tick, b) in [(2, block::STONE), (3, block::ARCHITECT_PLAQUE)] {
        send_host_edits(&hs, tick, &[(ocell, b)]);
        for _ in 0..4 {
            hs.tick();
        }
        let w = &hs.server.world;
        assert_eq!(w.get_block(ocell.0, ocell.1, ocell.2), b, "the host's edit landed: {b}");
        assert_eq!(w.architect_plaques.get(&ocell).map(|r| &r.chain), Some(&one.derivation_chain), "the lineage row stands: {b}");
        assert_eq!(w.plan_keep.binding(ocell), None, "and no binding: {b}");
    }
    hs.server.try_save().unwrap();
    assert_eq!(field_bytes("host"), before, "the keep is saved back byte for byte");

    // Neither admission site refuses anything there.
    let _share = ShareForTest::set(0);
    let server = std::mem::replace(&mut hs.server, GameServer::new(0, "unused".into(), 42));
    drop(hs);
    let mut th = TestHost::adopt(server);
    assert_eq!(try_auto(&mut th, &wall("Host Auto"), site(2)), Ok(site(2)), "auto-build");
    assert!(try_confirm(&mut th, &wall("Host Confirm"), site(3)).is_ok(), "Confirm");
    drop(th);

    let back = open_as("host", KeepRole::Asleep);
    let w = &back.server.world;
    assert!(w.architect_plaques.contains_key(&ocell), "the one-cell build's row after a reopen");
    let s = saved("host").plan_keep.unwrap();
    assert!(s.plaques.iter().any(|p| (p.x, p.y, p.z) == vcell && p.marker == vbinding.marker), "the village binding");
    assert!(s.plaques.iter().any(|p| (p.x, p.y, p.z) == mcell), "and the broken plaque's");
}

/// A plaque broken under the flag: on the next load without it the sweep drops the binding when the column
/// loads. The recorded case of a Mark put in its place under the flag is pinned as giving the older Plan.
#[test]
fn after_a_two_world_session_the_next_ordinary_session_retires_what_went() {
    let _g = WorldsRootGuard::new("keep-after-two-world");
    for mark in [false, true] {
        let name = if mark { "mark" } else { "broken" };
        let mut h = fresh(name);
        let a = design("Went", 3);
        let cell = build(&mut h, &a, (6, Y, 6));
        h.server.try_save().unwrap();
        let mut asleep = open_as(name, KeepRole::Asleep);
        asleep.server.world.place_player_block(cell.0, cell.1, cell.2, block::AIR);
        if mark {
            asleep.server.world.place_player_block(cell.0, cell.1, cell.2, block::ARCHITECT_PLAQUE);
        }
        asleep.server.try_save().unwrap();
        let mut back = reopen(name);
        assert!(back.server.world.plan_keep.binding(cell).is_some(), "{name}: loaded with its binding");
        back.tick(8);
        if mark {
            assert_eq!(body_for(&mut back.server.world, cell), Ok(washed(&a)), "the recorded case: the older Plan");
        } else {
            assert_eq!(back.server.world.plan_keep.binding(cell), None, "the sweep retired it");
            assert!(!back.server.world.architect_plaques.contains_key(&cell));
        }
    }
}

#[test]
fn a_pristine_village_first_generated_asleep_is_bound_when_it_is_generated_again_awake() {
    let _g = WorldsRootGuard::new("keep-village-asleep");
    let mut h = fresh("w");
    h.server.world.plan_keep.set_role(KeepRole::Asleep);
    let (bg, village) = super::plan_keep::generate_village(&mut h.server.world);
    assert_eq!(h.server.world.plan_keep.bindings().count(), 0, "generated asleep: rows and no binding");
    h.server.try_save().unwrap();
    let mut back = reopen("w");
    let w = &mut back.server.world;
    for &c in &village {
        regenerate(w, c, &bg);
    }
    for &c in &village {
        assert_eq!(w.plan_keep.binding(c).map(|b| b.generated), Some(true), "{c:?}: bound by its installer");
        assert!(body_for(w, c).is_ok(), "{c:?} copies");
    }
}

// ── The checkpoint ──────────────────────────────────────────────────

/// The `save_fields!` row binds field 65 (`every_field_of_the_save_is_bound`). Here: a restore succeeds with
/// the checkpoint's own records and `world.dat`, and the player-built plaque resolves to the award taken
/// before the checkpoint; with a newer `world.dat` holding another keep the restore is refused and changes
/// nothing.
#[test]
fn a_checkpoint_binds_the_keep() {
    let _g = WorldsRootGuard::new("keep-checkpoint");
    let mut h = super::authority_checkpoint::fixture("keep-ckpt", 0);
    h.server.simulates_block_machines = true;
    let a = design("Checkpointed", 3);
    let cell = build(&mut h, &a, (6, Y, 6));
    let bytes = super::authority_checkpoint::persist_and_checkpoint(&mut h);
    let mut restored = super::authority_checkpoint::restore(&h, &bytes).expect("the checkpoint restores");
    assert_eq!(body_for(&mut restored.world, cell), Ok(washed(&a)), "the award taken before the checkpoint");
    drop(restored);
    let b = design("Afterwards", 2);
    build(&mut h, &b, (20, Y, 6));
    h.server.persist_authority().expect("a newer world.dat");
    let newer = std::fs::read(world_dir(&h.server.world_name).join("world.dat")).unwrap();
    assert!(super::authority_checkpoint::restore(&h, &bytes).is_err(), "a newer world.dat with another keep is refused");
    assert_eq!(std::fs::read(world_dir(&h.server.world_name).join("world.dat")).unwrap(), newer, "and nothing changed");
}

// ── The whole file ──────────────────────────────────────────────────

/// At a full keep the deflated payloads, the quantity admission counts, come to at most the share; the
/// encoded field's overhead is apart from it: one byte for `Some`, the two collection lengths, 32 bytes and
/// a length for each body, and each plaque row (three coordinates, a marker and a flag).
#[test]
fn the_keeps_payloads_cannot_pass_the_share_in_a_keeping_session() {
    let _g = WorldsRootGuard::new("keep-payloads");
    let walls: Vec<PlanData> = (0..4).map(|i| wall(&format!("Payload {i}"))).collect();
    let share: u64 = walls.iter().map(cost).sum::<u64>() + 10;
    let _share = ShareForTest::set(share);
    let mut h = fresh("w");
    let mut started = 0;
    for i in 0..8 {
        if try_auto(&mut h, &wall(&format!("Payload {i}")), site(i)) .is_ok() {
            started += 1;
        }
    }
    assert_eq!(started, 4, "the share admits four");
    for _ in 0..5000 {
        if h.server.world.construction_anchors.is_empty() {
            break;
        }
        h.tick(4);
    }
    assert!(h.server.world.construction_anchors.is_empty(), "every admitted build finished");
    let keep = crate::plan_keep_save::capture(&h.server.world).unwrap();
    // The four admitted builds each bound their wall (review of S6a, finding 11: four starts that bound
    // nothing would also pass the payload bound below).
    let bound = (0..8)
        .map(|i| marker(&washed(&wall(&format!("Payload {i}")))))
        .filter(|m| keep.plaques.iter().any(|p| p.marker == *m) && keep.bodies.iter().any(|b| b.marker == *m))
        .count();
    assert_eq!(bound, 4, "the four admitted walls are kept and bound");
    let payloads: u64 = keep.bodies.iter().map(|b| b.body.len() as u64).sum();
    assert!(payloads <= share, "{payloads} payload bytes within a share of {share}");
    assert!(payloads >= walls.iter().map(cost).sum::<u64>(), "and the walls' own bytes are among them");
    let overhead = 1 + 8 + keep.bodies.len() as u64 * (32 + 8) + 8 + keep.plaques.len() as u64 * (3 * 4 + 32 + 1);
    let field = bincode::serialized_size(&Some(keep.clone())).unwrap();
    assert_eq!(field, payloads + overhead, "the field is its payloads and its stated overhead");
}

/// Every `WorldSave` capture writes the keep: each `places: crate::places_save::capture(..)` line in the
/// writers is followed at once by its `plan_keep: crate::plan_keep_save::capture(..)` line. Since the S8a fix
/// round `save.rs` has one builder (`try_build_world_save`) for the folder save, the autosave and the web
/// save, which the web save and reload in `gas_works_save` drives natively; the server has its own.
#[test]
fn every_capture_builder_writes_the_keep() {
    for (file, src, want) in [("save.rs", include_str!("../save.rs"), 1), ("server.rs", include_str!("../server.rs"), 1)] {
        let lines: Vec<&str> = src.lines().collect();
        let sites: Vec<usize> = (0..lines.len()).filter(|&i| lines[i].trim_start().starts_with("places: crate::places_save::capture(")).collect();
        assert_eq!(sites.len(), want, "{file}: the capture builders");
        for i in sites {
            assert!(
                lines.get(i + 1).is_some_and(|l| l.trim_start().starts_with("plan_keep: crate::plan_keep_save::capture(")),
                "{file}:{}: a capture builder that does not write the keep",
                i + 2
            );
        }
    }
}

/// Review of S6a, finding 7 — duplicate saved plaque cells, `(cell, A, generated)` then `(cell, B, player)`:
/// the later row wins before any body counts as named, so only B is bound there, the generated flag follows
/// B's row (none), and A's body, which nothing else names, is orphaned and dropped: an immediate save holds
/// no byte of it.
#[test]
fn a_repeated_saved_plaque_cell_keeps_its_later_row_and_drops_the_losers_body() {
    let _g = WorldsRootGuard::new("keep-dup-cell");
    let (a, b) = (design("Loser A", 3), design("Winner B", 2));
    let mut h = fresh("dup");
    let cell = build(&mut h, &b, (6, Y, 6));
    h.server.try_save().unwrap();
    drop(h);
    let (ma, mb) = (marker(&washed(&a)), marker(&washed(&b)));
    let mut s = saved("dup");
    let keep = s.plan_keep.as_mut().unwrap();
    keep.bodies.push(SavedKeptPlan { marker: ma, body: blob(&washed(&a)) });
    keep.bodies.sort_by_key(|k| k.marker);
    let row = |marker, generated| SavedPlaquePlan { x: cell.0, y: cell.1, z: cell.2, marker, generated };
    let at = keep.plaques.iter().position(|p| (p.x, p.y, p.z) == cell).expect("B's row");
    keep.plaques.splice(at..=at, [row(ma, true), row(mb, false)]);
    write_saved("dup", &s);
    let mut back = reopen("dup");
    let w = &mut back.server.world;
    assert_eq!(w.plan_keep.binding(cell), Some(PlaquePlan { marker: mb, generated: false }), "the later row wins");
    assert!(!w.procgen_plaque_sources.contains(&cell), "the generated flag follows the winning row");
    assert!(w.plan_keep.stored(&ma).is_none(), "the loser's body is orphaned and dropped");
    assert_eq!(body_for(w, cell), Ok(washed(&b)));
    back.server.try_save().unwrap();
    let out = saved("dup").plan_keep.unwrap();
    assert!(out.bodies.iter().all(|k| k.marker != ma), "an immediate save holds none of A");
    assert!(out.bodies.iter().any(|k| k.marker == mb));
}

/// Review of S6a, finding 2 — the browser's asynchronous open (wasm only: no native test can run it) takes
/// the world's rules through the helper the native entry uses, so a pace-two world keeps pace two there
/// (`World::apply_meta_rules` copies the pace). Each of its two branches, the saved world and the fresh
/// world, calls `apply_world_rules(&meta)` before it applies the seed, and copies no rule field by hand.
#[test]
fn the_browser_open_takes_the_world_rules_the_native_entry_takes() {
    let src = include_str!("../game_loop.rs");
    for marker in ["Ok((mut meta, save_data, images)) => {", "// No prior save — fresh world."] {
        assert_eq!(src.matches(marker).count(), 1, "{marker}: one branch");
        let branch = &src[src.find(marker).unwrap()..];
        let head = &branch[..branch.find("self.apply_world_seed(").expect("the branch applies the seed")];
        assert!(head.contains("self.apply_world_rules(&meta);"), "{marker}: the shared helper");
        for by_hand in ["self.world.pace", "self.world.is_workshop =", "self.world.keep_inventory =", "self.explosives_enabled ="] {
            assert!(!head.contains(by_hand), "{marker}: {by_hand} copied by hand");
        }
    }
    let mut w = World::new();
    w.apply_meta_rules(&crate::save::WorldMeta { pace: 2, ..crate::save::WorldMeta::new("paced") });
    assert_eq!(w.pace, 2, "the helper's world half keeps the pace");
}
