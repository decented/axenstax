//! Tier 3 S11 (T1, T2) — the version-aware Plan and plaque encodings. Every "old" byte stream here is built
//! by hand from the pre-S11 layout, never by this build's encoder.

use crate::builder::BuilderCredit;
use crate::plan::{
    ArchitectPlaqueData, CapturedCell, DerivationLink, DevelopState, PlanData, PlanKind, PlanLicense,
    MARKED_PLAN_VERSION,
};
use crate::plan_mark::MarkKey;

fn string(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&(s.len() as u64).to_le_bytes());
    out.extend_from_slice(s.as_bytes());
}

/// The pre-S11 bincode of [`old_plan`], byte by byte: version 1, the name, an empty author, CC-BY-SA (variant
/// 2), one chain link, not a Master, 2 x 1 x 1, two cells, "survival", Latent { 7 }, Building.
fn old_plan_bytes() -> Vec<u8> {
    let mut b = vec![1u8];
    string(&mut b, "Hut");
    string(&mut b, "");
    b.extend_from_slice(&2u32.to_le_bytes());
    b.extend_from_slice(&1u64.to_le_bytes());
    string(&mut b, "");
    string(&mut b, "Hut");
    b.extend_from_slice(&2u32.to_le_bytes());
    b.extend_from_slice(&9u64.to_le_bytes());
    b.extend_from_slice(&[0xAB; 32]);
    b.push(0);
    b.extend_from_slice(&[2, 1, 1]);
    b.extend_from_slice(&2u64.to_le_bytes());
    b.extend_from_slice(&[0, 0, 0, 1, 0, 1, 0, 0, 4, 0]);
    string(&mut b, "survival");
    b.extend_from_slice(&1u32.to_le_bytes());
    b.extend_from_slice(&7u16.to_le_bytes());
    b.extend_from_slice(&0u32.to_le_bytes());
    b
}

fn old_plan() -> PlanData {
    PlanData {
        version: 1,
        name: "Hut".into(),
        author_npub: String::new(),
        license: PlanLicense::Ccbysa,
        derivation_chain: vec![DerivationLink {
            author_npub: String::new(),
            plan_name: "Hut".into(),
            license: PlanLicense::Ccbysa,
            captured_at: 9,
            plan_hash: [0xAB; 32],
        }],
        is_master: false,
        width: 2,
        depth: 1,
        height: 1,
        cells: vec![
            CapturedCell { rx: 0, ry: 0, rz: 0, block_id: 1, meta: 0 },
            CapturedCell { rx: 1, ry: 0, rz: 0, block_id: 4, meta: 0 },
        ],
        authored_in: "survival".into(),
        develop_state: DevelopState::Latent { exposure_ticks: 7 },
        kind: PlanKind::Building,
        mark: None,
        marker: None,
    }
}

/// The pre-S11 bincode of a plaque row with `chain` (one link), "creative" and the old `Option` tag 0 (no
/// credit).
fn old_plaque_bytes() -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&1u64.to_le_bytes());
    string(&mut b, "");
    string(&mut b, "Hut");
    b.extend_from_slice(&2u32.to_le_bytes());
    b.extend_from_slice(&9u64.to_le_bytes());
    b.extend_from_slice(&[0xAB; 32]);
    string(&mut b, "creative");
    b.push(0);
    b
}

