//! Tier 3 S11 step H2 — "Show this is mine" for a local seat (decision 7; T9): the authority's challenge, the
//! seat's signature with the secret its persona kept, the authority's one-time check, and what the maker row
//! then holds. Rigs from `plan_tables` (H1b) and `plan_keep_save` (S6a).

use std::collections::BTreeMap;

use super::plan_keep_save::{fresh, saved};
use super::plan_tables::{capture, checked_row, npub_of, persona, root};
use crate::authorship::AuthorKey;
use crate::block;
use crate::persona_store::Owner;
use crate::plan::PlanData;
use crate::plan_claim::{self, ClaimRefusal};
use crate::plan_mark::MarkKey;
use crate::plan_tables::{self, Drew, MakerRow, MarkRow, MAX_TABLE_BYTES};
use crate::plan_wash::design_hash;
use crate::save::{WorldMeta, WorldsRootGuard};
use crate::world::World;

/// No roster: every persona key shows as "someone who played here".
fn nobody(_: &AuthorKey) -> Option<String> {
    None
}

/// World "a", where `pk` captured a Plan of a stone shape signed in (its secret kept under `dir`), exported
/// and imported again as another world: the import's own world, with the marks and no maker rows.
fn second_world(dir: &std::path::Path, pk: [u8; 32]) -> (World, PlanData) {
    let mut h = fresh("a");
    let a = capture(&mut h.server.world, 0, block::STONE, dir, Owner::Persona(pk));
    h.server.try_save().unwrap();
    let bytes = crate::world_archive::pack_world_for_export(&WorldMeta::new("a"), saved("a"), &World::new(), &[]).unwrap();
    let (_, incoming, _) = crate::world_archive::unpack_world_for_import(&bytes, &mut World::new()).unwrap();
    let mut b = World::new();
    plan_tables::restore(&mut b, &incoming);
    assert!(b.plan_tables.makers.is_empty(), "the import brings no maker row");
    checked_row(&b, &a);
    (b, a)
}

/// Decisions 2 and 7 — a Plan drawn in one world and claimed in another: the second world's first capture of
/// the shape stays its `drew`, and the claim sets `holds` for the claimed mark only.
#[test]
fn a_claim_in_a_second_world_sets_holds_and_keeps_drew() {
    let _g = WorldsRootGuard::new("plan-claim-second");
    let dir = root("claim-second");
    let (pk, other) = (persona(), persona());
    let (mut b, a) = second_world(&dir, pk);
    let here = capture(&mut b, 20, block::STONE, &dir, Owner::Persona(other));
    let hash = design_hash(&a);
    assert_eq!(design_hash(&here), hash, "one shape");
    assert_eq!(b.plan_tables.makers[&hash].drew, Some(Drew::Key(npub_of(&other))), "the second world's first capture drew it");

    plan_claim::claim_as_local_seat(&mut b, &dir, Owner::Persona(pk), a.mark.unwrap(), hash).expect("the claim lands");
    let row = &b.plan_tables.makers[&hash];
    assert_eq!(row.drew, Some(Drew::Key(npub_of(&other))), "drew is untouched");
    assert_eq!(row.holds, BTreeMap::from([(a.mark.unwrap(), npub_of(&pk))]), "holds names the claimant for that mark");
    assert!(!row.holds.contains_key(&here.mark.unwrap()), "the other mark of the shape is not claimed");
    let lines = plan_claim::maker_lines(&b.plan_tables, Some(&hash), a.mark, &nobody);
    assert_eq!(
        lines,
        vec![plan_claim::mark_line(&a.mark.unwrap()), "Drawn here by someone who played here".to_string(), "Someone who played here holds this mark".to_string()]
    );
    // The other persona holds no secret for the claimed mark.
    assert_eq!(
        plan_claim::claim_as_local_seat(&mut b, &dir, Owner::Persona(other), a.mark.unwrap(), hash),
        Err(ClaimRefusal::NotYours)
    );
    assert_eq!(b.plan_tables.makers[&hash].holds[&a.mark.unwrap()], npub_of(&pk), "a refused claim changes nothing");
}

