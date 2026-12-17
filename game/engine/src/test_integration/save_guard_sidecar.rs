//! The save guard (Spec 02 §8.4, the save guard) over the saved host's first entry into a
//! handed-over world (`personal_adapter::establish_selected_snapshot`, called from
//! `chunk_stream`'s world entry): the player's record is added to the selected snapshot,
//! and if that takes `world.dat` past the bound the entry is refused with the folder
//! byte-identical, the frozen seed sidecar included. One that fits replaces the seed with
//! the current record, as before.

use std::fs;

use super::save_guard::{body, tree};
use crate::handover::live::personal_adapter::{self, tests::fixture};
use crate::save_format::{TOO_BIG_TO_SAVE, with_world_dat_cap};

/// The fixture's selected snapshot, as the world entry holds it, and the exact size of the
/// `world.dat` the entry would write (its record added).
fn snapshot_and_size(f: &personal_adapter::tests::Fixture) -> (crate::save::WorldSave, usize) {
    let snapshot = crate::save::read_world_save(&fs::read(f.world.join("world.dat")).unwrap()).unwrap();
    assert!(snapshot.local_personal.is_none(), "the entry has no player in its snapshot yet");
    let record = personal_adapter::load_or_bootstrap_unwritten(&f.world, f.key, &f.proof).unwrap().unwrap();
    let mut probe = crate::save::read_world_save(&fs::read(f.world.join("world.dat")).unwrap()).unwrap();
    probe.local_personal = Some(crate::personal_value::LocalPersonalSave(record.encode().unwrap()));
    (snapshot, crate::save_format::encode_world_save(&probe).unwrap().len())
}

/// The proof the entry reads from disk, checked as `chunk_stream` checks it.
fn entry_proof(f: &personal_adapter::tests::Fixture) -> personal_adapter::Proof {
    let proof = personal_adapter::proof(&f.world).unwrap().expect("a handed-over world");
    assert_eq!(proof.local_owner(), f.key, "the fixture's participant is the saved host");
    proof.confirm_authority_durable(&f.world).unwrap();
    proof
}

#[test]
fn save_guard_a_refused_selected_open_keeps_the_frozen_seed_sidecar() {
    let f = fixture("guard_sidecar_refused");
    let sidecar = personal_adapter::path(&f.world, f.key);
    assert_eq!(fs::read(&sidecar).unwrap(), f.seed, "the sidecar is the frozen seed");
    let (mut snapshot, size) = snapshot_and_size(&f);
    let proof = entry_proof(&f);
    let before = tree(&f.world);
    let why = with_world_dat_cap(size - 1, || {
        personal_adapter::establish_selected_snapshot(&f.world, &f.world, f.key, &proof, Some(&mut snapshot))
    })
    .map(|_| ())
    .expect_err("one byte over the bound");
    assert!(why.starts_with(TOO_BIG_TO_SAVE), "{why}");
    assert_eq!(fs::read(&sidecar).unwrap(), f.seed, "the refused entry replaced the frozen seed");
    assert_eq!(tree(&f.world), before, "the refused entry wrote");
}

#[test]
fn save_guard_a_selected_open_that_fits_replaces_the_seed() {
    let f = fixture("guard_sidecar_fits");
    let sidecar = personal_adapter::path(&f.world, f.key);
    let (mut snapshot, size) = snapshot_and_size(&f);
    let proof = entry_proof(&f);
    let saved = with_world_dat_cap(size, || {
        personal_adapter::establish_selected_snapshot(&f.world, &f.world, f.key, &proof, Some(&mut snapshot))
    })
    .expect("exactly at the bound");
    assert_ne!(fs::read(&sidecar).unwrap(), f.seed, "the seed is replaced by the current record");
    assert_eq!(fs::read(&sidecar).unwrap(), saved.encode().unwrap(), "the sidecar is the record the entry selected");
    let written = crate::save::read_world_save(&fs::read(f.world.join("world.dat")).unwrap()).unwrap();
    assert_eq!(fs::read(f.world.join("world.dat")).unwrap().len(), size);
    assert_eq!(
        written.local_personal.map(|p| p.0),
        Some(saved.encode().unwrap()),
        "the snapshot carries the same record"
    );
    // A second entry reads the current record and writes no sidecar again.
    let again = personal_adapter::load_or_bootstrap(&f.world, f.key, &proof).unwrap().unwrap();
    assert_eq!(again.encode().unwrap(), saved.encode().unwrap());
}

/// Lint: the selected-player open writes its guarded snapshot before it replaces the seed,
/// and `chunk_stream` reaches it only through that one function.
#[test]
fn save_guard_the_selected_open_writes_its_snapshot_before_the_seed() {
    let adapter = include_str!("../handover/live/personal_adapter.rs");
    let b = body(adapter, "establish_selected_snapshot");
    let snapshot = b.find("write_world_snapshot(").expect("the guarded snapshot write");
    let seed = b.find("write(world, key, &saved)").expect("the sidecar write");
    assert!(snapshot < seed, "establish_selected_snapshot: the sidecar is replaced before the save guard");
    assert!(!b.contains("load_or_bootstrap("), "establish_selected_snapshot: `load_or_bootstrap` writes the sidecar first");
    let cs = include_str!("../chunk_stream.rs");
    assert!(!cs.contains("personal_adapter::load_or_bootstrap("), "chunk_stream: a sidecar write outside the guarded order");
    let entry = cs.find("establish_selected_snapshot(").expect("chunk_stream: the selected-player open");
    assert!(entry < cs.find("clear_stale_autosave(").unwrap(), "the clear comes after the selected-player writes");
}
