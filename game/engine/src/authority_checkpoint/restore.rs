//! `GameServer::restore_from_checkpoint`, in the contract's order: the schema
//! field, the seal, the remaining versions, the config binding, then the digest of
//! every bound record as it lies on disk, walking the manifest's tree of records. Only
//! then does the load run, so a record that doesn't match is refused before anything
//! has parsed it. The load writes nothing: the recoveries of a normal open don't run
//! (`world_open::open_bound_world`). Then the layout, the volatile sections and a last
//! check that it all encodes back to the same bytes.

use super::codec::{Malformed, Reader};
use super::manifest::Entry;
use super::volatile::Volatile;
use super::{volatile, AuthorityConfig, Header, RestoreError, AFTER_VERSIONS, HEADER_BYTES, MAX_CHECKPOINT_BYTES, SEAL_BYTES};
use crate::server::GameServer;

impl From<Malformed> for RestoreError {
    fn from(why: Malformed) -> Self {
        RestoreError::InvalidCheckpoint(why.0.to_string())
    }
}

/// The world folder's name, as the load path addresses a world by name under
/// the worlds root. A folder elsewhere is the caller's mistake, not a bad
/// checkpoint.
fn world_name(world_dir: &std::path::Path) -> Result<String, RestoreError> {
    let name = world_dir
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| RestoreError::Fault(format!("{} names no world", world_dir.display())))?;
    if crate::save::world_dir(name) != world_dir {
        return Err(RestoreError::Fault(format!("{} is outside the worlds root", world_dir.display())));
    }
    Ok(name.to_string())
}

/// The section a chunk record's key names: `c` and three little-endian `i32`s.
fn chunk_key(key: &[u8]) -> Option<(i32, i32, i32)> {
    if key.len() != 13 || key[0] != b'c' {
        return None;
    }
    let at = |i: usize| i32::from_le_bytes([key[i], key[i + 1], key[i + 2], key[i + 3]]);
    Some((at(1), at(5), at(9)))
}

/// Everything between the header and the seal, read and range-checked. The one
/// reader of these bytes, used by `restore` and by `checkpoint` on its own output.
/// The manifest is what the section lists, its tree not yet walked, and the state that
/// lies in records isn't in yet (`Volatile::take_state`).
pub(super) fn decode_body(body: &[u8], tick: u64) -> Result<(Volatile, Vec<Entry>), Malformed> {
    let mut body = Reader::new(body);
    let restored = volatile::read(&mut body)?;
    restored.validate()?;
    if restored.tick_counter() != tick {
        return Err(Malformed("the header and the clock name different ticks"));
    }
    let manifest = super::manifest::read(&mut body)?;
    if !body.is_empty() {
        return Err(Malformed("bytes left over after the manifest"));
    }
    Ok((restored, manifest))
}