/// Decision 7 — a proof is used once: the same proof again is refused, a challenge a failed proof used up
/// cannot be answered after, a proof of a nonce the authority never sent is refused, and another persona
/// cannot answer this persona's challenge.
#[test]
fn a_reused_proof_is_refused() {
    let _g = WorldsRootGuard::new("plan-claim-reused");
    let dir = root("claim-reused");
    let pk = persona();
    let mut w = World::new();
    let p = capture(&mut w, 0, block::STONE, &dir, Owner::Persona(pk));
    let (mark, hash) = (p.mark.unwrap(), design_hash(&p));
    let owner = Owner::Persona(pk);

    let c = plan_claim::challenge(&mut w, mark, hash, pk).unwrap();
    let sig = plan_claim::sign(&dir, owner, &c).unwrap();
    assert_eq!(plan_claim::accept(&mut w, pk, &c.nonce, &sig), Ok(()));
    w.plan_tables.makers.get_mut(&hash).unwrap().holds.clear();
    assert_eq!(plan_claim::accept(&mut w, pk, &c.nonce, &sig), Err(ClaimRefusal::Stale), "the same proof again");
    assert!(w.plan_tables.makers[&hash].holds.is_empty(), "and it records nothing");

    // A bad proof uses its challenge up.
    let c2 = plan_claim::challenge(&mut w, mark, hash, pk).unwrap();
    assert_eq!(plan_claim::accept(&mut w, pk, &c2.nonce, &[7; 64]), Err(ClaimRefusal::Failed));
    let good = plan_claim::sign(&dir, owner, &c2).unwrap();
    assert_eq!(plan_claim::accept(&mut w, pk, &c2.nonce, &good), Err(ClaimRefusal::Stale), "the used-up challenge");

    // A nonce the authority never sent, signed properly, while a real challenge is open.
    let open = plan_claim::challenge(&mut w, mark, hash, pk).unwrap();
    let mut forged = open;
    forged.nonce = [9; 32];
    let forged_sig = plan_claim::sign(&dir, owner, &forged).unwrap();
    assert_eq!(plan_claim::accept(&mut w, pk, &forged.nonce, &forged_sig), Err(ClaimRefusal::Stale), "a nonce never sent");
    // Another persona's answer to this persona's open challenge.
    let other = persona();
    let open_sig = plan_claim::sign(&dir, owner, &open).unwrap();
    assert_eq!(plan_claim::accept(&mut w, other, &open.nonce, &open_sig), Err(ClaimRefusal::Stale), "not the claimant's");
    assert!(w.plan_tables.makers[&hash].holds.is_empty(), "nothing was recorded");
    assert_eq!(w.plan_tables.desk.open_count(), 0, "every challenge was used up");

    // The proof signs the claimant's key: one persona's signature does not answer for another.
    let c3 = plan_claim::challenge(&mut w, mark, hash, other).unwrap();
    assert_eq!(plan_claim::sign(&dir, owner, &c3), Err(ClaimRefusal::NotYours), "a persona signs only its own challenge");
    assert_eq!(plan_claim::accept(&mut w, other, &c3.nonce, &open_sig), Err(ClaimRefusal::Failed));
}

