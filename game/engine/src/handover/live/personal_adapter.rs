//! Identity-selected personal bootstrap and mutable saves. Frozen members are
//! used once; a complete current v3 always wins and corruption never replays
//! the seed. Gameplay starts only after file and directory durability succeeds.
use super::eligibility::Refusal;
use crate::handover::{
    certificate::Core,
    durable::{MarkerKind, MarkerStore},
    manifest::{Manifest, MemberKind},
};
use crate::joiner_save::{BoundPersonal, JoinerSave, PersonalBinding};
use std::{fs, io::Write, path::Path};

#[cfg(test)]
#[derive(Clone, Copy)]
pub(crate) struct TestRestorePosition {
    pub local: Option<[f32; 3]>,
    pub spawn: [f32; 3],
}

#[cfg(test)]
thread_local! {
    static TEST_RESTORE_POSITION: std::cell::Cell<Option<TestRestorePosition>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
pub(crate) fn take_test_restore_position() -> Option<TestRestorePosition> {
    TEST_RESTORE_POSITION.with(|position| position.take())
}

pub(crate) struct Proof {
    pub core: Core,
    manifest: Manifest,
    retained: bool,
    retained_copy: Option<crate::handover::Id>,
}

pub(crate) fn read_regular(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let before = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !before.is_file() || before.len() > limit {
        return Err("unsafe or oversized personal file".into());
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path).map_err(|e| e.to_string())?;
    let after = file.metadata().map_err(|e| e.to_string())?;
    if !after.is_file() {
        return Err("personal file type changed".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if before.dev() != after.dev() || before.ino() != after.ino() {
            return Err("personal file changed".into());
        }
    }
    crate::save::read_bounded(file, limit)
}

/// Keep slice 2b — does this folder still show what a role cut clears: a local
/// recovery snapshot, or a selected local record in `world.dat`? The same test
/// `claim_selected_personal` makes, read from the disk, so that a restore can
/// refuse before its load would make the cut. Writes nothing.
pub(crate) fn role_cut_pending(world: &Path) -> Result<bool, String> {
    if !matches!(fs::symlink_metadata(world.join("autosave")), Err(e) if e.kind() == std::io::ErrorKind::NotFound) {
        return Ok(true);
    }
    let file = match fs::File::open(world.join("world.dat")) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.to_string()),
    };
    let bytes = crate::save::read_bounded(file, crate::handover::checkpoint::WORLD_DATA_BYTES as u64)?;
    Ok(crate::save::read_world_save(&bytes).map_err(|e| e.to_string())?.local_personal.is_some())
}

pub(crate) fn proof(world: &Path) -> Result<Option<Proof>, String> {
    super::authority::open_guard(world).map_err(|r| r.0.to_string())?;
    if let Some(info) = super::retained::read(world).map_err(|e| e.to_string())? {
        let copy = info.retirement.retained_copy();
        return Ok(Some(Proof { core: info.core().clone(), manifest: info.manifest, retained: true, retained_copy: Some(copy) }));
    }
    let directory = world.join("handover");
    let entries = match fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let mut transfer = None;
    for (seen, entry) in entries.enumerate() {
        if seen >= 256 {
            return Err("too many handover records".into());
        }
        let name = entry.map_err(|e| e.to_string())?.file_name();
        let Some(name) = name.to_str() else {
            return Err("unrecognised handover record".into());
        };
        if let Some(id) = name
            .strip_prefix("activated-")
            .and_then(|s| s.strip_suffix(".dat"))
        {
            let bytes = hex::decode(id).map_err(|_| "invalid activation name")?;
            let id: [u8; 16] = bytes.try_into().map_err(|_| "invalid activation name")?;
            if transfer.replace(id).is_some() {
                return Err("ambiguous personal activation".into());
            }
        }
    }
    let Some(transfer) = transfer else {
        return Ok(None);
    };
    let store = MarkerStore::open_existing(directory.clone()).map_err(|e| e.to_string())?;
    let activated = store
        .read(MarkerKind::Activated, transfer)
        .map_err(|e| e.to_string())?
        .ok_or("missing activation")?;
    let receipt = store
        .read(MarkerKind::Prepared, transfer)
        .map_err(|e| e.to_string())?;
    let core = crate::handover::phase::activated_core(
        &activated,
        transfer,
        receipt.as_deref().map(Vec::as_slice),
    )
    .map_err(|e| e.to_string())?;
    let bytes = read_regular(
        &directory.join("personal-manifest.dat"),
        crate::handover::manifest::MANIFEST_LIMIT as u64,
    )?;
    let manifest = Manifest::decode(&bytes).map_err(|e| e.to_string())?;
    if manifest.digest().map_err(|e| e.to_string())? != core.manifest
        || manifest.lineage != core.lineage
        || manifest.generation != core.generation
        || manifest.transfer != core.transfer
        || manifest.world != core.snapshot_world
        || manifest.source != core.source_persona
        || manifest.receiver != core.successor_persona
    {
        return Err("personal manifest differs from activated authority".into());
    }
    Ok(Some(Proof { core, manifest, retained: false, retained_copy: None }))
}

