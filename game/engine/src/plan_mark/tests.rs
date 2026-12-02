//! Tier 3 S11 — the maker's mark: messages, signing, two words and a persona's secrets file.

use super::*;
use crate::persona_store::Owner;
use std::path::PathBuf;

/// A fresh, empty data root of this test's own.
fn temp_root(tag: &str) -> PathBuf {
    let mut n = [0u8; 8];
    getrandom::fill(&mut n).unwrap();
    let root = std::env::temp_dir().join(format!("axenstax-plan-mark-{tag}-{}-{}", std::process::id(), hex::encode(n)));
    std::fs::create_dir_all(&root).unwrap();
    root
}

fn files_under(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(files_under(&p));
            } else {
                out.push(p);
            }
        }
    }
    out
}

fn plan() -> crate::plan::PlanData {
    crate::plan::PlanData::debug_3x3_stone()
}

/// Known answers computed outside the crate (Python `hashlib.sha256`): the mark message for a design hash of
/// 32 bytes of 0x11, and the claim message for nonce 1s, mark 2s, design 3s, session 4s, claimant 5s.
#[test]
fn the_mark_and_claim_messages_are_these_digests() {
    assert_eq!(
        hex::encode(mark_message(&[0x11; 32])),
        "94f8ceadecbea27f7430cf6d0e10fa38263793f992c06286d2059e1e5ca5d079"
    );
    assert_eq!(
        hex::encode(claim_message(&[1; 32], &MarkKey([2; 32]), &[3; 32], &[4; 32], &[5; 32])),
        "693e4ca3567294b6915e72ed18e2bfbb71d4d47bc2a2e172a06628534252ea71"
    );
}

/// Decision 7: a claim is signed under its own domain. A mark's signature never passes as a claim (even one
/// whose message is built from the same design hash), a claim's never passes as a mark, and a claim is bound
/// to every one of its fields.
#[test]
fn a_claim_signature_is_domain_bound() {
    let secret = fresh_secret().unwrap();
    let key = secret.key().unwrap();
    let design = [0x33; 32];
    let (nonce, session, claimant) = ([0x44; 32], [0x55; 32], [0x66; 32]);
    let mark = sign_mark(&secret, &design).unwrap();
    assert!(verify_mark(&mark, &design));
    let claim = sign_claim(&secret, &nonce, &design, &session, &claimant).unwrap();
    assert!(verify_claim(&key, &nonce, &design, &session, &claimant, &claim));
    assert!(!verify_mark(&Mark { key, sig: claim }, &design), "a claim is no mark");
    assert!(!verify_claim(&key, &nonce, &design, &session, &claimant, &mark.sig), "a mark is no claim");
    // Neither message without its domain: the mark does not verify over SHA-256(design hash), nor the claim
    // over SHA-256 of its fields alone.
    let bare: [u8; 32] = {
        use sha2::{Digest, Sha256};
        Sha256::digest(design).into()
    };
    assert!(
        !crate::signet::verify::schnorr_verify_bip340(&key.0, &bare, &mark.sig),
        "the mark signs the domain-separated message"
    );
    let undomained: [u8; 32] = {
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        h.update(nonce);
        h.update(key.0);
        h.update(design);
        h.update(session);
        h.update(claimant);
        h.finalize().into()
    };
    assert!(!crate::signet::verify::schnorr_verify_bip340(&key.0, &undomained, &claim));
    // Every field binds.
    let other = [0x77; 32];
    assert!(!verify_claim(&key, &other, &design, &session, &claimant, &claim));
    assert!(!verify_claim(&key, &nonce, &other, &session, &claimant, &claim));
    assert!(!verify_claim(&key, &nonce, &design, &other, &claimant, &claim));
    assert!(!verify_claim(&key, &nonce, &design, &session, &other, &claim));
    let stranger = fresh_secret().unwrap().key().unwrap();
    assert!(!verify_claim(&stranger, &nonce, &design, &session, &claimant, &claim));
}

