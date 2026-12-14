//! Native-only world export / import helpers.
//!
//! These functions bridge the cross-platform `world_archive` tar+gzip format to
//! on-disk world folders managed by `save.rs`.  They compile only on native
//! targets because they use `std::fs` directly.
//!
//! API surface:
//!   - [`export_world_native`] — pack a worlds/<name>/ folder into `.axeworld` bytes.
//!   - [`import_world_native`] — unpack `.axeworld` bytes into a new worlds/<…>/ folder.

#[cfg(not(target_arch = "wasm32"))]
use crate::save::{
    exhibit_image_path, load_world, load_world_meta, reserve_world_folder, sanitize_image_ref,
    slugify_folder_name, worlds_root, write_world_folder, WorldMeta, WorldSave,
};
#[cfg(not(target_arch = "wasm32"))]
use crate::world::World;
#[cfg(not(target_arch = "wasm32"))]
use crate::world_archive::{
    pack_world_for_export, unpack_world_for_import, ExhibitImage,
};

/// Read an exported world's exhibit images off disk (`worlds/<name>/exhibits/<ref>`)
/// so they travel inside the `.axeworld` archive (the gallery fix, build spec §2.3).
/// Dedupes by ref (several exhibits may reuse one image) and silently skips refs
/// that don't resolve to a readable file.
#[cfg(not(target_arch = "wasm32"))]
fn read_exhibit_images_from_disk(name: &str, save: &WorldSave) -> Vec<ExhibitImage> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for ex in &save.exhibits {
        let safe = sanitize_image_ref(&ex.image_ref);
        if safe.is_empty() || !seen.insert(safe.clone()) {
            continue;
        }
        if let Ok(bytes) = std::fs::read(exhibit_image_path(name, &safe)) {
            out.push(ExhibitImage { image_ref: safe, bytes });
        }
    }
    out
}

/// Pack a saved world folder into a `.axeworld` byte blob.
///
/// The world is loaded from `worlds/<name>/` via the normal `load_world` /
/// `load_world_meta` path and then passed to `world_archive::pack_world`, which
/// produces the same tar+gzip format used by the WASM client.
///
/// The returned bytes can be written directly to a file or transmitted across
/// the network; the format is byte-identical to what the browser export path
/// produces, so files round-trip freely between web and native builds.
#[cfg(not(target_arch = "wasm32"))]
pub fn export_world_native(name: &str) -> Result<Vec<u8>, String> {
    crate::handover::live::personal_adapter::generic_copy_guard(&crate::save::world_dir(name))?;
    // Not while another process has it open and is changing it.
    let _open = crate::world_session::open(&crate::save::world_dir(name))?;
    let meta = load_world_meta(name);
    let mut scratch = World::new();
    // A world whose only save is an automatic one is packed from that.
    let dir = crate::save::world_dir(name);
    let only_autosave = crate::save::world_record_in(&dir).is_some_and(|record| record.parent() != Some(dir.as_path()));
    let (save, _loaded_chunks) = if only_autosave {
        crate::save::load_autosave(name, &mut scratch)?
    } else {
        load_world(name, &mut scratch)?
    };
    let images = read_exhibit_images_from_disk(name, &save);
    // Every caller shares the result (Save-As, world-transfer folder, replay
    // snapshot, publish), so the host-only PoP secret is stripped (Spec 06 §2.2).
    pack_world_for_export(&meta, save, &scratch, &images)
}

/// Both callers have exclusively reserved this directory. Only this import may clean it up.
#[cfg(not(target_arch = "wasm32"))]
fn write_unpacked_world(
    final_name: &str,
    meta: WorldMeta,
    save: &WorldSave,
    world: &World,
    images: &[ExhibitImage],
) -> Result<(), String> {
    let dir = crate::save::world_dir(final_name);
    if let Err(why) = write_world_folder(final_name, &meta, save, world) {
        if let Err(e) = std::fs::remove_dir_all(&dir)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            log::error!("a failed import's folder {} couldn't be removed: {e}", dir.display());
        }
        return Err(why);
    }

    // Persist the exhibit images that travelled inside the archive into the new
    // world's `exhibits/` folder (the gallery fix, build spec §2.3).
    for img in images {
        let path = exhibit_image_path(final_name, &img.image_ref);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(e) = crate::save::write_atomic(&path, &img.bytes) {
            log::warn!("Failed to write imported exhibit image '{}': {e}", img.image_ref);
        }
    }
    Ok(())
}