impl Proof {
    /// Only the archive's checked offer/manifest can prepare this inactive
    /// copy. Gameplay instead reads its final signed retained provenance.
    pub(super) fn retained_checkpoint(admitted: &crate::handover::checkpoint::AdmittedManifest, copy: crate::handover::Id) -> Self {
        Self { core: admitted.core().clone(), manifest: admitted.manifest().clone(), retained: true, retained_copy: Some(copy) }
    }
    pub(crate) fn is_retained(&self) -> bool { self.retained }
    pub(crate) fn local_owner(&self) -> [u8; 32] {
        if self.retained { self.core.source_persona } else { self.core.successor_persona }
    }
    pub(super) fn manifest(&self) -> &Manifest { &self.manifest }
    /// A visible activation/copy release is not sufficient after an uncertain
    /// directory sync. Retry the selected proof and its directory before play.
    pub(crate) fn confirm_authority_durable(&self, world: &Path) -> Result<(), String> {
        let directory = super::authority::dir(world);
        let name = if self.retained {
            format!("retained-copy-{}.dat", hex::encode(self.retained_copy.ok_or("missing retained copy identity")?))
        } else { format!("activated-{}.dat", hex::encode(self.core.transfer)) };
        crate::fsync::sync_regular(&directory.join(name)).map_err(|e| e.to_string())?;
        crate::fsync::sync_regular(&directory.join("personal-manifest.dat")).map_err(|e| e.to_string())?;
        crate::fsync::sync_dir(&directory).map_err(|e| e.to_string())?;
        crate::fsync::sync_dir(world).map_err(|e| e.to_string())?;
        if let Some(parent) = world.parent() { crate::fsync::sync_dir(parent).map_err(|e| e.to_string())?; }
        Ok(())
    }
    pub(crate) fn binding(&self, participant: [u8; 32]) -> PersonalBinding {
        PersonalBinding {
            context: crate::handover::personal::RecordContext {
                participant,
                lineage: self.core.lineage,
                generation: self.core.generation,
                transfer: self.core.transfer,
            },
            manifest: self.core.manifest,
            core: self.core.digest(),
        }
    }
    pub(crate) fn has_participant(&self, key: [u8; 32]) -> bool {
        self.manifest
            .agreements
            .iter()
            .any(|a| a.participant == key)
    }
}

pub(crate) fn path(world: &Path, key: [u8; 32]) -> std::path::PathBuf {
    world.join("joiners").join(format!(
        "{}.dat",
        crate::hosted_server::pubkey_to_npub(&key)
    ))
}

/// No manifested identity means no imported donation. A manifested identity
/// with a missing or malformed record refuses, rather than receiving a kit.
pub(crate) fn load_or_bootstrap(
    world: &Path,
    key: [u8; 32],
    proof: &Proof,
) -> Result<Option<JoinerSave>, String> {
    let Some((save, bootstrapped)) = read_personal(world, key, proof)? else {
        return Ok(None);
    };
    if bootstrapped {
        write(world, key, &save)?;
    }
    Ok(Some(save))
}