/// Decisions 5 and 7 — a capture made signed out is marked (its mark checks out and shows as two words) but
/// nobody can claim it: no secret was kept, so a signed-out seat is never offered the button and neither it
/// nor a signed-in persona can answer a challenge for it.
#[test]
fn a_signed_out_capture_is_marked_but_not_claimable() {
    let dir = root("claim-signed-out");
    let mut w = World::new();
    let p = capture(&mut w, 0, block::STONE, &dir, Owner::SignedOut);
    let (mark, hash) = (p.mark.expect("marked"), design_hash(&p));
    checked_row(&w, &p);
    assert_eq!(
        plan_claim::maker_lines(&w.plan_tables, Some(&hash), Some(mark), &nobody),
        vec![plan_claim::mark_line(&mark)],
        "the mark's two words, and no line naming anyone"
    );
    assert!(!plan_claim::secret_kept(&dir, Owner::SignedOut, &mark), "no button signed out");
    assert!(!plan_claim::secret_kept(&dir, Owner::Persona(persona()), &mark), "nor for a persona");
    assert_eq!(plan_claim::claim_as_local_seat(&mut w, &dir, Owner::SignedOut, mark, hash), Err(ClaimRefusal::NotYours));
    assert_eq!(plan_claim::claim_as_local_seat(&mut w, &dir, Owner::Persona(persona()), mark, hash), Err(ClaimRefusal::NotYours));
    assert!(w.plan_tables.makers[&hash].holds.is_empty());
    assert_eq!(w.plan_tables.desk.open_count(), 0, "an unanswerable challenge is not left open");
}

/// Decisions 2 and 7 — a mark claimed in a world that has no maker row for its design gets a row with no
/// `drew`; the world's first capture of the shape after that fills `drew` and keeps the claim.
#[test]
fn a_claim_before_any_capture_then_a_capture_keeps_both() {
    let _g = WorldsRootGuard::new("plan-claim-before");
    let dir = root("claim-before");
    let (pk, other) = (persona(), persona());
    let (mut b, a) = second_world(&dir, pk);
    let hash = design_hash(&a);
    plan_claim::claim_as_local_seat(&mut b, &dir, Owner::Persona(pk), a.mark.unwrap(), hash).unwrap();
    assert_eq!(
        b.plan_tables.makers[&hash],
        MakerRow { drew: None, holds: BTreeMap::from([(a.mark.unwrap(), npub_of(&pk))]) },
        "a claim alone: no drew"
    );
    let here = capture(&mut b, 20, block::STONE, &dir, Owner::Persona(other));
    assert_eq!(design_hash(&here), hash);
    let row = &b.plan_tables.makers[&hash];
    assert_eq!(row.drew, Some(Drew::Key(npub_of(&other))), "the first capture here is its drew");
    assert_eq!(row.holds, BTreeMap::from([(a.mark.unwrap(), npub_of(&pk))]), "the claim is kept");
}

/// T9 — a claim that would take the tables past their cap is refused with a message, records nothing, and
/// uses its challenge up; with room again the same persona's claim lands.
#[test]
fn a_claim_past_the_table_cap_is_refused_with_a_message() {
    let dir = root("claim-cap");
    let pk = persona();
    let mut w = World::new();
    let p = capture(&mut w, 0, block::STONE, &dir, Owner::Persona(pk));
    let (mark, hash) = (p.mark.unwrap(), design_hash(&p));
    let t = &mut w.plan_tables;
    let mut i = 0u32;
    while t.encoded_bytes() < MAX_TABLE_BYTES - 16 {
        let mut k = [0u8; 32];
        k[..4].copy_from_slice(&i.to_le_bytes());
        k[31] = 0xEE;
        t.marks.insert(MarkKey(k), MarkRow { design_hash: k, sig: [1; 64], ancestors: Vec::new() });
        i += 1;
    }
    let before = t.makers.clone();
    let refused = plan_claim::claim_as_local_seat(&mut w, &dir, Owner::Persona(pk), mark, hash);
    assert_eq!(refused, Err(ClaimRefusal::Full));
    assert_eq!(ClaimRefusal::Full.words(), "This world's Plan records are full, so this can't be recorded.");
    assert_eq!(w.plan_tables.makers, before, "nothing recorded");
    assert_eq!(w.plan_tables.desk.open_count(), 0);
    for _ in 0..4 {
        let first = *w.plan_tables.marks.keys().find(|k| k.0[31] == 0xEE).unwrap();
        w.plan_tables.marks.remove(&first);
    }
    plan_claim::claim_as_local_seat(&mut w, &dir, Owner::Persona(pk), mark, hash).expect("with room again");
    assert!(w.plan_tables.encoded_bytes() <= MAX_TABLE_BYTES);
}

