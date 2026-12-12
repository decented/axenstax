//! Keep only the joiners that differ between the manual and automatic
//! generations. The save journal pins this file like autosave/world.dat.
//! A switch may stop after any rename. Both choices remain available until
//! the autosave is superseded, discarded or moved aside as damaged.
use super::{Commit, STAGED_JOINERS, sha256};
use crate::{
    bounded, fsync,
    handover::live::{eligibility, personal_adapter as personal},
    joiner_save::{JoinerSave, MAX_JOINER_SAVE_BYTES},
    progression::{GameplayBinding, WorldPlayer},
    save_fence,
};
use nostr::FromBech32;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

pub(crate) const COPIES: &str = ".joiner-copies";
pub(super) const AUTO_MARKER: &str = "autosave";
const LIMIT: u64 = 64 * 1024 * 1024;
type Key = [u8; 32];
type Digest = [u8; 32];

#[derive(Serialize, Deserialize)]
struct Copies {
    manual: Option<Digest>,
    automatic: Digest,
    rows: BTreeMap<Key, Row>,
}

#[derive(Serialize, Deserialize)]
struct Row {
    manual: Option<Vec<u8>>,
    automatic: Vec<u8>,
    // A cut just after commit can leave a record from the preceding
    // autosave in place until the staged rename completes.
    previous: Option<Digest>,
}

fn read(path: &Path, limit: u64) -> Result<Option<Vec<u8>>, String> {
    bounded::read_regular_file(path, limit)
        .map_err(|e| format!("Reading the joiner recovery data failed ({e})."))
}

fn directory(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        _ => Err("Unsafe joiner recovery directory.".into()),
    }
}

fn load(auto: &Path) -> Result<Option<Copies>, String> {
    if !directory(auto)? {
        return Ok(None);
    }
    let Some(bytes) = read(&auto.join(COPIES), LIMIT)? else {
        return Ok(None);
    };
    if bytes.len() < 32 || sha256(&bytes[32..]) != bytes[..32] {
        return Err("The joiner recovery data is damaged.".into());
    }
    let copies: Copies = bounded::decode(&bytes[32..], LIMIT, bounded::Trailing::Reject)
        .map_err(|_| "Unreadable joiner recovery data.")?;
    if copies.rows.len() > eligibility::SAVED_RECORDS_LIMIT {
        return Err("Too many joiner recovery records.".into());
    }
    Ok(Some(copies))
}

fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    save_fence::commit(path, || {
        crate::plan_mark::write_private_atomic(path, bytes)
            .map_err(|e| format!("Writing a joiner recovery record failed ({e})."))
    })
}

fn world_bytes(dir: &Path) -> Result<Option<Vec<u8>>, String> {
    read(
        &dir.join("world.dat"),
        crate::handover::checkpoint::WORLD_DATA_BYTES as u64,
    )
}

/// Inside the autosave transaction, after staging and before the first
/// live replacement. The tag distinguishes the targets even for identical
/// world.dat bytes (a joiner's own record may still have changed).
pub(crate) fn mark_autosave(root: &Path, encoded: &[u8]) -> Result<(), String> {
    let auto = root.join("autosave");
    let stage = root.join(STAGED_JOINERS);
    let prior = load(&auto)?;
    let staged = directory(&stage)?;
    if !staged && prior.is_none() {
        return Ok(());
    }
    directory(&root.join("joiners"))?;
    let manual = world_bytes(root)?.as_deref().map(sha256);
    let mut copies = match prior {
        Some(c)
            if c.manual == manual
                && world_bytes(&auto)?.as_deref().map(sha256) == Some(c.automatic) =>
        {
            c
        }
        Some(_) => return Err("The joiner recovery data belongs to a different save.".into()),
        None => Copies {
            manual,
            automatic: sha256(encoded),
            rows: BTreeMap::new(),
        },
    };
    copies.automatic = sha256(encoded);
    let mut staged_keys = BTreeSet::new();
    if staged {
        for file in fs::read_dir(&stage).map_err(|e| e.to_string())? {
            let file = file.map_err(|e| e.to_string())?;
            let name = file.file_name();
            let Some(npub) = name.to_str().and_then(|s| s.strip_suffix(".dat")) else {
                continue;
            };
            let key = nostr::PublicKey::from_bech32(npub)
                .map_err(|_| "Invalid joiner name.")?
                .to_bytes();
            if crate::hosted_server::pubkey_to_npub(&key) != npub {
                return Err("Non-canonical joiner name.".into());
            }
            staged_keys.insert(key);
            let current = read(&personal::path(root, key), MAX_JOINER_SAVE_BYTES)?;
            let previous = current.as_deref().map(sha256);
            let automatic =
                read(&file.path(), MAX_JOINER_SAVE_BYTES)?.ok_or("Missing staged joiner.")?;
            let manual = copies.rows.remove(&key).map_or(current, |row| row.manual);
            if manual.as_ref() != Some(&automatic) || previous != Some(sha256(&automatic)) {
                copies.rows.insert(
                    key,
                    Row {
                        manual,
                        automatic,
                        previous,
                    },
                );
            }
        }
        write_private(&stage.join(AUTO_MARKER), b"1")?;
    }
    // A player may have left between saves, with the leaving record
    // already on disk. Bring that record into this new generation too.
    for (key, row) in &mut copies.rows {
        if !staged_keys.contains(key) {
            let actual = read(&personal::path(root, *key), MAX_JOINER_SAVE_BYTES)?
                .ok_or("A joiner's record is missing from this save.")?;
            row.previous = Some(sha256(&actual));
            row.automatic = actual;
        }
    }
    if copies.rows.is_empty() && !auto.join(COPIES).try_exists().map_err(|e| e.to_string())? {
        return Ok(());
    }
    if copies.rows.len() > eligibility::SAVED_RECORDS_LIMIT
        || bincode::serialized_size(&copies).map_err(|e| e.to_string())? > LIMIT - 32
    {
        return Err("Too many joiner records for a recoverable autosave.".into());
    }
    let mut bytes = vec![0; 32];
    bincode::serialize_into(&mut bytes, &copies).map_err(|e| e.to_string())?;
    let hash = sha256(&bytes[32..]);
    bytes[..32].copy_from_slice(&hash);
    write_private(&auto.join(COPIES), &bytes)
}