/// The saved host's entry into a handed-over world (`chunk_stream`'s world entry), once
/// the proof and the signer are checked. A selected snapshot that already carries the
/// player wins: its record must be bound to this transfer, and it rewrites the sidecar
/// (the remote canonical mirror), which also repairs a frozen seed left by an entry
/// stopped after its snapshot write. Otherwise [`establish_selected_snapshot`].
pub(crate) fn select_on_open(
    world: &Path,
    selected: &Path,
    key: [u8; 32],
    proof: &Proof,
    snapshot: Option<&mut crate::save::WorldSave>,
) -> Result<JoinerSave, String> {
    if let Some(local) = snapshot.as_deref().and_then(|save| save.local_personal.as_ref()) {
        let saved = JoinerSave::decode(&local.0)?;
        let bound = saved.personal.as_ref().ok_or("selected personal snapshot has no authority binding")?;
        if bound.binding.imported() != Some(&proof.binding(key)) {
            return Err("selected personal snapshot belongs to another player or transfer".into());
        }
        confirm_durable(&selected.join("world.dat"))?;
        // This selected primary/autosave owns the local window and
        // maps together. Refresh its remote canonical mirror only
        // after complete validation, before exposing gameplay.
        write(world, key, &saved)?;
        return Ok(saved);
    }
    establish_selected_snapshot(world, selected, key, proof, snapshot)
}

/// The saved host's first entry into a handed-over world whose selected snapshot has no
/// player yet (`chunk_stream`'s world entry): its record, from the frozen seed if need be,
/// goes into `snapshot`, which is written to `selected`'s `world.dat`.
///
/// The save guard (Spec 02 §8.4): the snapshot is written first, so a `world.dat` the guard
/// refuses leaves the frozen seed sidecar as it was; only then is the seed replaced by the
/// current record. Stopped between the two, the next entry finds the record in the snapshot
/// and writes the sidecar from it.
pub(crate) fn establish_selected_snapshot(
    world: &Path,
    selected: &Path,
    key: [u8; 32],
    proof: &Proof,
    snapshot: Option<&mut crate::save::WorldSave>,
) -> Result<JoinerSave, String> {
    let (saved, bootstrapped) = read_personal(world, key, proof)?
        .ok_or_else(|| "This world's saved player record is missing. Nothing was changed.".to_string())?;
    let snapshot = snapshot.ok_or("imported world has no selected snapshot")?;
    snapshot.local_personal = Some(crate::personal_value::LocalPersonalSave(saved.encode()?));
    write_world_snapshot(world, selected, snapshot)?;
    if bootstrapped {
        write(world, key, &saved)?;
    }
    Ok(saved)
}

/// [`load_or_bootstrap`] and no write: the current record of a seat a frozen seed still
/// stands for is in memory only, and the next ordinary read writes it. For a Keep
/// restore, whose bound sidecar is the seed.
pub(crate) fn load_or_bootstrap_unwritten(
    world: &Path,
    key: [u8; 32],
    proof: &Proof,
) -> Result<Option<JoinerSave>, String> {
    Ok(read_personal(world, key, proof)?.map(|(save, _)| save))
}

/// The participant's record, and whether it was made from the frozen seed just now.
fn read_personal(
    world: &Path,
    key: [u8; 32],
    proof: &Proof,
) -> Result<Option<(JoinerSave, bool)>, String> {
    if !proof.has_participant(key) {
        return Ok(None);
    }
    let target = path(world, key);
    let bytes = read_regular(&target, crate::joiner_save::MAX_JOINER_SAVE_BYTES)?;
    let mut save = JoinerSave::decode(&bytes)?;
    let binding = proof.binding(key);
    if bytes.first().is_some_and(|v| crate::joiner_save::RECORD_VERSIONS.contains(v)) {
        let current = save
            .personal
            .as_ref()
            .ok_or("current personal record has no binding")?;
        if current.binding.imported() != Some(&binding) {
            return Err("current personal record belongs to another transfer".into());
        }
        current.record()?;
        // A previous rename can have landed before directory fsync failed.
        // Presence alone never admits gameplay; retry full durability here.
        confirm_durable(&target)?;
        return Ok(Some((save, false)));
    }
    if !crate::joiner_save::is_seed(&bytes) {
        return Err("unsupported personal checkpoint seed".into());
    }
    let selected = crate::hosted_server::pubkey_to_npub(&key);
    let member = |kind, prefix| {
        proof
            .manifest
            .members
            .iter()
            .find(|m| m.kind == kind && m.path == format!("{prefix}/{selected}.dat"))
    };
    let window =
        member(MemberKind::Sidecar, "joiners").ok_or("missing manifested personal window")?;
    if window.schema != 1
        || window.length != bytes.len() as u64
        || window.digest != crate::handover::hash(&bytes)
    {
        return Err("personal window differs from frozen seed".into());
    }
    let maps = member(MemberKind::Progression, "participants")
        .ok_or("missing manifested personal progress")?;
    let progress = read_regular(
        &world.join(&maps.path),
        crate::handover::personal::RECORD_LIMIT as u64,
    )?;
    if ![1, 2].contains(&maps.schema)
        || crate::handover::personal::PersonalRecord::declared_schema(&progress).map_err(|e| e.to_string())? != maps.schema
        || maps.length != progress.len() as u64
        || maps.digest != crate::handover::hash(&progress)
    {
        return Err("personal progression differs from frozen seed".into());
    }
    let record = crate::handover::personal::PersonalRecord::decode(&progress, &binding.context)
        .map_err(|e| e.to_string())?;
    save.personal = Some(BoundPersonal::new(binding, &record)?);
    Ok(Some((save, true)))
}