/// B §3.2: the mark verifies against the design hash it signed and nothing else; a flipped bit or another
/// key fails.
#[test]
fn a_mark_verifies_only_for_its_design_hash_and_key() {
    let secret = fresh_secret().unwrap();
    let mark = sign_mark(&secret, &[1; 32]).unwrap();
    assert!(verify_mark(&mark, &[1; 32]));
    assert!(!verify_mark(&mark, &[2; 32]));
    let mut flipped = mark;
    flipped.sig[10] ^= 1;
    assert!(!verify_mark(&flipped, &[1; 32]));
    let other = Mark { key: fresh_secret().unwrap().key().unwrap(), ..mark };
    assert!(!verify_mark(&other, &[1; 32]));
    // The wire form is the key's 32 bytes then the signature's 64, no lengths.
    let bytes = bincode::serialize(&mark).unwrap();
    assert_eq!(bytes.len(), 96);
    assert_eq!(bincode::deserialize::<Mark>(&bytes).unwrap(), mark);
}

/// §9: two Plans by one maker share nothing in their marks: each capture makes its own key pair.
#[test]
fn two_plans_by_one_maker_share_nothing_in_their_marks() {
    let root = temp_root("two");
    let persona = [0x21; 32];
    let (mut a, mut b) = (plan(), plan());
    let ma = mark_plan(&mut a, &root, Owner::Persona(persona)).unwrap();
    let mb = mark_plan(&mut b, &root, Owner::Persona(persona)).unwrap();
    assert_ne!(ma.mark.key, mb.mark.key);
    assert_ne!(ma.mark.sig, mb.mark.sig);
    assert_eq!(crate::plan_wash::design_hash(&a), crate::plan_wash::design_hash(&b));
    let secrets = MarkSecrets::load(&secrets_path(&root, &persona));
    assert_ne!(secrets.secret_for(&ma.mark.key), secrets.secret_for(&mb.mark.key));
    let _ = std::fs::remove_dir_all(&root);
}

/// `mark_plan` sets the key, lifts the version, and signs the design hash of the Plan as it now is; a
/// signed-in persona keeps a secret that makes that key, in a 0600 file.
#[test]
fn a_signed_in_capture_is_marked_and_its_secret_kept_privately() {
    let root = temp_root("kept");
    let persona = [0x42; 32];
    let mut p = plan();
    let minted = mark_plan(&mut p, &root, Owner::Persona(persona)).unwrap();
    assert!(minted.kept);
    assert_eq!(p.mark, Some(minted.mark.key));
    assert_eq!(p.version, crate::plan::MARKED_PLAN_VERSION);
    assert!(verify_mark(&minted.mark, &crate::plan_wash::design_hash(&p)));
    let path = secrets_path(&root, &persona);
    assert_eq!(path, root.join("profile").join("personas").join(hex::encode(persona)).join("plan_marks.json"));
    let secrets = MarkSecrets::load(&path);
    assert_eq!(secrets.secret_for(&minted.mark.key).and_then(|s| s.key()), Some(minted.mark.key));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    }
    // S11b, S11-09 — the advisory lock file beside it (`save::lock_beside`) stays; nothing else does.
    let lock = path.with_file_name(".plan_marks.json.lock");
    let (mut got, mut want) = (files_under(&root), vec![lock, path]);
    got.sort();
    want.sort();
    assert_eq!(got, want, "no temporary file is left behind");
    let _ = std::fs::remove_dir_all(&root);
}