fn old_plaque() -> ArchitectPlaqueData {
    ArchitectPlaqueData {
        chain: old_plan().derivation_chain,
        authored_in: "creative".into(),
        builder_credit: None,
        mark: None,
    }
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// T1 (the old-save half; H3a adds the file half): a Plan item and a plaque row written before S11 load with
/// no mark, and a world holding both, saved under the last footer before S11, reads back through the save
/// reader's byte-exact check with no mark anywhere.
#[test]
fn an_old_save_and_an_old_plan_file_load_with_no_mark() {
    // The bytes alone, as a bag, a chest, a grave, `plan_store` or a window sync would hold them.
    let plan: PlanData = bincode::deserialize(&old_plan_bytes()).expect("a pre-S11 Plan decodes");
    assert_eq!(plan, old_plan());
    assert_eq!(plan.mark, None);
    assert_eq!(bincode::serialize(&plan).unwrap(), old_plan_bytes(), "re-encodes byte for byte");
    let plaque: ArchitectPlaqueData = bincode::deserialize(&old_plaque_bytes()).expect("a pre-S11 plaque decodes");
    assert_eq!(plaque.mark, None);
    assert_eq!(bincode::serialize(&plaque).unwrap(), old_plaque_bytes(), "re-encodes byte for byte");
    // An old item inside an old slot: `SavedSlot::Plan` is variant 4.
    let mut slot = 4u32.to_le_bytes().to_vec();
    slot.extend_from_slice(&old_plan_bytes());
    let decoded: crate::save::SavedSlot = bincode::deserialize(&slot).expect("an old Plan slot decodes");
    assert!(matches!(decoded, crate::save::SavedSlot::Plan { ref data } if data.mark.is_none()));

    // A whole world under footer 78 (65 fields + layout revision 13, the last before S11): the Plan in the
    // player's bag and a plaque row, laid out exactly as the hand-built bytes above.
    let mut save = crate::save::minimal_world_save_for_tests(7);
    save.inventory = vec![crate::save::SavedSlot::Plan { data: old_plan() }];
    save.architect_plaques = vec![crate::save::SavedArchitectPlaque { x: 1, y: 2, z: 3, chain: old_plaque() }];
    let body = crate::save::body_before_plan_tables(&bincode::serialize(&save).unwrap());
    assert!(contains(&body, &old_plan_bytes()) && contains(&body, &old_plaque_bytes()), "the old layout");
    let mut file = body.clone();
    file.extend_from_slice(&crate::save_format::footer_bytes(78));
    let (back, _) = crate::save::read_world_save_reporting(&file).expect("a footer-78 world opens");
    match &back.inventory[..] {
        [crate::save::SavedSlot::Plan { data }] => assert_eq!((data.version, data.mark), (1, None)),
        _ => panic!("the bag holds the one Plan"),
    }
    assert_eq!(back.architect_plaques[0].chain.mark, None);

    // The file half (H3a): a `.axeplan` holding the pre-S11 Plan bytes, no mark and no ancestors, is read
    // and admitted as a version-1 Plan with no mark.
    let mut file = b"AXPL\x01".to_vec();
    file.extend_from_slice(&old_plan_bytes());
    file.push(0);
    file.extend_from_slice(&0u64.to_le_bytes());
    let incoming = crate::plan_file::decode(&file).expect("an old Plan file reads");
    assert_eq!((incoming.plan.version, incoming.plan.mark, incoming.mark), (1, None, None));
    assert_eq!(incoming.plan.cells, old_plan().cells);
    let admitted = crate::plan_file::admit(incoming).expect("and is admitted");
    assert_eq!((admitted.plan.version, admitted.plan.mark, admitted.mark), (1, None, None));
}

/// S11b, S11-10 (ruling R8) — a world saved by S11's first step (H1a, commit 11c12531: the mark key on a Plan and
/// a plaque row, before the two Plan tables) still opens: footer 79, the first 65 fields at layout revision
/// 14. The Plan and plaque codec has not changed since H1a, so its body is this build's cut before field 66;
/// the marked Plan in the bag and the marked plaque row come back with their keys.
#[test]
fn a_footer_79_save_from_s11_h1a_still_loads() {
    let key = MarkKey([0x79; 32]);
    let mut plan = old_plan();
    plan.set_mark(key);
    let mut plaque = old_plaque();
    plaque.mark = Some(key);
    let mut save = crate::save::minimal_world_save_for_tests(79);
    save.inventory = vec![crate::save::SavedSlot::Plan { data: plan.clone() }];
    save.architect_plaques = vec![crate::save::SavedArchitectPlaque { x: 1, y: 2, z: 3, chain: plaque }];
    let mut file = crate::save::body_before_plan_tables(&bincode::serialize(&save).unwrap());
    file.extend_from_slice(&crate::save_format::footer_bytes(79));
    let (back, damaged) = crate::save::read_world_save_reporting(&file).expect("a footer-79 world opens");
    assert!(!damaged, "no damage reported");
    match &back.inventory[..] {
        [crate::save::SavedSlot::Plan { data }] => assert_eq!(data, &plan, "the marked Plan, key and all"),
        _ => panic!("the bag holds the one Plan"),
    }
    assert_eq!(back.architect_plaques[0].chain.mark, Some(key), "the plaque row keeps its key");
    assert_eq!((back.plan_makers.is_none(), back.plan_marks.is_none(), back.gates.is_none()), (true, true, true));
    assert_eq!(crate::save_format::allowed_field_counts(79), &[65], "the table keeps footer 79's row");
}

/// A marked Plan carries the key as its last 33 bytes (`Some` tag, then the key) and round-trips; clearing
/// the mark keeps the version (and so the design hash) and leaves a `None` tag.
#[test]
fn a_marked_plan_carries_its_key_last_and_round_trips() {
    let mut p = old_plan();
    let before = crate::plan_wash::design_hash(&p);
    p.set_mark(MarkKey([0x5A; 32]));
    assert_eq!(p.version, MARKED_PLAN_VERSION);
    assert_ne!(crate::plan_wash::design_hash(&p), before, "the version is in the design hash");
    let bytes = bincode::serialize(&p).unwrap();
    let mut expected = old_plan_bytes();
    expected[0] = MARKED_PLAN_VERSION;
    expected.push(1);
    expected.extend_from_slice(&[0x5A; 32]);
    assert_eq!(bytes, expected);
    assert_eq!(bincode::deserialize::<PlanData>(&bytes).unwrap(), p);
    let marked_hash = crate::plan_wash::design_hash(&p);
    p.mark = None;
    assert_eq!(crate::plan_wash::design_hash(&p), marked_hash);
    let bytes = bincode::serialize(&p).unwrap();
    assert_eq!(bytes.last(), Some(&0));
    assert_eq!(bincode::deserialize::<PlanData>(&bytes).unwrap(), p);
    // A marked-version Plan cut before its mark field is refused, not read as unmarked.
    assert!(bincode::deserialize::<PlanData>(&bytes[..bytes.len() - 1]).is_err());
}

/// Two identical bodies with different mark keys are different items (their markers differ), and each keeps
/// its own key through an encode and a decode.
#[test]
fn identical_bodies_with_different_marks_keep_their_own_keys_through_the_codec() {
    let mut a = old_plan();
    let mut b = old_plan();
    a.set_mark(MarkKey([1; 32]));
    b.set_mark(MarkKey([2; 32]));
    assert_eq!(crate::plan_wash::design_hash(&a), crate::plan_wash::design_hash(&b));
    assert_ne!(crate::plan::marker(&a), crate::plan::marker(&b));
    let back: Vec<PlanData> = bincode::deserialize(&bincode::serialize(&vec![a.clone(), b.clone()]).unwrap()).unwrap();
    assert_eq!(back, vec![a, b]);
}

/// The plaque tag: 0 and 1 are the old `Option` tag; 2 adds a mark, 3 a credit then a mark; 4 is refused.
#[test]
fn the_plaque_tag_carries_a_credit_and_a_mark_and_refuses_other_values() {
    let credit = BuilderCredit { villager_name: "Ada".into(), village_name: None, commissioner_npub: String::new() };
    for (builder_credit, mark, tag) in [
        (None, None, 0u8),
        (Some(credit.clone()), None, 1),
        (None, Some(MarkKey([3; 32])), 2),
        (Some(credit.clone()), Some(MarkKey([4; 32])), 3),
    ] {
        let row = ArchitectPlaqueData { builder_credit, mark, ..old_plaque() };
        let bytes = bincode::serialize(&row).unwrap();
        let tag_at = old_plaque_bytes().len() - 1;
        assert_eq!(bytes[tag_at], tag);
        let back: ArchitectPlaqueData = bincode::deserialize(&bytes).unwrap();
        assert_eq!((back.builder_credit, back.mark), (row.builder_credit.clone(), row.mark));
        if tag == 1 {
            // The old layout with a credit: tag 1, then the credit, nothing after.
            let mut old = old_plaque_bytes();
            *old.last_mut().unwrap() = 1;
            old.extend_from_slice(&bincode::serialize(&credit).unwrap());
            assert_eq!(bytes, old);
        }
    }
    let mut bad = old_plaque_bytes();
    *bad.last_mut().unwrap() = 4;
    assert!(bincode::deserialize::<ArchitectPlaqueData>(&bad).is_err());
}

/// The bundled `.plan.json` form: an old file with no `mark` reads as unmarked, an unmarked Plan writes no
/// `mark` key, a marked one round-trips, and a version-1 Plan claiming a mark is refused.
#[test]
fn the_by_name_form_reads_old_json_and_writes_a_mark_only_when_present() {
    let json = serde_json::to_string(&old_plan()).unwrap();
    assert!(!json.contains("\"mark\""));
    assert!(!json.contains("marker"));
    assert_eq!(serde_json::from_str::<PlanData>(&json).unwrap(), old_plan());
    let mut p = old_plan();
    p.set_mark(MarkKey([9; 32]));
    let json = serde_json::to_string(&p).unwrap();
    assert_eq!(serde_json::from_str::<PlanData>(&json).unwrap(), p);
    let forged = json.replacen("\"version\":2", "\"version\":1", 1);
    assert!(serde_json::from_str::<PlanData>(&forged).is_err());
    // Every bundled Plan still reads (and none carries a mark).
    for e in crate::plan_registry::PlanRegistry::bundled().entries() {
        assert_eq!(e.plan.mark, None);
    }
}

/// The handover checkpoint's strict decoder (bincode, trailing bytes rejected) reads both layouts too.
#[test]
fn a_strict_decoder_reads_both_plan_layouts() {
    use bincode::Options;
    let strict = || bincode::DefaultOptions::new().with_fixint_encoding().reject_trailing_bytes();
    assert_eq!(strict().deserialize::<PlanData>(&old_plan_bytes()).unwrap(), old_plan());
    let mut p = old_plan();
    p.set_mark(MarkKey([7; 32]));
    let bytes = bincode::serialize(&p).unwrap();
    assert_eq!(strict().deserialize::<PlanData>(&bytes).unwrap(), p);
    let mut extra = old_plan_bytes();
    extra.push(0);
    assert!(strict().deserialize::<PlanData>(&extra).is_err(), "a version-1 Plan has no mark byte");
}

/// Ruling R-H1a-1 — a new capture is a version-2 Plan whether or not it got a mark: with no mark it encodes
/// the old fields, the version byte 2 and an Option tag 0, and decodes back unchanged; marking it later
/// leaves its version (and so its design hash) as it was.
#[test]
fn a_version_2_plan_with_no_mark_encodes_and_decodes() {
    let mut p = old_plan();
    p.version = MARKED_PLAN_VERSION;
    let bytes = bincode::serialize(&p).unwrap();
    let mut expected = old_plan_bytes();
    expected[0] = MARKED_PLAN_VERSION;
    expected.push(0);
    assert_eq!(bytes, expected);
    assert_eq!(bincode::deserialize::<PlanData>(&bytes).unwrap(), p);
    let hash = crate::plan_wash::design_hash(&p);
    p.set_mark(MarkKey([0x11; 32]));
    assert_eq!(p.version, MARKED_PLAN_VERSION, "set_mark leaves a version-2 Plan's version alone");
    assert_eq!(crate::plan_wash::design_hash(&p), hash, "so its design hash is unchanged");
}

// ── Block state (`CapturedCell::meta`, version 3) ────────────────────

/// The design hash exactly as it was written before block state: the domain, the four sizes, then five bytes a
/// cell. Built here by hand, not by `plan_wash::design_hash`.
fn design_hash_before_state(p: &PlanData) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(b"AxeNStax/plan-design/v1");
    h.update([p.version, p.width, p.depth, p.height]);
    for c in &p.cells {
        h.update([c.rx, c.ry, c.rz]);
        h.update(c.block_id.to_le_bytes());
    }
    h.finalize().into()
}