pub(crate) fn confirm_durable(target: &Path) -> Result<(), String> {
    crate::fsync::sync_regular(target).map_err(|e| e.to_string())?;
    let directory = target.parent().ok_or("missing personal directory")?;
    crate::fsync::sync_dir(directory).map_err(|e| e.to_string())?;
    crate::fsync::sync_dir(directory.parent().ok_or("missing world directory")?)
        .map_err(|e| e.to_string())
}

/// Detect a remaining live personal authority even after the dedicated role
/// has cleared the local WorldSave field. This is read-only and bounded; a
/// proofless bound record must never become an ordinary bag or lossy export.
pub(crate) fn has_bound_records(world: &Path) -> Result<bool, String> { scan_bound_records(world, true) }
pub(crate) fn has_any_bound_records(world: &Path) -> Result<bool, String> { scan_bound_records(world, false) }
fn scan_bound_records(world: &Path, imported_only: bool) -> Result<bool, String> {
    // A world not opened since a save was cut short can hold its only bound
    // record in the stage (Spec 02 §8.2.1). Reading it here is on the safe side.
    Ok(scan_bound_in(&world.join("joiners"), imported_only)?
        || scan_bound_in(&world.join(crate::joiner_stage::STAGED_JOINERS), imported_only)?)
}
fn scan_bound_in(directory: &Path, imported_only: bool) -> Result<bool, String> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.to_string()),
    };
    for (seen, entry) in entries.enumerate() {
        if seen >= 4096 {
            return Err("too many personal records to verify safely".into());
        }
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        let Some(npub) = name.to_str().and_then(|name| name.strip_suffix(".dat")) else {
            continue;
        };
        if !npub.starts_with("npub1") {
            continue;
        }
        let bytes = read_regular(&entry.path(), crate::joiner_save::MAX_JOINER_SAVE_BYTES)?;
        if bytes.first().is_some_and(|v| crate::joiner_save::RECORD_VERSIONS.contains(v)) && JoinerSave::decode(&bytes)?.personal.is_some_and(|p| !imported_only || p.binding.imported().is_some()) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Generic archives/forks omit proofs and participant files. Keep the complete
/// world directory for backup until a proof-preserving copy format exists.
pub(crate) fn generic_copy_guard(world: &Path) -> Result<(), String> {
    // A save under way has records staged, which would read as a refusal.
    crate::save_busy::wait(world);
    if proof(world)?.is_some() || scan_bound_records(world, false)? {
        return Err("This transferred world cannot use archive/profile export or Fork. Copy the complete world directory to keep its authority and saved players.".into());
    }
    Ok(())
}

/// The bytes of `save`, once every check a personal write makes has passed: an
/// open world, no fence, a world directory that's a real one, the right persona.
pub(crate) fn checked_record(world: &Path, key: [u8; 32], save: &JoinerSave) -> Result<Vec<u8>, String> {
    super::authority::open_guard(world).map_err(|r| r.0.to_string())?;
    crate::save_fence::check(&path(world, key))?;
    match fs::symlink_metadata(world) {
        Ok(m) if m.is_dir() && !m.file_type().is_symlink() => (),
        Ok(_) => return Err("unsafe world directory for personal save".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir_all(world).map_err(|e| e.to_string())?;
            if let Some(parent) = world.parent() {
                crate::fsync::sync_dir(parent).map_err(|e| e.to_string())?;
            }
        }
        Err(e) => return Err(e.to_string()),
    }
    encode_record(key, save)
}

/// A record's bytes, once its identity is checked against `key`. Pure: the checks of the
/// disk are [`checked_record`]'s.
pub(crate) fn encode_record(key: [u8; 32], save: &JoinerSave) -> Result<Vec<u8>, String> {
    let bytes = save.encode()?;
    if save
        .personal
        .as_ref()
        .is_some_and(|p| p.binding.context().participant() != Some(key))
    {
        return Err("personal save identity mismatch".into());
    }
    Ok(bytes)
}

/// `joiners/`, private, and refused if it's anything but a real directory.
pub(crate) fn ensure_directory(directory: &Path) -> Result<(), String> {
    match fs::symlink_metadata(directory) {
        Ok(m) if m.is_dir() && !m.file_type().is_symlink() => Ok(()),
        Ok(_) => Err("unsafe personal directory".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir(directory).map_err(|e| e.to_string())?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(directory, fs::Permissions::from_mode(0o700))
                    .map_err(|e| e.to_string())?;
            }
            Ok(())
        }
        Err(e) => Err(e.to_string()),
    }
}

