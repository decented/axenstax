//! Tier 3 S11 step H3b-1 — the folio file's own rules: the cap, one entry per design and mark, the bounded
//! read, privacy, and nothing for a seat signed out. The routes that record (capture, gift, plaque copy, draw)
//! are in `test_integration::folio`.

use super::*;

fn temp_root(tag: &str) -> PathBuf {
    let mut n = [0u8; 8];
    getrandom::fill(&mut n).unwrap();
    let root = std::env::temp_dir().join(format!("axenstax-folio-{tag}-{}-{}", std::process::id(), hex::encode(n)));
    std::fs::create_dir_all(&root).unwrap();
    root
}

fn mark(b: u8) -> Mark {
    Mark { key: MarkKey([b; 32]), sig: [b; 64] }
}

fn entry(design: u8, mark_byte: Option<u8>, marker: u8) -> FolioEntry {
    FolioEntry {
        design_hash: [design; 32],
        marker: [marker; 32],
        name: crate::plan_wash::name_of(&[design; 32]),
        mark: mark_byte.map(mark),
        ancestors: Vec::new(),
    }
}

/// S11b, S11-14 (ruling R15) — `entry`, naming a body this computer holds: `record` keeps only an entry whose
/// body the Plan store resolves, so a test that records stores a real body first (under the test's own
/// worlds root, `save::WorldsRootGuard`, so no other test's store is touched).
fn kept(design: u8, mark_byte: Option<u8>, marker: u8) -> FolioEntry {
    let mut body = crate::plan::PlanData::debug_3x3_stone();
    body.name = format!("Folio test body {marker}");
    crate::plan_store::remember(&body);
    let stored = crate::plan::marker(&body);
    assert!(crate::plan_store::resolve(stored).is_some(), "the body is stored");
    FolioEntry { marker: stored, ..entry(design, mark_byte, marker) }
}

/// Decision 8 — at most 1,024 entries, the oldest dropped; and the largest a full folio can be (every entry
/// with 32 marked ancestors) is within the read bound, so a folio the game wrote is always read back.
#[test]
fn a_full_folio_of_the_largest_entries_fits_its_read_bound() {
    let mut f = Folio::default();
    for i in 0..(MAX_ENTRIES as u32 + 5) {
        let b = i.to_le_bytes();
        let mut design = [0xFF; 32];
        design[..4].copy_from_slice(&b);
        f.insert(FolioEntry {
            design_hash: design,
            marker: [0xFF; 32],
            name: crate::plan_wash::name_of(&design),
            mark: Some(mark(0xFF)),
            ancestors: vec![Some(([0xFF; 32], mark(0xFF))); MAX_ANCESTORS],
        });
    }
    assert_eq!(f.entries().len(), MAX_ENTRIES, "the cap");
    assert_eq!(f.entries()[0].design_hash[..4], 5u32.to_le_bytes(), "the five oldest went first");
    let bytes = f.to_bytes().unwrap();
    assert!(bytes.len() as u64 <= MAX_FOLIO_BYTES, "{} bytes past the bound", bytes.len());
    let root = temp_root("full");
    let path = root.join("folio.json");
    f.save(&path).unwrap();
    assert_eq!(Folio::read(&path).unwrap(), f, "read back whole");
}

/// Decision 8 — one entry per (design hash, mark key): the newest acquisition replaces the older and moves to
/// the end; another mark of the design, or the design unmarked, is its own entry.
#[test]
fn one_entry_per_design_and_mark_the_newest_kept() {
    let mut f = Folio::default();
    f.insert(entry(1, Some(1), 10));
    f.insert(entry(2, None, 20));
    f.insert(entry(1, Some(2), 11));
    f.insert(entry(1, None, 12));
    f.insert(entry(1, Some(1), 13));
    let got: Vec<_> = f.entries().iter().map(|e| (e.design_hash[0], e.mark.map(|m| m.key.0[0]), e.marker[0])).collect();
    assert_eq!(got, vec![(2, None, 20), (1, Some(2), 11), (1, None, 12), (1, Some(1), 13)]);
}

/// Decisions 5, 8 — a signed-out seat (and a process with no interactive sign-in) keeps no folio: nothing is
/// written anywhere. A persona's is written private (0600) in its own folder and read back.
#[test]
fn a_signed_out_seat_keeps_no_folio_and_a_personas_is_private() {
    let _worlds = crate::save::WorldsRootGuard::new("folio-owners");
    let root = temp_root("owners");
    assert!(!record(&root, Owner::SignedOut, entry(1, None, 1)));
    assert!(!record(&root, Owner::Install, entry(1, None, 1)));
    assert!(std::fs::read_dir(&root).unwrap().next().is_none(), "nothing written signed out");
    assert!(load(&root, Owner::SignedOut).entries().is_empty());
    let pk = [7; 32];
    assert!(record(&root, Owner::Persona(pk), kept(1, Some(3), 1)));
    let p = path(&root, &pk);
    assert_eq!(p, crate::persona_store::persona_dir(&root, &pk).join("folio.json"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600, "private");
    }
    assert_eq!(load(&root, Owner::Persona(pk)).entries(), &[kept(1, Some(3), 1)]);
    assert!(load(&root, Owner::Persona([8; 32])).entries().is_empty(), "another persona's folio is its own");
}