/// A Plan with a stair facing east and a door: version 3.
fn stated_plan() -> PlanData {
    let mut p = old_plan();
    p.cells[0] = CapturedCell { rx: 0, ry: 0, rz: 0, block_id: crate::block::STONE_STAIRS, meta: crate::meta::with_facing(0, crate::meta::Facing::East) };
    p.cells[1] = CapturedCell { rx: 1, ry: 0, rz: 0, block_id: crate::block::OAK_DOOR, meta: crate::meta::with_facing(0, crate::meta::Facing::North) };
    p.lift_for_state();
    p
}

/// Old Plans (version 1, and version 2 marked or not) still decode, re-encode byte for byte, carry no state and
/// hash exactly as before block state: the design hash, the marker and the content hash are unchanged, and
/// `lift_for_state` leaves a Plan with no state at its version.
#[test]
fn an_old_plan_has_no_state_and_hashes_as_before() {
    let v1: PlanData = bincode::deserialize(&old_plan_bytes()).unwrap();
    assert!(v1.cells.iter().all(|c| c.meta == 0));
    assert_eq!(bincode::serialize(&v1).unwrap(), old_plan_bytes());
    assert_eq!(crate::plan_wash::design_hash(&v1), design_hash_before_state(&v1));
    let mut lifted = v1.clone();
    lifted.lift_for_state();
    assert_eq!(lifted, v1, "no state, no lift");

    let mut v2 = old_plan();
    v2.set_mark(MarkKey([3; 32]));
    let mut v2_bytes = old_plan_bytes();
    v2_bytes[0] = MARKED_PLAN_VERSION;
    v2_bytes.push(1);
    v2_bytes.extend_from_slice(&[3; 32]);
    assert_eq!(bincode::serialize(&v2).unwrap(), v2_bytes, "a marked version-2 Plan encodes as before");
    let back: PlanData = bincode::deserialize(&v2_bytes).unwrap();
    assert_eq!(back, v2);
    assert_eq!(crate::plan_wash::design_hash(&back), design_hash_before_state(&back));
    // The marker and the content hash are SHA-256 of these unchanged bytes.
    use sha2::{Digest, Sha256};
    let marker: [u8; 32] = Sha256::digest(&v2_bytes).into();
    assert_eq!(crate::plan::marker(&back), marker);
}