/// Decision 5: a signed-out capture still gets a fresh, valid mark, and nothing is written anywhere under the
/// data root. A process with no interactive sign-in keeps nothing either.
#[test]
fn a_signed_out_capture_is_marked_and_writes_no_secret() {
    for owner in [Owner::SignedOut, Owner::Install] {
        let root = temp_root("out");
        let mut p = plan();
        let minted = mark_plan(&mut p, &root, owner).unwrap();
        assert!(!minted.kept);
        assert_eq!(p.mark, Some(minted.mark.key));
        assert!(verify_mark(&minted.mark, &crate::plan_wash::design_hash(&p)));
        assert!(files_under(&root).is_empty(), "{owner:?} wrote {:?}", files_under(&root));
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// The two words come from the Feast lists by the key's first two bytes, are never hex, and two keys that
/// differ only after those bytes show the same words.
#[test]
fn a_mark_shows_as_two_feast_words_never_hex() {
    let key = MarkKey([0x3C; 32]);
    assert_eq!(two_words(&key), crate::feast::two_words(0x3C, 0x3C));
    let words = two_words(&key);
    assert_eq!(words.split(' ').count(), 2);
    assert!(!words.contains(&hex::encode(&key.0[..2])));
    let mut near = key;
    near.0[31] ^= 0xFF;
    assert_eq!(two_words(&near), words);
    let mut far = key;
    far.0[0] ^= 0x01;
    assert_ne!(two_words(&far), words);
}

/// Decision 5: at most 8,192 rows, the oldest dropped first, kept across a save and a load.
#[test]
fn the_secrets_file_keeps_the_newest_8192_rows() {
    let root = temp_root("cap");
    let path = secrets_path(&root, &[1; 32]);
    let mut secrets = MarkSecrets::default();
    let mut keys = Vec::new();
    for i in 0..(MAX_SECRET_ROWS + 3) {
        let mut b = [0u8; 32];
        b[..8].copy_from_slice(&(i as u64 + 1).to_le_bytes());
        b[31] = 1;
        let s = MarkSecret::from_bytes(b);
        let k = s.key().unwrap();
        keys.push(k);
        secrets.insert(k, s);
    }
    assert_eq!(secrets.len(), MAX_SECRET_ROWS);
    assert!(secrets.secret_for(&keys[2]).is_none() && secrets.secret_for(&keys[3]).is_some());
    secrets.save(&path).unwrap();
    assert!(std::fs::metadata(&path).unwrap().len() <= MAX_SECRETS_BYTES, "a full file fits its read bound");
    let back = MarkSecrets::load(&path);
    assert_eq!(back.len(), MAX_SECRET_ROWS);
    assert_eq!(back.keys().next(), Some(&keys[3]));
    assert_eq!(back.keys().last(), Some(keys.last().unwrap()));
    let _ = std::fs::remove_dir_all(&root);
}

/// A secrets file that is there but cannot be read is not overwritten: the new mark still travels, unkept.
#[cfg(unix)]
#[test]
fn an_unreadable_secrets_file_is_not_overwritten() {
    use std::os::unix::fs::PermissionsExt;
    let root = temp_root("unreadable");
    let persona = [0x31; 32];
    let mut first = plan();
    assert!(mark_plan(&mut first, &root, Owner::Persona(persona)).unwrap().kept);
    let path = secrets_path(&root, &persona);
    let before = std::fs::read(&path).unwrap();
    // No read permission: a rename over it would still succeed, so only the read error stops the write.
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&path).is_ok() {
        // Running with the privilege to read anything: nothing to prove here.
        let _ = std::fs::remove_dir_all(&root);
        return;
    }
    assert!(MarkSecrets::read(&path).is_err());
    let mut second = plan();
    let minted = mark_plan(&mut second, &root, Owner::Persona(persona)).unwrap();
    assert!(!minted.kept);
    assert!(verify_mark(&minted.mark, &crate::plan_wash::design_hash(&second)));
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before, "nothing was written over it");
    let _ = std::fs::remove_dir_all(&root);
}