/// R14 — the read is bounded: a file past the bound is never read (and never overwritten by a new entry); a
/// corrupt file starts empty; a hand-edited name is not believed (the generated name is shown); a row naming
/// more than 32 ancestors is dropped.
#[test]
fn the_folio_read_is_bounded_and_believes_no_name() {
    let _worlds = crate::save::WorldsRootGuard::new("folio-bounded");
    let root = temp_root("bounded");
    let pk = [9; 32];
    let p = path(&root, &pk);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    let f = std::fs::File::create(&p).unwrap();
    f.set_len(MAX_FOLIO_BYTES + 1).unwrap();
    drop(f);
    assert!(Folio::read(&p).is_err(), "past the bound");
    assert!(!record(&root, Owner::Persona(pk), entry(1, None, 1)), "a file past the bound is not overwritten");
    assert_eq!(std::fs::metadata(&p).unwrap().len(), MAX_FOLIO_BYTES + 1);
    assert!(load(&root, Owner::Persona(pk)).entries().is_empty());

    std::fs::write(&p, b"{ not a folio").unwrap();
    assert!(Folio::read(&p).is_err(), "corrupt is not understood");
    assert!(load(&root, Owner::Persona(pk)).entries().is_empty(), "and shows as empty");
    std::fs::remove_file(&p).unwrap();
    assert!(record(&root, Owner::Persona(pk), kept(1, None, 1)), "missing: the first record writes it");

    let mut f = Folio::default();
    f.insert(entry(4, None, 4));
    let text = String::from_utf8(f.to_bytes().unwrap()).unwrap();
    let generated = crate::plan_wash::name_of(&[4; 32]);
    let edited = text.replace(&generated, "Meet me at the mill");
    assert!(edited.contains("Meet me at the mill"));
    std::fs::write(&p, &edited).unwrap();
    assert_eq!(Folio::read(&p).unwrap().entries()[0].name, generated, "the generated name, not the typed one");

    let mut big = entry(5, None, 5);
    big.ancestors = vec![None; MAX_ANCESTORS + 1];
    let mut f = Folio::default();
    f.entries.push(big);
    f.entries.push(entry(6, None, 6));
    std::fs::write(&p, f.to_bytes().unwrap()).unwrap();
    assert_eq!(Folio::read(&p).unwrap().entries(), &[entry(6, None, 6)], "the over-long row is dropped");
}

/// Review M1 (ruling) — a folio file that is there but not understood (not JSON, another version, past the
/// bound) is not written over: `record` (the writer every route uses) records nothing and leaves it byte for
/// byte, and the folio shows as empty. Control: with the file gone the same record writes.
#[test]
fn a_folio_file_this_build_cannot_read_survives_a_record() {
    let _worlds = crate::save::WorldsRootGuard::new("folio-not-understood");
    let root = temp_root("not-understood");
    let pk = [0x3C; 32];
    let p = path(&root, &pk);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    let mut later = Folio::default();
    later.insert(entry(7, Some(7), 7));
    let later = String::from_utf8(later.to_bytes().unwrap()).unwrap().replacen("\"version\":1", "\"version\":2", 1);
    assert!(later.contains("\"version\":2"), "{later}");
    let mut padded = String::from_utf8(Folio::default().to_bytes().unwrap()).unwrap();
    padded.push_str(&" ".repeat(MAX_FOLIO_BYTES as usize + 1 - padded.len()));
    for (shape, bytes) in [("not JSON", b"{ not a folio".to_vec()), ("version 2", later.into_bytes()), ("past the bound", padded.into_bytes())] {
        std::fs::write(&p, &bytes).unwrap();
        assert!(Folio::read(&p).is_err(), "{shape}: not understood");
        assert!(!record(&root, Owner::Persona(pk), entry(1, None, 1)), "{shape}: nothing recorded");
        assert_eq!(std::fs::read(&p).unwrap(), bytes, "{shape}: the file survives byte for byte");
        assert!(load(&root, Owner::Persona(pk)).entries().is_empty(), "{shape}: shown as empty");
    }
    std::fs::remove_file(&p).unwrap();
    assert!(record(&root, Owner::Persona(pk), kept(1, None, 1)), "control: missing, the record writes");
    let _ = std::fs::remove_dir_all(&root);
}