/// A Plan with state is version 3: its bytes are the version-2 bytes (version byte 3, the mark's tag) and then
/// one state byte a cell, length first; it decodes back with its state, and its design hash reads the state.
#[test]
fn a_plan_with_state_carries_one_byte_a_cell_after_the_mark() {
    let p = stated_plan();
    assert_eq!(p.version, crate::plan::META_PLAN_VERSION);
    let bytes = bincode::serialize(&p).unwrap();
    let mut flat = p.clone();
    for c in &mut flat.cells {
        c.meta = 0;
    }
    flat.version = MARKED_PLAN_VERSION;
    let mut expected = bincode::serialize(&flat).unwrap();
    expected[0] = crate::plan::META_PLAN_VERSION;
    expected.extend_from_slice(&2u64.to_le_bytes());
    expected.extend(p.cells.iter().map(|c| c.meta));
    assert_eq!(bytes, expected);
    assert_eq!(bincode::deserialize::<PlanData>(&bytes).unwrap(), p);
    // Marked, the mark comes first and the state after it.
    let mut marked = p.clone();
    marked.set_mark(MarkKey([9; 32]));
    assert_eq!(marked.version, crate::plan::META_PLAN_VERSION, "a mark does not lower the version");
    let back: PlanData = bincode::deserialize(&bincode::serialize(&marked).unwrap()).unwrap();
    assert_eq!(back, marked);
    // The state is in the design: the same cells turned another way are another design.
    let mut other = p.clone();
    other.cells[0].meta = crate::meta::with_facing(0, crate::meta::Facing::West);
    assert_ne!(crate::plan_wash::design_hash(&other), crate::plan_wash::design_hash(&p));
    assert_ne!(crate::plan::marker(&other), crate::plan::marker(&p));
}