/// Decision 5 (R14): missing, corrupt, a row whose secret does not make its key, and a valid file padded past
/// 2 MiB all read as (or without) the bad part; only the bound empties the padded file.
#[test]
fn the_secrets_file_read_is_bounded_and_a_bad_file_starts_empty() {
    let root = temp_root("bound");
    let path = secrets_path(&root, &[2; 32]);
    assert!(MarkSecrets::load(&path).is_empty(), "missing");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"{ not json").unwrap();
    assert!(MarkSecrets::load(&path).is_empty(), "corrupt");

    let s = fresh_secret().unwrap();
    let k = s.key().unwrap();
    let good = format!("{{\"mark\":\"{}\",\"secret\":\"{}\"}}", hex::encode(k.0), hex::encode(s.bytes()));
    let wrong = format!("{{\"mark\":\"{}\",\"secret\":\"{}\"}}", hex::encode([9u8; 32]), hex::encode(s.bytes()));
    let small = format!("{{\"version\":1,\"rows\":[{good},{wrong}]}}");
    std::fs::write(&path, &small).unwrap();
    let read = MarkSecrets::load(&path);
    assert_eq!(read.len(), 1, "the mismatched row is dropped");
    assert!(read.secret_for(&k).is_some());

    // The same valid file, padded with JSON whitespace to one byte past the bound: valid JSON, so only the
    // bound refuses it.
    let pad = MAX_SECRETS_BYTES as usize + 1 - small.len();
    let padded = format!("{}{}", small, " ".repeat(pad));
    assert_eq!(padded.len() as u64, MAX_SECRETS_BYTES + 1);
    assert!(serde_json::from_str::<serde_json::Value>(&padded).is_ok());
    std::fs::write(&path, &padded).unwrap();
    assert!(MarkSecrets::load(&path).is_empty(), "past 2 MiB it is not parsed");
    // Exactly at the bound it reads.
    std::fs::write(&path, &padded[..padded.len() - 1]).unwrap();
    assert_eq!(MarkSecrets::load(&path).len(), 1);
    let _ = std::fs::remove_dir_all(&root);
}

/// Review M1 (ruling) — a secrets file that is there but not understood (not JSON, another version, past its
/// bound) survives a signed-in capture byte for byte: the capture still marks and signs its Plan, and its
/// secret simply goes unkept. Control: with the file gone the same capture keeps its secret.
#[test]
fn a_secrets_file_this_build_cannot_read_survives_a_capture() {
    let root = temp_root("not-understood");
    let persona = [0x5C; 32];
    let path = secrets_path(&root, &persona);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let s = fresh_secret().unwrap();
    let row = format!("{{\"mark\":\"{}\",\"secret\":\"{}\"}}", hex::encode(s.key().unwrap().0), hex::encode(s.bytes()));
    let later = format!("{{\"version\":2,\"rows\":[{row}]}}");
    let small = format!("{{\"version\":1,\"rows\":[{row}]}}");
    let padded = format!("{}{}", small, " ".repeat(MAX_SECRETS_BYTES as usize + 1 - small.len()));
    for (shape, bytes) in [("not JSON", b"{ not json".to_vec()), ("version 2", later.into_bytes()), ("past the bound", padded.into_bytes())] {
        std::fs::write(&path, &bytes).unwrap();
        assert!(MarkSecrets::read(&path).is_err(), "{shape}: not understood");
        assert!(MarkSecrets::load(&path).is_empty(), "{shape}: shown as empty");
        let mut p = plan();
        let minted = mark_plan(&mut p, &root, Owner::Persona(persona)).unwrap();
        assert!(!minted.kept, "{shape}: the new secret is not kept");
        assert_eq!(p.mark, Some(minted.mark.key), "{shape}: the capture is still marked");
        assert!(verify_mark(&minted.mark, &crate::plan_wash::design_hash(&p)));
        assert_eq!(std::fs::read(&path).unwrap(), bytes, "{shape}: the file survives byte for byte");
    }
    std::fs::remove_file(&path).unwrap();
    let mut p = plan();
    assert!(mark_plan(&mut p, &root, Owner::Persona(persona)).unwrap().kept, "control: missing, the secret is kept");
    let _ = std::fs::remove_dir_all(&root);
}