impl GameServer {
    /// Restore an authority from `checkpoint` and the records in `world_dir`,
    /// which must be the ones written by the save just before it. The errors
    /// map onto the contract's codes (`RestoreError`). Not wired into
    /// `--keep-world` yet: this is the API. BRIDGE (carrier narrow fix, note
    /// 21) until the save-cut lane: `checkpoint` refuses a joined seat with an
    /// open exchange (`open_joined_exchange`), so a stale raw bag is never
    /// written; restore itself compares against `canonical_form`, which is
    /// not gated, so an image written before that gate still restores; restored seats are still not parked (a body awaiting reattach
    /// is still simulated).
    ///
    /// What comes back holds the restored state and every other digest section
    /// as a fresh load left it (Spec 01 §4.1.5 has the ledger). A joiner in it
    /// has a body and no connection state: it must re-attach before it acts.
    pub(crate) fn restore_from_checkpoint(
        config: &AuthorityConfig,
        checkpoint: &[u8],
        world_dir: &std::path::Path,
    ) -> Result<Self, RestoreError> {
        super::check_schema(checkpoint)?;
        if checkpoint.len() > MAX_CHECKPOINT_BYTES {
            return Err(RestoreError::InvalidCheckpoint(format!("{} bytes is over the cap", checkpoint.len())));
        }
        let header = Header::read(checkpoint)?;
        // The seal before the versions, so that damage to a version field reads
        // as damage.
        super::check_seal(checkpoint)?;
        header.check_versions()?;
        header.check_config(config)?;

        let (mut restored, top) = decode_body(&checkpoint[HEADER_BYTES..checkpoint.len() - SEAL_BYTES], header.tick)?;

        let name = world_name(world_dir)?;
        if crate::world_open::is_new_world(&name).map_err(RestoreError::Fault)? {
            return Err(RestoreError::InvalidCheckpoint(format!("world '{name}' holds no saved records")));
        }
        let manifest = super::records::walk(&top, world_dir)?;
        let state = super::manifest::verify_stored(&manifest, world_dir)?;
        restored.take_state(&state)?;
        refuse_a_bound_world_dat_that_isnt_the_state(world_dir, header.tick)?;
        refuse_a_pending_role_cut(world_dir)?;
        let seed = u32::try_from(config.seed).map_err(|_| RestoreError::InvalidConfig("a seed past u32".into()))?;
        let mut server = GameServer::new(0, name, seed);
        // The world holds what its records and layout say, so the load generates
        // nothing: a column generated here could add to a table the manifest binds,
        // and a good checkpoint would read as a mismatch.
        server.render_distance = 0;
        server.initial_load_restoring().map_err(RestoreError::Fault)?;
        if server.world.generator.version() != config.worldgen_version {
            return Err(RestoreError::InvalidConfig(format!(
                "the world's generator is v{}, the config's v{}",
                server.world.generator.version(),
                config.worldgen_version
            )));
        }
        // The shell's secret, which the header's key id just vouched for. The
        // play mode comes back with the volatile sections.
        server.pop_secret = config.pop_secret;
        server.difficulty = config.difficulty;

        // The load holds every chunk file in the folder, bound or not. A file the manifest
        // doesn't name is stale: the run saved no chunk for that section because it was
        // empty, or never held it, and left an older file in the folder. Keeping it would
        // put its blocks into a section the run held empty and refuse a good root.
        let bound: ahash::AHashSet<(i32, i32, i32)> = manifest.iter().filter_map(|(key, _)| chunk_key(key)).collect();
        // [D] (S3, review of C3r, 2026-11-19) — the load presettled each Plan build against every chunk file in
        // the folder, bound or not. Undo that, drop the sections the checkpoint does not bind, put the layout's
        // empty ones back, and reconcile once: from the saved lock, over the blocks that remain. A paid plank
        // in an unbound older file would otherwise have its unit debited and then be removed with its file.
        crate::plan::unpresettle(&mut server.world);
        server.world.retain_sections(|key| bound.contains(key));
        restored.apply_layout(&mut server);
        // Tier 3 S9-2 (M9) — the Works are reconciled here, against the pruned layout, before the presettle: a
        // Foundation Stone in an unbound older file holds no Work. A good checkpoint reconciles to nothing.
        crate::works::save::reconcile(&mut server.world);
        server.world.defer_works_reconcile = false;
        crate::plan::presettle_on_restore(&mut server.world);
        let found = super::manifest::entries(&server).map_err(RestoreError::Fault)?;
        // The state records have been checked as they lie, and what they restore is
        // checked by the last comparison below.
        let loaded: Vec<_> = manifest.into_iter().filter(|(key, _)| !super::records::is_state_key(key)).collect();
        if let Some(why) = super::manifest::first_mismatch(&loaded, &found) {
            return Err(RestoreError::InvalidCheckpoint(format!("the stored records and the manifest disagree: {why}")));
        }
        let deaths = restored.take_deaths();
        restored.apply(&mut server);
        super::deaths::apply(&deaths, &mut server).map_err(RestoreError::InvalidCheckpoint)?;
        reload_sidecars(&mut server);

        // Every field this module carries is back, and the server is the one the
        // header binds, if all of it after the version numbers (which may be an
        // older build's) comes out the same. A difference means the input wasn't
        // in canonical form: a `-0.0`, say, which decodes and passes the seal, or
        // a play mode the binding doesn't name.
        // That includes the manifest's form: the only one a module writes is the tree.
        // The canonical form, not a fresh capture: the carrier gate refuses
        // only a new image (`open_joined_exchange`), never one already held
        // (an older build's, with a Plan in a joined seat, still restores).
        #[cfg(test)]
        let again = if top.iter().any(|(key, _)| key.first() != Some(&super::records::MANIFEST)) {
            server.canonical_form_inline()
        } else {
            server.canonical_form()
        };
        #[cfg(not(test))]
        let again = server.canonical_form();
        let again = again.map_err(|e| RestoreError::Fault(format!("{e:?}")))?;
        let bound_part = |bytes: &[u8]| bytes[AFTER_VERSIONS..bytes.len() - SEAL_BYTES].to_vec();
        if bound_part(&again) != bound_part(checkpoint) {
            return Err(RestoreError::InvalidCheckpoint("the bytes aren't this module's canonical form".into()));
        }
        Ok(server)
    }
}