/// Decision 15 — a world that does not keep the tables (asleep, or a joined client's) opens no challenge.
#[test]
fn a_world_that_does_not_keep_the_tables_takes_no_claim() {
    let dir = root("claim-asleep");
    let pk = persona();
    let mut w = World::new();
    let p = capture(&mut w, 0, block::STONE, &dir, Owner::Persona(pk));
    for role in [crate::plan_keep::KeepRole::Asleep, crate::plan_keep::KeepRole::Off] {
        w.plan_keep.set_role(role);
        assert_eq!(
            plan_claim::claim_as_local_seat(&mut w, &dir, Owner::Persona(pk), p.mark.unwrap(), design_hash(&p)),
            Err(ClaimRefusal::NotKeptHere)
        );
    }
}

/// Decision 2 — the tables hold keys, never names: a claim shown under a roster name saves the claimant's npub
/// and no word of the name, and after a reload, with nobody present, the line falls back to the plan's words.
#[test]
fn a_claim_saves_the_key_and_never_the_roster_name() {
    let _g = WorldsRootGuard::new("plan-claim-name");
    let dir = root("claim-name");
    let pk = persona();
    let mut h = fresh("w");
    let p = capture(&mut h.server.world, 0, block::STONE, &dir, Owner::Persona(pk));
    let (mark, hash) = (p.mark.unwrap(), design_hash(&p));
    plan_claim::claim_as_local_seat(&mut h.server.world, &dir, Owner::Persona(pk), mark, hash).unwrap();
    let me = npub_of(&pk);
    let robin = |k: &AuthorKey| (*k == me).then(|| "Robin Fairweather".to_string());
    let lines = plan_claim::maker_lines(&h.server.world.plan_tables, Some(&hash), Some(mark), &robin);
    assert_eq!(lines[1..], ["Drawn here by Robin Fairweather".to_string(), "Robin Fairweather holds this mark".to_string()]);
    h.server.try_save().unwrap();
    let dat = std::fs::read(crate::save::world_dir("w").join("world.dat")).unwrap();
    assert!(!dat.windows(9).any(|w| w == b"Fairweath"), "no name is saved");
    let back = super::plan_keep_save::reopen("w");
    assert_eq!(back.server.world.plan_tables.makers[&hash].holds[&mark], me, "the key is");
    assert_eq!(
        plan_claim::maker_lines(&back.server.world.plan_tables, Some(&hash), Some(mark), &nobody)[2],
        "Someone who played here holds this mark"
    );
}

/// Decision 7 — a claim of a mark whose `plan_marks` row this world does not hold (dropped by an export's check,
/// or never recorded past the cap) signs the design hash of the body the authority holds, and `holds` lands
/// under that design.
#[test]
fn a_claim_of_a_mark_with_no_row_lands_under_the_bodys_design() {
    let dir = root("claim-no-row");
    let pk = persona();
    let mut w = World::new();
    let p = capture(&mut w, 0, block::STONE, &dir, Owner::Persona(pk));
    let (mark, hash) = (p.mark.unwrap(), design_hash(&p));
    w.plan_tables.marks.remove(&mark);
    plan_claim::claim_as_local_seat(&mut w, &dir, Owner::Persona(pk), mark, hash).expect("the claim lands");
    assert_eq!(w.plan_tables.makers[&hash].holds[&mark], npub_of(&pk));
    assert!(w.plan_tables.marks.is_empty(), "a claim writes no mark row");
}