pub(crate) fn write(world: &Path, key: [u8; 32], save: &JoinerSave) -> Result<(), String> {
    write_observed(world, key, save, &mut crate::handover::durable::NoFault)
}

pub(crate) fn write_observed(
    world: &Path,
    key: [u8; 32],
    save: &JoinerSave,
    observer: &mut impl crate::handover::durable::BoundaryObserver,
) -> Result<(), String> {
    use crate::handover::durable::WriteBoundary;
    let bytes = checked_record(world, key, save)?;
    let target = path(world, key);
    let directory = target.parent().ok_or("missing personal directory")?;
    ensure_directory(directory)?;
    let mut random = [0u8; 16];
    getrandom::fill(&mut random).map_err(|e| e.to_string())?;
    let temp = directory.join(format!(".personal-{}.tmp", hex::encode(random)));
    let result = (|| {
        let mut options = fs::OpenOptions::new();
        options.create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file =
            crate::fsync::open_written(&mut options, &temp).map_err(|e| e.to_string())?;
        file.write_all(&bytes).map_err(|e| e.to_string())?;
        crate::fsync::sync_written(&file).map_err(|e| e.to_string())?;
        observer
            .reached(WriteBoundary::TempSynced)
            .map_err(|e| e.to_string())?;
        crate::save_fence::commit(&target, || {
            fs::rename(&temp, &target).map_err(|e| e.to_string())
        })?;
        observer
            .reached(WriteBoundary::Renamed)
            .map_err(|e| e.to_string())?;
        crate::fsync::sync_dir(directory).map_err(|e| e.to_string())?;
        crate::fsync::sync_dir(world).map_err(|e| e.to_string())?;
        observer
            .reached(WriteBoundary::DirectorySynced)
            .map_err(|e| e.to_string())
    })();
    if result.is_err() && fs::remove_file(&temp).is_ok() {
        let _ = crate::fsync::sync_dir(directory);
    }
    result
}

/// Role/baseline changes keep the exact selected world snapshot intact and
/// make its new personal selection durable before exposing gameplay.
///
/// Tier 3 S6a (review 3, finding 1): the snapshot's own keep (field 65) is washed first
/// (`plan_keep_save::wash_at_rest`), and replaced by the washed field only when the wash dropped
/// something, as an asleep world carries it. So a returning player's selection, which writes back the
/// world's loaded snapshot with only `local_personal` changed, never writes an unchecked kept body.
pub(crate) fn write_world_snapshot(
    world: &Path,
    selected: &Path,
    snapshot: &mut crate::save::WorldSave,
) -> Result<(), String> {
    super::authority::open_guard(world).map_err(|r| r.0.to_string())?;
    let mut keep = snapshot.plan_keep.clone();
    if crate::plan_keep_save::wash_at_rest(&mut keep) {
        snapshot.plan_keep = keep;
    }
    crate::works::library_shelf::save::wash_at_rest(&mut snapshot.library_shelves, &snapshot.plan_keep);
    let bytes = crate::save_format::encode_world_save(snapshot)?;
    // The save guard (Spec 02 §8.4, the save guard): never replace a world.dat with one its opener refuses.
    crate::save_format::check_world_dat_size(&bytes)?;
    crate::save::write_atomic(&selected.join("world.dat"), &bytes)?;
    crate::fsync::sync_dir(selected).map_err(|e| e.to_string())?;
    crate::fsync::sync_dir(world).map_err(|e| e.to_string())
}