/// The decoder refuses a state list of the wrong length or a missing one, a strict decoder refuses trailing
/// bytes, and an older build's reader (which stops after the mark) is left with bytes over, so a strict reader
/// there refuses a version-3 body instead of misreading it.
#[test]
fn the_state_list_is_checked() {
    use bincode::Options;
    let strict = || bincode::DefaultOptions::new().with_fixint_encoding().reject_trailing_bytes();
    let p = stated_plan();
    let bytes = bincode::serialize(&p).unwrap();
    assert_eq!(strict().deserialize::<PlanData>(&bytes).unwrap(), p);
    let mut short = bytes.clone();
    short.pop();
    assert!(bincode::deserialize::<PlanData>(&short).is_err(), "a byte missing");
    let mut wrong = bytes[..bytes.len() - 10].to_vec();
    wrong.extend_from_slice(&1u64.to_le_bytes());
    wrong.push(p.cells[0].meta);
    assert!(bincode::deserialize::<PlanData>(&wrong).is_err(), "one byte for two cells");
    let mut extra = bytes.clone();
    extra.push(0);
    assert!(strict().deserialize::<PlanData>(&extra).is_err());
    // A version-2 reader stops after the mark: the state list is left over.
    let mut as_v2 = bytes.clone();
    as_v2[0] = MARKED_PLAN_VERSION;
    assert!(strict().deserialize::<PlanData>(&as_v2).is_err(), "a version-2 read of a version-3 body has bytes over");
}