/// Every name already taken under `worlds_root()` — the collision set an import
/// names against. EVERY entry counts, not just the lobby's world cards
/// (`list_world_entries` lists only folders holding a save it can open and skips the
/// Workshop): naming against that list let an import write over the native
/// Workshop, a folder holding only chunks or a crash-recovery autosave, or a
/// stray file (Spec 02 §8.4). `Err` when the folder can't be listed — then no
/// name is known to be free and the import is refused.
#[cfg(not(target_arch = "wasm32"))]
fn existing_world_folders() -> Result<Vec<String>, String> {
    let root = worlds_root();
    let entries = match std::fs::read_dir(&root) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{} can't be listed ({e})", root.display())),
    };
    entries
        .map(|e| {
            e.map(|e| e.file_name().to_string_lossy().into_owned())
                .map_err(|e| format!("{} can't be listed ({e})", root.display()))
        })
        .collect()
}

/// Unpack a `.axeworld` byte blob into a new world folder.
///
/// Claim a new folder using the same exclusive creation and reserved names as a fork.
#[cfg(not(target_arch = "wasm32"))]
pub fn import_world_native(bytes: &[u8]) -> Result<String, String> {
    let mut world = World::new();
    let (mut meta, save, images) = unpack_world_for_import(bytes, &mut world)?;
    let display = meta.display_name.clone();
    let final_name = reserve_world_folder(&display)?;
    if final_name != slugify_folder_name(&display) {
        meta.display_name = final_name.clone();
    }
    write_unpacked_world(&final_name, meta, &save, &world, &images)?;

    log::info!(
        "Imported world '{display}' as folder '{final_name}' ({} exhibit image(s))",
        images.len()
    );
    Ok(final_name)
}

// ---------------------------------------------------------------------------
// `.axeprofile` — whole-profile import ("Take your worlds to native")
// ---------------------------------------------------------------------------

/// Name an incoming web world so it can never displace one already here.
///
/// If `base` is free it is used as-is; otherwise the world lands as
/// `"<base> (web)"`, then `"<base> (web 2)"`, `"<base> (web 3)"`, … Pure, so
/// the rule is testable without touching the filesystem.
///
/// INTERIM RULE — owner decision pending (roadmap "Conflict / merge"). Keeping
/// both copies is the only choice that can't lose a child's work; picking a
/// winner (newest wins / merge / prompt) is a design call, not an
/// implementation detail, so it is deliberately not made here.
#[cfg(not(target_arch = "wasm32"))]
pub fn keep_both_name(base: &str, existing: &[String]) -> String {
    if !existing.iter().any(|e| e == base) {
        return base.to_string();
    }
    let first = format!("{base} (web)");
    if !existing.iter().any(|e| e == &first) {
        return first;
    }
    for n in 2.. {
        let candidate = format!("{base} (web {n})");
        if !existing.iter().any(|e| e == &candidate) {
            return candidate;
        }
    }
    unreachable!("infinite range always yields a free name")
}