/// The bound `world.dat` matches its digest. It still isn't this checkpoint's state if
/// this build only part-decodes it (the rest would be defaults), or if it holds another
/// tick's clock: a checkpoint taken after its persist has digests that can all match
/// while the tables are stale. A save with no clock is older than the field, and says
/// nothing either way.
fn refuse_a_bound_world_dat_that_isnt_the_state(world_dir: &std::path::Path, tick: u64) -> Result<(), RestoreError> {
    let stored = std::fs::read(world_dir.join("world.dat"))
        .map_err(|e| RestoreError::Fault(format!("world.dat can't be read ({e})")))?;
    let (save, partial) = crate::save::read_world_save_reporting(&stored)
        .map_err(|e| RestoreError::InvalidCheckpoint(format!("the bound world.dat doesn't read: {e}")))?;
    if partial {
        return Err(RestoreError::InvalidCheckpoint("the bound world.dat only partly decodes".into()));
    }
    match save.clock() {
        Some(clock) if clock.tick_counter != tick => Err(RestoreError::InvalidCheckpoint(format!(
            "the stored records are of tick {}, and the checkpoint of tick {tick}",
            clock.tick_counter
        ))),
        _ => Ok(()),
    }
}

/// A server with no local players makes a handover's role cut at its first load,
/// so a checkpoint's folder has already made it. One that hasn't (the wrong folder,
/// a copy from before the cut) would make it inside `initial_load`, an irreversible
/// change of authority, before the manifest is read.
fn refuse_a_pending_role_cut(world_dir: &std::path::Path) -> Result<(), RestoreError> {
    use crate::handover::live::personal_adapter::{proof, role_cut_pending};
    if proof(world_dir).map_err(RestoreError::Fault)?.is_some() && role_cut_pending(world_dir).map_err(RestoreError::Fault)? {
        return Err(RestoreError::Fault(format!("{} hasn't made its role cut", world_dir.display())));
    }
    Ok(())
}

/// What a joiner's sidecar holds and the checkpoint doesn't: its bound personal
/// record and its obligation history. A joiner with a sidecar isn't saved again
/// until it re-attaches, since that file also holds what it owes.
fn reload_sidecars(server: &mut GameServer) {
    for i in 0..server.players.len() {
        let sp = &server.players[i];
        if !sp.server_simulated || !sp.is_in_world() || sp.verified_pubkey.is_none() {
            continue;
        }
        if let Some(saved) = server.load_joiner_unsettled(i) {
            saved.restore_session(&mut server.players[i]);
        }
        let now = server.tick_counter;
        server.players[i].gameplay_clock.restore(now);
    }
}