/// S11b, S11-02 (T8) — a native world that passes through the web loses its marks: the web keeps no mark
/// table (its import and export drop field 67), so back on native no row stands behind the key a Plan item
/// or a plaque row still carries, and neither is shown with a mark (the maker lines, the holder line and the
/// claim all read `plan_claim::shown_mark`). Controls: the same world exported natively keeps its row and
/// shows the mark; a row signed over another design shows nothing.
#[test]
fn a_native_world_through_the_web_loses_its_item_and_plaque_marks() {
    let _g = WorldsRootGuard::new("plan-claim-through-the-web");
    let dir = root("through-the-web");
    let pk = persona();
    let mut h = fresh("a");
    let a = capture(&mut h.server.world, 0, block::STONE, &dir, Owner::Persona(pk));
    let key = a.mark.expect("marked");
    let design = design_hash(&a);
    let plaque = (40, 70, 40);
    let mut row = crate::plan::ArchitectPlaqueData::from_plan(&a);
    row.mark = Some(key);
    h.server.world.architect_plaques.insert(plaque, row);
    h.server.try_save().unwrap();
    // The Plan in the saved bag (the rig's capture lands in a bag of its own).
    let with_item = || {
        let mut s = saved("a");
        s.inventory = vec![crate::save::SavedSlot::Plan { data: a.clone() }];
        s
    };
    let native = |save: crate::save::WorldSave| {
        let bytes = crate::world_archive::pack_world_for_export(&WorldMeta::new("a"), save, &World::new(), &[]).unwrap();
        let (_, incoming, _) = crate::world_archive::unpack_world_for_import(&bytes, &mut World::new()).unwrap();
        let mut b = World::new();
        plan_tables::restore(&mut b, &incoming);
        (b, incoming)
    };
    // Control: native to native, the row comes too and the mark shows.
    let (kept, _) = native(with_item());
    assert_eq!(plan_claim::shown_mark(&kept.plan_tables, Some(&design), Some(key)), Some(key), "a native copy shows the mark");
    assert_eq!(plan_claim::shown_mark(&kept.plan_tables, Some(&[9; 32]), Some(key)), None, "not on another design");
    // Through the web: its import (and so its export) carries no mark table (`plan_tables::scrub_marks` on wasm).
    let mut web = with_item();
    web.plan_marks = None;
    let (b, incoming) = native(web);
    assert!(b.plan_tables.marks.is_empty(), "no row came back");
    let item = match &incoming.inventory[..] {
        [crate::save::SavedSlot::Plan { data }, ..] => data.clone(),
        _ => panic!("the bag holds the Plan"),
    };
    assert_eq!(item.mark, Some(key), "the item still carries the key (it is part of its marker)");
    assert_eq!(plan_claim::shown_mark(&b.plan_tables, Some(&design_hash(&item)), item.mark), None, "the item shows no mark");
    let plaque_mark = incoming.architect_plaques.iter().find(|p| (p.x, p.y, p.z) == plaque).and_then(|p| p.chain.mark);
    assert_eq!(plaque_mark, Some(key), "the plaque row still carries the key");
    assert_eq!(plan_claim::shown_mark(&b.plan_tables, Some(&design), plaque_mark), None, "the plaque shows no mark");
}

/// Tier 3 S6b-2 (m4) — a challenge for a mark whose row signed another design is refused, and opens nothing.
#[test]
fn a_claim_naming_another_designs_row_is_refused() {
    let _g = WorldsRootGuard::new("plan-claim-other-design");
    let dir = root("claim-other-design");
    let pk = persona();
    let mut w = World::new();
    let p = capture(&mut w, 0, block::STONE, &dir, Owner::Persona(pk));
    let (mark, hash) = (p.mark.unwrap(), design_hash(&p));
    assert_eq!(w.plan_tables.marks[&mark].design_hash, hash, "the capture's row");
    let mut other = hash;
    other[0] ^= 1;
    assert_eq!(plan_claim::challenge(&mut w, mark, other, pk).err(), Some(ClaimRefusal::Failed));
    assert_eq!(w.plan_tables.desk.open_count(), 0, "nothing opened");
    assert!(plan_claim::challenge(&mut w, mark, hash, pk).is_ok(), "the row's own design");
}