/// Validate against the actual installed authority and the selected world's
/// quest scope before changing any record. No path is taken from the file.
fn validate(
    key: Key,
    target: Option<&[u8]>,
    proof: Option<&personal::Proof>,
    scope: Option<crate::progression::GameplayId>,
) -> Result<(), String> {
    let participant = proof.filter(|p| p.has_participant(key));
    let Some(bytes) = target else {
        return if participant.is_none() {
            Ok(())
        } else {
            Err("Missing transferred player record.".into())
        };
    };
    let save = JoinerSave::decode(bytes)?;
    let Some(bound) = save.personal else {
        return if participant.is_none() {
            Ok(())
        } else {
            Err("Unbound transferred player record.".into())
        };
    };
    let valid = match &bound.binding {
        GameplayBinding::Imported(binding) => {
            participant.is_some_and(|p| p.binding(key) == *binding)
        }
        GameplayBinding::WorldLocal {
            scope: assigned,
            player: WorldPlayer::Npub(player),
        } => participant.is_none() && key == *player && scope == Some(*assigned),
        _ => false,
    };
    if !valid {
        return Err("A joiner record belongs to a different player or world.".into());
    }
    Ok(())
}

/// Called only when selecting a generation to open, or explicitly discarding
/// an autosave. Routine joins and disconnect writes must never rewind a player.
pub(crate) fn select(root: &Path, commit: Commit) -> Result<(), String> {
    let auto = root.join("autosave");
    let Some(copies) = load(&auto)? else {
        return Ok(());
    };
    if copies.rows.is_empty()
        || !auto
            .join("world.dat")
            .try_exists()
            .map_err(|e| e.to_string())?
    {
        return Ok(());
    }
    let automatic = commit == Commit::Autosave;
    let manual = world_bytes(root)?;
    if manual.as_deref().map(sha256) != copies.manual {
        // A dedicated server writes a newer manual world but keeps the
        // old autosave. Never rewind those records from that older copy.
        if !automatic && manual.is_some() && !crate::world_open::autosave_is_newer(root) {
            return Ok(());
        }
        return Err("The joiner records do not match the manual save.".into());
    }
    let selected = if automatic {
        world_bytes(&auto)?
    } else {
        manual
    };
    if automatic && selected.as_deref().map(sha256) != Some(copies.automatic) {
        return Err("The joiner records do not match the selected save.".into());
    }
    crate::handover::live::authority::open_guard(root).map_err(|e| e.0.to_string())?;
    save_fence::check(root)?;
    let joiners = root.join("joiners");
    directory(&joiners)?;
    let proof = personal::proof(root)?;
    let scope = selected
        .as_deref()
        .map(crate::save::read_world_save)
        .transpose()
        .map_err(|e| e.to_string())?
        .and_then(|save| save.quest_world.map(|q| q.scope));
    let mut edits = Vec::new();
    for (key, row) in &copies.rows {
        let path = personal::path(root, *key);
        let current = read(&path, MAX_JOINER_SAVE_BYTES)?;
        let target = if automatic {
            Some(row.automatic.as_slice())
        } else {
            row.manual.as_deref()
        };
        validate(*key, target, proof.as_ref(), scope)?;
        if current.as_deref() == target {
            continue;
        }
        if current != row.manual && current.as_ref() != Some(&row.automatic) {
            // Only the exact staged replacement can explain finding the
            // previous autosave's bytes instead of one of the two choices.
            let stage = root.join(STAGED_JOINERS);
            if current.as_deref().map(sha256) != row.previous
                || !directory(&stage)?
                || read(
                    &stage.join(path.file_name().ok_or("Invalid joiner path.")?),
                    MAX_JOINER_SAVE_BYTES,
                )?
                .as_ref()
                    != Some(&row.automatic)
            {
                return Err(
                    "A joiner record has changed independently. Both saves have been kept.".into(),
                );
            }
        }
        edits.push((path, target));
    }
    if edits.is_empty() {
        return Ok(());
    }
    personal::ensure_directory(&joiners)?;
    #[cfg(test)]
    let mut restored = 0;
    for (path, target) in edits {
        match target {
            Some(bytes) => write_private(&path, bytes)?,
            None => {
                save_fence::commit(&path, || fs::remove_file(&path).map_err(|e| e.to_string()))?
            }
        }
        #[cfg(test)]
        {
            restored += 1;
            super::cut(super::Cut::DuringRestore(restored))?;
        }
    }
    fsync::sync_dir(&joiners)
        .and_then(|_| fsync::sync_dir(root))
        .map_err(|e| e.to_string())
}