/// Import one World entry out of a `.axeprofile` bundle.
///
/// `entry_name` is the name the world had in the browser — that, not the
/// archive's display name, is what the player recognises, so it seeds the
/// folder slug. Returns `(final_folder_name, was_renamed)`; `was_renamed` is
/// true when the keep-both rule had to step aside from an existing world.
///
/// Note this deliberately slugifies with [`slugify_folder_name`] rather than
/// `sanitize_folder_name`: the latter's own `_2` collision suffix would fire
/// first and the keep-both `(web)` naming would never be reached.
#[cfg(not(target_arch = "wasm32"))]
pub fn import_profile_world(bytes: &[u8], entry_name: &str) -> Result<(String, bool), String> {
    let mut world = World::new();
    let (mut meta, save, images) = unpack_world_for_import(bytes, &mut world)?;
    let base = crate::save::off_arena_folder(slugify_folder_name(entry_name));
    let (folder, display) = reserve_profile_folder(&base)?;
    let renamed = display != base;
    if renamed {
        meta.display_name = display;
    }
    write_unpacked_world(&folder, meta, &save, &world, &images)?;
    Ok((folder, renamed))
}

/// The list preserves legacy display suffixes. Only create_dir decides ownership,
/// including on a case-insensitive filesystem and when two importers race.
#[cfg(not(target_arch = "wasm32"))]
fn reserve_profile_folder(base: &str) -> Result<(String, String), String> {
    let root = worlds_root();
    std::fs::create_dir_all(&root).map_err(|e| format!("{}: {e}", root.display()))?;
    let mut taken = existing_world_folders()?;
    if crate::save::is_reserved_folder(base) {
        taken.push(base.to_owned());
    }
    loop {
        let display = keep_both_name(base, &taken);
        // Preserve the full base even at the 32-character slug limit.
        let suffix = &display[base.len()..];
        let folder = if suffix.is_empty() {
            display.clone()
        } else {
            format!("{base}_{}", slugify_folder_name(suffix))
        };
        if !crate::home_lines::plain_folder(&folder) {
            return Err("The imported world's folder name is invalid.".into());
        }
        match std::fs::create_dir(root.join(&folder)) {
            Ok(()) => return Ok((folder, display)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => taken.push(display),
            Err(e) => return Err(format!("{}: {e}", root.join(&folder).display())),
        }
    }
}

/// What a `.axeprofile` import did, for the summary line the lobby shows.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProfileImportSummary {
    /// Worlds written (including any that had to be renamed).
    pub imported: usize,
    /// How many of those landed under a `(web)` name because the original was taken.
    pub renamed: usize,
    /// Worlds in the bundle that could not be unpacked or written.
    pub failed: usize,
    /// Whether the bundle carried Trials records that were merged in.
    pub trials_merged: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl ProfileImportSummary {
    /// The one-line lobby toast. Counts are always stated — a silent skip is
    /// exactly the failure mode the keep-both rule exists to avoid.
    pub fn message(&self) -> String {
        let mut parts = Vec::new();
        parts.push(match self.imported {
            0 => "No worlds imported".to_string(),
            1 => "Imported 1 world".to_string(),
            n => format!("Imported {n} worlds"),
        });
        if self.renamed > 0 {
            parts.push(format!(
                "{} kept alongside a world of the same name (renamed \"(web)\")",
                self.renamed
            ));
        }
        if self.trials_merged {
            parts.push("Trials records merged".to_string());
        }
        if self.failed > 0 {
            parts.push(format!("{} could not be read", self.failed));
        }
        parts.join(" · ")
    }
}

/// Apply a `.axeprofile` bundle: every World entry becomes a world folder
/// (keep-both naming), and a Trials entry is merged into the local records
/// keeping the better of each.
///
/// Purely local — reads bytes the player picked off their own disk and writes
/// into `worlds/` and `profile/trials.json`. No network, no identity.
#[cfg(not(target_arch = "wasm32"))]
pub fn import_profile_native(bytes: &[u8]) -> Result<ProfileImportSummary, String> {
    use crate::profile_bundle::{unpack, EntryKind};

    let entries = unpack(bytes).map_err(|e| e.to_string())?;
    let mut summary = ProfileImportSummary::default();

    for entry in &entries {
        match entry.kind {
            EntryKind::World => match import_profile_world(&entry.bytes, &entry.name) {
                Ok((name, renamed)) => {
                    summary.imported += 1;
                    if renamed {
                        summary.renamed += 1;
                    }
                    log::info!("Profile import: world '{}' → folder '{name}'", entry.name);
                }
                Err(e) => {
                    summary.failed += 1;
                    log::warn!("Profile import: world '{}' failed: {e}", entry.name);
                }
            },
            EntryKind::Trials => {
                let incoming = crate::trials::TrialBests::from_json(
                    std::str::from_utf8(&entry.bytes).unwrap_or("{}"),
                );
                let mut local = crate::trials::TrialBests::load();
                local.merge(&incoming);
                local.save();
                summary.trials_merged = true;
            }
        }
    }
    Ok(summary)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod profile_upgrade;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block;
    use crate::save::{load_world, world_dir};
    use crate::world::World;

    /// Round-trip through disk: build a world → export → import → reload and
    /// assert that the blocks survived.
    ///
    /// Uses a unique world name with a fixed nonce so parallel test runs don't
    /// collide.  Both temp folders are cleaned up at the end.
    /// CP11: an `.axeworld` import never brings a `handover/` folder (the
    /// handover records and the bearer stay where they are): the export
    /// carries no `handover/` entry, and an archive crafted WITH
    /// `handover/` entries still lands without one, openable.
    #[test]
    fn archive_import_never_brings_handover() {
        use std::io::{Read, Write};
        let src_name = "__nwio_handover_src_5c19e2";
        let mut world = World::new();
        world.set_block(0, 0, 0, block::STONE);
        let meta = crate::save::WorldMeta::new(src_name);
        let save = crate::save::minimal_world_save_for_tests(78);
        write_world_folder(src_name, &meta, &save, &world).expect("write the source world");
        // (A source world holding a handover record is refused by the open
        // guard before any export; the export's own allowlist is pinned by
        // `handover_bearer_is_absent_from_every_archive_and_copy`.)
        let src_dir = world_dir(src_name);
        let exported = export_world_native(src_name);
        let _ = std::fs::remove_dir_all(&src_dir);
        let exported = exported.expect("export");
        let mut tar_data = Vec::new();
        flate2::read::GzDecoder::new(&exported[..]).read_to_end(&mut tar_data).unwrap();
        let mut builder = tar::Builder::new(Vec::new());
        for name in ["handover/prepared", "handover/activated", "handover/retired"] {
            let data = [0x5Au8; 64];
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o600);
            h.set_cksum();
            builder.append_data(&mut h, format!("{name}-{}.dat", "5a".repeat(16)), &data[..]).unwrap();
        }
        let mut ar = tar::Archive::new(&tar_data[..]);
        for e in ar.entries().unwrap() {
            let mut e = e.unwrap();
            let path = e.path().unwrap().into_owned();
            assert!(!path.starts_with("handover"), "the export carried {}", path.display());
            let mut h = e.header().clone();
            let mut d = Vec::new();
            e.read_to_end(&mut d).unwrap();
            builder.append_data(&mut h, path, &d[..]).unwrap();
        }
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(&builder.into_inner().unwrap()).unwrap();
        let imported = import_world_native(&gz.finish().unwrap()).expect("the crafted archive imports");
        let dir = world_dir(&imported);
        let brought = dir.join("handover").exists();
        let guard = crate::handover::live::authority::open_guard(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!brought, "an archive import brought handover/");
        assert!(guard.is_ok(), "the imported world is refused");
    }

    #[test]
    fn disk_round_trip_preserves_blocks() {
        // Use a name unlikely to collide with any real save; the nonce is fixed
        // so test runs are deterministic (no timestamp).
        let src_name = "__nwio_rt_src_8a3f7c";

        // ----------------------------------------------------------------
        // Build a source world with a few distinct blocks.
        // ----------------------------------------------------------------
        let mut world = World::new();
        world.set_block(0, 0, 0, block::STONE);
        world.set_block(1, 0, 0, block::DIRT);
        world.set_block(0, 1, 0, block::GRASS);
        // A block in a separate chunk to exercise multi-chunk export.
        world.set_block(16, 0, 0, block::COAL_ORE);

        // Build a minimal WorldSave so we have something to write to disk.
        let meta = crate::save::WorldMeta::new(src_name);
        let save = crate::save::minimal_world_save_for_tests(77);

        // Write the source world folder directly (no PlayerSlots needed).
        write_world_folder(src_name, &meta, &save, &world)
            .expect("write_world_folder (source) failed");

        // ----------------------------------------------------------------
        // Export the source world to bytes.
        // ----------------------------------------------------------------
        let bytes = export_world_native(src_name).expect("export_world_native failed");
        assert!(!bytes.is_empty(), "exported bytes must be non-empty");

        // ----------------------------------------------------------------
        // Import the bytes back as a NEW world.
        // ----------------------------------------------------------------
        let imported_name = import_world_native(&bytes).expect("import_world_native failed");

        // PoP secret (Spec 06 §2.2): the export carries none; the import gets a
        // fresh one that differs from the source's.
        let src_secret = meta.pop_secret.expect("a new world has a secret");
        let (exp_meta, _, _) =
            crate::world_archive::unpack_world(&bytes, &mut World::new()).expect("unpack");
        assert_eq!(exp_meta.pop_secret, None, "an .axeworld export must not carry the secret");
        let imp_secret = load_world_meta(&imported_name)
            .pop_secret
            .expect("an imported world is given a fresh secret");
        assert_ne!(imp_secret, src_secret, "an import must not keep the source's secret");

        // The import must NOT have clobbered the source folder.
        assert_ne!(
            imported_name, src_name,
            "import must land in a different folder than the source"
        );

        // ----------------------------------------------------------------
        // Reload from the imported folder and assert block survival.
        // ----------------------------------------------------------------
        let mut reloaded = World::new();
        let (reloaded_save, _) =
            load_world(&imported_name, &mut reloaded).expect("load_world (imported) failed");

        assert_eq!(reloaded_save.seed, 77, "seed must survive round-trip");

        assert_eq!(
            reloaded.get_block(0, 0, 0),
            block::STONE,
            "STONE at (0,0,0) must survive disk round-trip"
        );
        assert_eq!(
            reloaded.get_block(1, 0, 0),
            block::DIRT,
            "DIRT at (1,0,0) must survive disk round-trip"
        );
        assert_eq!(
            reloaded.get_block(0, 1, 0),
            block::GRASS,
            "GRASS at (0,1,0) must survive disk round-trip"
        );
        assert_eq!(
            reloaded.get_block(16, 0, 0),
            block::COAL_ORE,
            "COAL_ORE at (16,0,0) (second chunk) must survive disk round-trip"
        );
        assert_eq!(
            reloaded.get_block(5, 5, 5),
            block::AIR,
            "unset position must reload as AIR"
        );

        // ----------------------------------------------------------------
        // Clean up both temp folders so the test is hermetic.
        // ----------------------------------------------------------------
        let _ = std::fs::remove_dir_all(world_dir(src_name));
        let _ = std::fs::remove_dir_all(world_dir(&imported_name));
    }

    // ── `.axeprofile` keep-both naming (INTERIM RULE) ──

    #[test]
    fn keep_both_leaves_a_free_name_alone() {
        let existing = vec!["other".to_string()];
        assert_eq!(keep_both_name("my_world", &existing), "my_world");
    }

    #[test]
    fn keep_both_never_overwrites_and_never_skips() {
        // First collision → "(web)". Then "(web 2)", "(web 3)", … Each returned
        // name is new, so an import always lands somewhere.
        let mut existing = vec!["my_world".to_string()];
        let first = keep_both_name("my_world", &existing);
        assert_eq!(first, "my_world (web)");
        existing.push(first);

        let second = keep_both_name("my_world", &existing);
        assert_eq!(second, "my_world (web 2)");
        existing.push(second);

        let third = keep_both_name("my_world", &existing);
        assert_eq!(third, "my_world (web 3)");
        assert!(!existing.contains(&third), "the chosen name must be free");
    }

    #[test]
    fn keep_both_skips_a_gap_it_did_not_make() {
        // "(web)" already taken but "(web 2)" free → take "(web 2)".
        let existing = vec!["w".to_string(), "w (web)".to_string()];
        assert_eq!(keep_both_name("w", &existing), "w (web 2)");
    }

    #[test]
    fn profile_summary_message_states_every_count() {
        let s = ProfileImportSummary {
            imported: 3,
            renamed: 1,
            failed: 1,
            trials_merged: true,
        };
        let msg = s.message();
        assert!(msg.contains("Imported 3 worlds"), "{msg}");
        assert!(msg.contains("1 kept alongside"), "renamed count must be stated: {msg}");
        assert!(msg.contains("Trials records merged"), "{msg}");
        assert!(msg.contains("1 could not be read"), "failures must never be silent: {msg}");

        // Trials-only bundle (a player with no worlds yet).
        let t = ProfileImportSummary { trials_merged: true, ..Default::default() };
        assert_eq!(t.message(), "No worlds imported · Trials records merged");
    }

    /// End-to-end on disk: build two worlds, pack them (plus Trials) into a
    /// `.axeprofile`, import it back, and check the keep-both rule fired for
    /// the name that already existed.
    #[test]
    fn profile_round_trip_keeps_both_copies() {
        use crate::profile_bundle::{pack, Entry, EntryKind};

        // NB: no leading underscores — `slugify_folder_name` trims those, so an
        // `__`-prefixed folder would never collide with its own slug and the
        // keep-both branch under test would not fire.
        let src_name = "zz-prof-rt-src-5c1d";
        let mut world = World::new();
        world.set_block(0, 0, 0, block::STONE);
        let meta = crate::save::WorldMeta::new(src_name);
        let save = crate::save::minimal_world_save_for_tests(1234);
        write_world_folder(src_name, &meta, &save, &world).expect("write source world");

        let world_bytes = export_world_native(src_name).expect("export source world");

        let mut bests = crate::trials::TrialBests::default();
        bests.mark_challenge_done("__prof_rt_challenge");

        // The Trials store is a real file in the data dir (path mirrors
        // `trials.rs::trials_path`). Snapshot it so the test neither disturbs a
        // dev's own records nor leaves a stray file behind.
        let trials_file = crate::data_dir::profile_dir().join("trials.json");
        let trials_before = std::fs::read(&trials_file).ok();

        let bundle = pack(&[
            Entry {
                kind: EntryKind::World,
                name: src_name.to_string(),
                bytes: world_bytes,
            },
            Entry {
                kind: EntryKind::Trials,
                name: "trials".to_string(),
                bytes: bests.to_json().into_bytes(),
            },
        ]);

        let summary = import_profile_native(&bundle).expect("profile import must succeed");
        assert_eq!(summary.imported, 1, "the bundle's one world must land");
        assert_eq!(summary.failed, 0);
        assert!(summary.trials_merged, "the Trials entry must be merged");
        assert_eq!(
            summary.renamed, 1,
            "the source folder already exists, so keep-both must rename the copy"
        );

        // The original is untouched and the copy sits beside it.
        let copy = format!("{src_name}_web");
        assert_eq!(load_world_meta(&copy).display_name, format!("{src_name} (web)"));
        assert!(world_dir(src_name).exists(), "the existing world must survive");
        assert!(world_dir(&copy).exists(), "the imported copy must be a second folder");

        let mut reloaded = World::new();
        let (rs, _) = load_world(&copy, &mut reloaded).expect("load the imported copy");
        assert_eq!(rs.seed, 1234);
        assert_eq!(reloaded.get_block(0, 0, 0), block::STONE);

        assert!(
            crate::trials::TrialBests::load().is_challenge_done("__prof_rt_challenge"),
            "the bundle's Trials record must be merged into the local store"
        );

        let _ = std::fs::remove_dir_all(world_dir(src_name));
        let _ = std::fs::remove_dir_all(world_dir(&copy));
        match trials_before {
            Some(bytes) => {
                let _ = std::fs::write(&trials_file, bytes);
            }
            None => {
                let _ = std::fs::remove_file(&trials_file);
                let _ = std::fs::remove_dir(crate::data_dir::profile_dir()); // only if now empty
            }
        }
    }

    /// Review 2026-10-06 — an import names against EVERY entry under the worlds
    /// root, not the lobby list (folders with a `world.dat`, minus the Workshop):
    /// it must never write into the native Workshop, a folder holding only
    /// chunks or only a crash-recovery autosave, or over a stray file.
    #[test]
    fn an_import_never_writes_into_a_name_the_lobby_does_not_list() {
        let _g = crate::save::WorldsRootGuard::new("nwio_import_collisions");
        let root = crate::save::worlds_root();
        let mut world = World::new();
        world.set_block(0, 0, 0, block::STONE);
        let save = crate::save::minimal_world_save_for_tests(9);
        write_world_folder("src", &crate::save::WorldMeta::new("src"), &save, &world).unwrap();
        let bytes = export_world_native("src").expect("export");
        write_world_folder(
            crate::workshop::WORKSHOP_FOLDER,
            &crate::save::WorldMeta::new("The Workshop"),
            &save,
            &world,
        )
        .unwrap();
        std::fs::create_dir_all(root.join("chunks-only/chunks")).unwrap();
        std::fs::write(root.join("chunks-only/chunks/0_0_0.chunk"), b"chunk").unwrap();
        std::fs::create_dir_all(root.join("autosave-only/autosave")).unwrap();
        std::fs::write(root.join("autosave-only/autosave/world.dat"), b"autosave").unwrap();
        std::fs::write(root.join("stray"), b"a file").unwrap();
        let workshop_dat = std::fs::read(world_dir(crate::workshop::WORKSHOP_FOLDER).join("world.dat")).unwrap();

        for (entry, folder) in [
            ("The Workshop", "the_workshop_web"),
            ("chunks-only", "chunks-only_web"),
            ("autosave-only", "autosave-only_web"),
            ("stray", "stray_web"),
        ] {
            let (name, renamed) = import_profile_world(&bytes, entry).expect(entry);
            assert_eq!(name, folder, "{entry}");
            assert!(renamed, "{entry}");
        }
        // Every taken name is exactly as it was.
        assert_eq!(
            std::fs::read(world_dir(crate::workshop::WORKSHOP_FOLDER).join("world.dat")).unwrap(),
            workshop_dat
        );
        for (dir, files) in [
            ("chunks-only", vec!["chunks"]),
            ("autosave-only", vec!["autosave"]),
        ] {
            let mut found: Vec<String> = std::fs::read_dir(root.join(dir))
                .unwrap()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            found.sort();
            assert_eq!(found, files, "{dir} was written into");
        }
        assert_eq!(std::fs::read(root.join("stray")).unwrap(), b"a file");
    }

    /// Review 2026-10-06 — an import that failed part-way left its half-written
    /// folder behind, which the lobby listed once `world.dat` was in it: a world
    /// with chunks missing. A failed import removes the folder it created.
    #[test]
    fn a_failed_import_leaves_no_folder_behind() {
        use crate::save::{FirstSaveCut, FIRST_SAVE_CUT};
        let _g = crate::save::WorldsRootGuard::new("nwio_import_fails");
        let mut world = World::new();
        world.set_block(3, 64, 5, block::STONE);
        world.set_block(40, 64, 5, block::STONE);
        let save = crate::save::minimal_world_save_for_tests(9);
        write_world_folder("src", &crate::save::WorldMeta::new("src"), &save, &world).unwrap();
        let bytes = export_world_native("src").expect("export");
        let folders = || {
            let mut f = existing_world_folders().unwrap();
            f.sort();
            f
        };
        let before = folders();
        for cut in [FirstSaveCut::AfterChunks(1), FirstSaveCut::BeforePublish] {
            FIRST_SAVE_CUT.with(|c| c.set(Some(cut)));
            let result = import_world_native(&bytes);
            FIRST_SAVE_CUT.with(|c| c.set(None));
            assert!(result.is_err(), "{cut:?}");
            assert_eq!(folders(), before, "{cut:?}: the half-written folder is removed");
        }
        let name = import_world_native(&bytes).expect("imports once nothing fails");
        let mut back = World::new();
        load_world(&name, &mut back).expect("the import opens");
        assert_eq!(back.get_block(40, 64, 5), block::STONE);
    }

    #[test]
    fn concurrent_native_imports_clean_up_only_their_own_reservation() {
        use crate::save::{FirstSaveCut, FIRST_SAVE_CUT};
        let _g = crate::save::WorldsRootGuard::new("import-race");
        let root = worlds_root();
        let mut w = World::new();
        w.set_block(4, 64, 4, block::STONE);
        let bytes = crate::world_archive::pack_world(
            &WorldMeta::new("valley"), &crate::save::minimal_world_save_for_tests(51), &w, &[],
        ).unwrap();
        for profile in [false, true] {
            let barrier = std::sync::Barrier::new(3);
            let run = |fail: bool| crate::save::with_worlds_root(&root, || {
                FIRST_SAVE_CUT.with(|c| c.set(fail.then_some(FirstSaveCut::BeforePublish)));
                barrier.wait();
                if profile {
                    import_profile_world(&bytes, "valley").map(|p| p.0)
                } else {
                    import_world_native(&bytes)
                }
            });
            std::thread::scope(|scope| {
                let a = scope.spawn(|| run(false));
                let b = scope.spawn(|| run(false));
                let c = scope.spawn(|| run(true));
                let a = a.join().unwrap().unwrap();
                let b = b.join().unwrap().unwrap();
                assert!(c.join().unwrap().unwrap_err().contains("cut short"));
                assert_ne!(a, b);
                for name in [a, b] {
                    let mut back = World::new();
                    assert_eq!(load_world(&name, &mut back).unwrap().0.seed, 51);
                    assert_eq!(back.get_block(4, 64, 4), block::STONE);
                    assert!(crate::home_lines::plain_folder(&name));
                }
            });
        }
    }

    #[test]
    fn imported_profile_line_returns_to_the_same_copy_even_after_restart() {
        use crate::home_lines::*;
        let _g = crate::save::WorldsRootGuard::new("profile-line");
        let bytes = crate::world_archive::pack_world(
            &WorldMeta::new("Valley"), &crate::save::minimal_world_save_for_tests(51), &World::new(), &[],
        ).unwrap();
        let (first, _) = import_profile_world(&bytes, "Valley").unwrap();
        let (copy, renamed) = import_profile_world(&bytes, "Valley").unwrap();
        assert!(renamed && copy != first);
        let mut info = load_world_meta(&copy);
        assert_eq!(info.display_name, "valley (web)");
        let (owner, far) = ([7u8; 32], [8u8; 32]);
        info.owner_pubkey = Some(hex::encode(owner));
        crate::save::save_world_meta(&copy, &info).unwrap();
        for folder in [&copy[..], "valley (web)"] {
            if folder != copy {
                std::fs::rename(world_dir(&copy), world_dir(folder)).unwrap();
            }
            assert!(under_worlds_root(folder));
            let home = departing_line(folder, &owner).unwrap();
            check_home(&home, &owner).unwrap();
            let lines = worlds_root().join("lines.json");
            keep_at(&lines, &far, &home).unwrap();
            land_at(&lines, &far, &home).unwrap();
            let restored = home_at(&lines, &far).unwrap();
            assert_eq!(restored.world, folder);
            check_home(&restored, &owner).unwrap();
            assert!(check_home(&restored, &far).is_err());
        }
    }

    #[test]
    fn profile_import_rejects_a_file_that_is_not_a_profile() {
        let err = import_profile_native(b"definitely not a bundle")
            .expect_err("a non-profile file must be refused");
        assert!(
            err.contains("not an Axe'n'Stax profile"),
            "the refusal must be readable, got: {err}"
        );
    }
}