/// State is never dropped in silence: encoding a cell's state in a Plan of an older version is an error, and
/// the by-name form refuses it too. The by-name form writes `meta` only when not 0, and reads old JSON cells.
#[test]
fn a_state_needs_version_3_and_the_by_name_form_writes_it_only_when_set() {
    let mut p = stated_plan();
    p.version = MARKED_PLAN_VERSION;
    assert!(bincode::serialize(&p).is_err());
    let json = r#"{"rx":0,"ry":0,"rz":0,"block_id":1}"#;
    let cell: CapturedCell = serde_json::from_str(json).unwrap();
    assert_eq!(cell.meta, 0);
    assert_eq!(serde_json::to_string(&cell).unwrap(), json, "an old cell writes as it always did");
    let stated = stated_plan();
    let text = serde_json::to_string(&stated).unwrap();
    assert!(text.contains("\"meta\":"));
    assert_eq!(serde_json::from_str::<PlanData>(&text).unwrap(), stated);
    let low = text.replacen("\"version\":3", "\"version\":2", 1);
    assert!(serde_json::from_str::<PlanData>(&low).is_err(), "a version-2 Plan carries no state");
}

/// Soundness covers the new bytes: a state a capture would not keep (running state) is unsound, and so is any
/// state on a Plan of an older version.
#[test]
fn soundness_covers_the_state() {
    let blocks = crate::plan_wash::blocks();
    let p = stated_plan();
    assert!(crate::plan_wash::is_sound(&p, blocks));
    let mut running = p.clone();
    running.cells[0].meta |= crate::meta::with_aux(0, 0b111);
    assert!(!crate::plan_wash::is_sound(&running, blocks), "a stair's stray aux bits");
    let mut stone = p.clone();
    stone.cells[1] = CapturedCell { rx: 1, ry: 0, rz: 0, block_id: crate::block::STONE, meta: 4 };
    assert!(!crate::plan_wash::is_sound(&stone, blocks), "a stone has no state");
    let mut old = p.clone();
    old.version = MARKED_PLAN_VERSION;
    assert!(!crate::plan_wash::is_sound(&old, blocks));
}