/// Park an autosave after the real server world has durably become primary.
/// Even a future-dated recovery copy must never regain the old local role.
fn park_local_autosave(world: &Path) -> Result<(), String> {
    let from = world.join("autosave");
    match fs::symlink_metadata(&from) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Ok(m) if m.is_dir() && !m.file_type().is_symlink() => (),
        _ => return Err("unsafe local recovery snapshot".into()),
    }
    let mut random = [0; 16];
    getrandom::fill(&mut random).map_err(|e| e.to_string())?;
    let to = world.join(format!("autosave-kept-remote-{}", hex::encode(random)));
    crate::save_fence::commit(&from, || fs::rename(&from, &to).map_err(|e| e.to_string()))?;
    crate::fsync::sync_dir(world).map_err(|e| e.to_string())
}

impl crate::server::GameServer {
    pub(crate) fn claim_remote_personal(
        &mut self,
        key: [u8; 32],
        proof: &Proof,
    ) -> Result<(), String> {
        if key != proof.local_owner() { return Ok(()); }
        self.claim_selected_personal(key, crate::progression::GameplayBinding::Imported(proof.binding(key)))
    }
    pub(crate) fn claim_remote_world_local(&mut self, key: [u8; 32], local_players: usize) -> Result<(), String> {
        let Some(snapshot) = &self.selected_local_personal else { return Ok(()); };
        let selected = JoinerSave::decode(&snapshot.0)?;
        let binding = &selected.personal.as_ref().ok_or("selected personal snapshot has no binding")?.binding;
        let crate::progression::GameplayBinding::WorldLocal { scope, player: crate::progression::WorldPlayer::Npub(owner) } = binding else { return Ok(()); };
        if *owner != key { return Ok(()); }
        if local_players > 0 { return Err("This player is already playing locally here.".into()); }
        if Some(*scope) != self.world.quest_scope { return Err("selected local gameplay scope differs".into()); }
        self.claim_selected_personal(key, binding.clone())
    }
    fn claim_selected_personal(&mut self, key: [u8; 32], expected: crate::progression::GameplayBinding) -> Result<(), String> {
        self.refuse_pending_gameplay_cut()?;
        let world = crate::save::world_dir(&self.world_name);
        if self.selected_local_personal.is_none()
            && matches!(fs::symlink_metadata(world.join("autosave")), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
        {
            // Routine reconnect, or retry after a visible role cut: confirm
            // the primary/park rename instead of saving the whole world.
            crate::fsync::sync_regular(&world.join("world.dat")).map_err(|e| e.to_string())?;
            crate::fsync::sync_dir(&world).map_err(|e| e.to_string())?;
            return Ok(());
        }
        if let Some(local) = &self.selected_local_personal {
            if self.departures.waiting(key)
                || self.players.iter().any(|sp| sp.is_in_world() && sp.server_simulated && sp.verified_pubkey == Some(key))
            {
                return Err("This player's local and remote records conflict. The previous save has been kept.".into());
            }
            let saved = JoinerSave::decode(&local.0)?;
            if saved
                .personal
                .as_ref()
                .is_none_or(|p| p.binding != expected)
            {
                return Err("selected local personal authority differs".into());
            }
            write(&world, key, &saved)?;
        }
        // This commits the actual live server world and other players, never
        // an old decoded primary. Its explicit None selects remote personal
        // authority; the canonical record was made durable before this cut.
        self.try_save_selected(None)?;
        // A role cut is rarer than a save: prove the newly written chunk
        // contents as well as the primary record before remote gameplay.
        for ((cx, cy, cz), chunk) in self.world.persistable_chunks() {
            if !chunk.is_empty() {
                crate::fsync::sync_regular(
                    &world.join("chunks").join(format!("{cx}_{cy}_{cz}.chunk")),
                )
                .map_err(|e| e.to_string())?;
            }
        }
        if world.join("chunks").is_dir() {
            crate::fsync::sync_dir(&world.join("chunks")).map_err(|e| e.to_string())?;
        }
        crate::fsync::sync_regular(&world.join("world.dat")).map_err(|e| e.to_string())?;
        crate::fsync::sync_dir(&world).map_err(|e| e.to_string())?;
        park_local_autosave(&world)?;
        self.selected_local_personal = None;
        Ok(())
    }
}

pub(crate) fn install(
    save: &JoinerSave,
    slot: &mut crate::player_slot::PlayerSlot,
) -> Result<crate::progression::GameplayBinding, String> {
    let personal = save
        .personal
        .as_ref()
        .ok_or("missing current personal state")?;
    let record = personal.record()?;
    let window = save.window()?;
    slot.inventory = window.inv;
    slot.armour_slots = window.armour;
    slot.offhand = window.offhand;
    slot.crafting_ui.cursor_item = window.cursor;
    slot.crafting_ui.grid = window.grid;
    slot.crafting_ui.open = false;
    fn resolve(stack: &mut crate::item::ItemStack) {
        if let crate::item::Item::Plan(body) = &mut stack.item
            && let Some(marker) = body.marker
            && let Some(resolved) = crate::plan_store::resolve(marker)
        {
            let developed = |p: &crate::plan::PlanData| {
                matches!(p.develop_state, crate::plan::DevelopState::Developed)
            };
            if developed(body) == developed(&resolved) {
                **body = resolved;
            }
        }
    }
    for i in 0..36 {
        if let Some(mut stack) = slot.inventory.slot(i).cloned() {
            resolve(&mut stack);
            slot.inventory.set_slot(i, Some(stack));
        }
    }
    for stack in slot
        .crafting_ui
        .cursor_item
        .iter_mut()
        .chain(slot.crafting_ui.grid.iter_mut().flatten().flatten())
        .chain(slot.offhand.iter_mut())
    {
        resolve(stack);
    }
    slot.combat.health = save.health;
    slot.combat.hunger = save.hunger;
    slot.combat.dead = save.health <= 0.0;
    // Observe the borrowed position inputs for the native menu-reopen check.
    #[cfg(test)]
    TEST_RESTORE_POSITION.with(|position| position.set(Some(TestRestorePosition {
        local: record.local.map(|local| local.pos),
        spawn: save.spawn,
    })));
    slot.spawn_pos = glam::Vec3::from_array(save.spawn);
    slot.player.velocity = glam::Vec3::ZERO;
    slot.player.reset_fall();
    slot.let_go_grapple(); // Tier 3 S8g: this lets go of a grapple rope (and drops a pending press).
    slot.player.pos = record
        .local
        .map_or(slot.spawn_pos, |l| glam::Vec3::from_array(l.pos));
    if let Some(local) = record.local {
        slot.camera.yaw = local.yaw;
        slot.camera.pitch = local.pitch;
        slot.hotbar_slot = local.hotbar as usize;
        slot.inventory.set_locked_from(
            &(0..36)
                .filter(|i| local.locks & (1 << i) != 0)
                .collect::<Vec<u32>>(),
        );
    }
    record.install_progression(slot);
    slot.personal_binding = Some(personal.binding.clone());
    Ok(personal.binding.clone())
}

pub(crate) fn preflight(
    seed: &[u8],
    progress: &[u8],
    context: crate::handover::personal::RecordContext,
) -> Result<(), Refusal> {
    let result = (|| -> Result<(), String> {
        if !crate::joiner_save::is_seed(seed) { return Err("personal transfer needs an immutable seed".into()); }
        let mut save = JoinerSave::decode(seed)?;
        let record = crate::handover::personal::PersonalRecord::decode(progress, &context)
            .map_err(|e| e.to_string())?;
        save.personal = Some(BoundPersonal::new(
            PersonalBinding {
                context,
                manifest: [1; 32],
                core: [1; 32],
            },
            &record,
        )?);
        save.encode()?;
        crate::personal_sync::snapshot(save.personal.as_ref().unwrap(), [1; 16], 0, 1, 1)?;
        Ok(())
    })();
    result.map_err(|_| Refusal("A player's complete inventory and progress is too large or malformed to move. Nothing was changed."))
}

impl crate::GameState {
    pub(crate) fn preflight_personal_local(&self) -> Result<(), String> {
        self.guard_gameplay_preparation_write()?;
        let Some(binding) = &self.local_personal else {
            return Ok(());
        };
        if binding.context().participant().is_some_and(|key| self.handover_signed_in() != Some(key)) {
            return Err(
                "Sign in as this world's saved player before saving. Nothing was changed.".into(),
            );
        }
        let slot = self.players.first().ok_or("missing personal player")?;
        super::capture::remember_local0_plans(slot)?;
        crate::joiner_save::capture_local(slot)?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "personal_adapter_tests.rs"]
pub(crate) mod tests;
