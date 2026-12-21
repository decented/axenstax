//! Cross-platform tar+gzip world archive — pack/unpack `.axeworld` blobs.
//!
//! This module is NOT cfg-gated: it compiles on both native (x86_64 / aarch64)
//! and wasm32 targets. The JS/wasm-bindgen glue that drives these functions from
//! the browser stays in `wasm_save.rs` (still wasm-only).
//!
//! Archive format (unchanged from the original WASM implementation):
//!   world_meta.json  — serde_json: WorldMeta
//!   world.dat        — bincode: WorldSave + format-version footer (`save_format`)
//!   chunks/<cx>_<cy>_<cz>.chunk — raw binary: one non-empty chunk each
//!
//! The format is byte-identical to what the WASM client has always written, so
//! files are interchangeable between web and native builds.

use std::io::Read;

use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;

use crate::save::{WorldMeta, WorldSave, MAX_IMPORT_DECOMPRESSED_BYTES};
use crate::world::World;

/// SHA-256 (lowercase hex) of packed `.axeworld` bytes. The single content
/// fingerprint shared by the publish badge ([`crate::save::WorldMeta::publish_badge`]
/// via [`crate::save::PublishRecord::last_published_hash`]) and the publish
/// endpoint's anti-replay / anti-swap binding (publish build spec §3). Keeping
/// it next to `pack_world` means "the hash of an archive" has exactly one
/// definition across the engine and the console wire format.
///
/// FLAGGED GAP: `save::PublishRecord::last_published_hash` (the field this
/// function is meant to populate) is never assigned in production — only in
/// test literals — so the publish anti-replay/anti-swap binding this
/// docstring describes isn't wired up yet. Matches the tracked "Publish-from-game
/// loop" backlog (game UI + signing is the noted remaining piece). No
/// production caller; exercised by the tests below.
#[cfg_attr(not(test), allow(dead_code))]
pub fn archive_sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

/// An exhibit's image file, carried inside the archive as `exhibits/<ref>` so a
/// published / exported gallery world brings its art with it — the P2 gallery
/// fix (build spec §2.3). `image_ref` is the flat, sanitised filename; `bytes`
/// is the raw image. Sourced platform-specifically by the caller (native: the
/// world's `exhibits/` folder; web: the in-browser store) and persisted the same
/// way on unpack, which keeps `pack_world`/`unpack_world` cross-platform + pure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExhibitImage {
    pub image_ref: String,
    pub bytes: Vec<u8>,
}

/// Find the bytes for an exhibit `image_ref` among unpacked archive images
/// (#127). The record ref is sanitised the same way the archive members are
/// (`save::sanitize_image_ref`), so a record's "dni.jpg" matches the archive
/// member stored as the flat "dni.jpg". Returns `None` when the archive carried
/// no matching image — e.g. a server-published world whose blob omits it, where
/// the caller falls back to the same-origin `/exhibits/<ref>` fetch.
///
/// WASM-only in non-test builds (native renders exhibits from the on-disk
/// `exhibits/` folder); compiled under `test` too so the unit test runs natively.
#[cfg(any(target_arch = "wasm32", test))]
pub fn exhibit_bytes_for<'a>(images: &'a [ExhibitImage], image_ref: &str) -> Option<&'a [u8]> {
    let want = crate::save::sanitize_image_ref(image_ref);
    if want.is_empty() {
        return None;
    }
    images
        .iter()
        .find(|img| img.image_ref == want)
        .map(|img| img.bytes.as_slice())
}

/// Per-image cap when packing — mirrors the console's 12 MiB studio-upload
/// limit. An oversized image is skipped (with a warning) rather than producing
/// an absurd archive; unpack is separately bounded by the decompression gate.
const MAX_EXHIBIT_IMAGE_BYTES: usize = 12 * 1024 * 1024;

/// Pack a world for SHARING (export, replay, backup download): the one export
/// funnel. [`crate::world_export::scrub_for_export`] runs first (the Plan author
/// preflight, then the scrub of every key and name table: owner, publish record,
/// Plots, Vendors, Tip Jars, Auctions, Market Hubs, pets, steeds, builder credits,
/// the author table, the Plot last-seen times and the Proof-of-Play `pop_secret`;
/// Spec "Between Worlds" §1; and the keep, field 65: its bodies are read by the
/// preflight and rewritten by the scrub, Tier 3 S6a decision 2), then [`pack_world`].
/// A raw re-export ([`strip_secret_from_archive`]) repacks a `WorldSave` the world
/// was never opened for, so the keep's `None` (not yet migrated) stays `None`. The refusal is an `Err` holding
/// [`crate::world_export::PLAN_AUTHOR_REFUSAL`], and nothing is packed. Only the
/// owner's own persistence (the web IndexedDB blob and the encrypted Stash blob)
/// keeps the secret, the owner and the tables: that path calls [`pack_world`]
/// directly.
pub fn pack_world_for_export(
    meta: &WorldMeta,
    mut save: WorldSave,
    world: &World,
    exhibit_images: &[ExhibitImage],
) -> Result<Vec<u8>, String> {
    let shared = crate::world_export::scrub_for_export(meta, &mut save)?;
    // Tier 3 S9-2 (owner call 4) — a Ribbon is a person's thanks: an export carries none, its block nor its meta.
    save.block_meta.retain(|&(x, y, z, _)| world.get_block(x, y, z) != crate::block::RIBBON);
    pack_world_within(&shared, &save, world, exhibit_images, MAX_IMPORT_DECOMPRESSED_BYTES, Blocks::WithoutRibbons)
        .map(|(blob, _)| blob)
}

/// Unpack a world arriving from OUTSIDE (a `.axeworld` import, a web file
/// import, a `.axeprofile` world): identical to [`unpack_world`] but any
/// incoming `pop_secret` is discarded and a fresh random one generated, so an
/// imported world never shares the exporter's secret (Spec 06 §2.2). The keep
/// (field 65) is washed at rest (`plan_keep_save::wash_at_rest`).
pub fn unpack_world_for_import(
    compressed: &[u8],
    world: &mut World,
) -> Result<(WorldMeta, WorldSave, Vec<ExhibitImage>), String> {
    let (mut meta, mut save, images) = unpack_world(compressed, world)?;
    meta.pop_secret = Some(crate::proof_of_play::gen_world_secret());
    // The 2026-12 security review, B7 — no owner from the file: every Plot, economy block, pet and builder
    // credit goes to seat 0 (as an export already hands them), and the world names no owner until the
    // importer's first signed-in save claims it.
    crate::world_export::scrub_owners(&mut save);
    crate::world_export::scrub_meta_for_import(&mut meta);
    // Living world S2 — and no incoming author table: an export carries none,
    // and a hand-made file's seat keys would otherwise become the importer's.
    save.block_authors = None;
    save.plot_succession = None;
    // Tier 3 §11.2 — likewise no founder, member or lighter key from a hand-made file.
    crate::places_save::scrub_for_export(&mut save.places);
    // Tier 3 S6a (review 2) — the keep (field 65) is washed at rest before the import writes it anywhere:
    // a body that fails the copy check, and every binding naming it, never reach this machine's world.
    crate::plan_keep_save::wash_at_rest(&mut save.plan_keep);
    // Spec W §3.7a rule 9 — the Libraries' drawings come in; no key from a hand-made file names their maker.
    crate::works::library_shelf::save::scrub(&mut save.library_shelves, &save.plan_keep);
    // Tier 3 S11 (decision 2, R1) — no incoming maker row, and only incoming marks that check out.
    crate::plan_tables::scrub_for_import(&mut save.plan_makers, &mut save.plan_marks);
    // Tier 3 S12a (D14) — no incoming line: a hand-made file's destinations would become this world's lines.
    crate::gates::scrub(&mut save.gates);
    // Tier 3 S9-2 — and no incoming person in the Works (field 69): washed as a fork washes it.
    crate::works::save::wash(&mut save.works, crate::works::save::Boundary::Import);
    // An external file cannot vouch for a sign, even one marked as the game's: the mark stays only on
    // words this build writes itself (the 2026-12 security review; a handover receive washes the same
    // way). Trials reinstates its own signs from the local layout on each visit.
    crate::world_export::book_writers::keep_vouched_game_marks(&mut save);
    crate::world_export::book_writers::wash_writers(&mut save);
    // A waypoint's name is typed text with no writer on record: the markers come in under the game's
    // own names (the 2026-12 security review). An exhibit's label comes in as it is (a gallery's
    // labels are its point) and is shown as a Plan's name is (`display_text::typed_label`).
    crate::waypoint::rename_for_import(&mut save.waypoints);
    // A scenario's names are text too: a resumable one comes in only as this build ships it.
    meta.scenario_def = meta.scenario_def.filter(|json| crate::scenario::is_builtin_def_json(json));
    Ok((meta, save, images))
}

/// Does `chunk` hold a block `id`?
fn chunk_holds(chunk: &crate::chunk::Chunk, id: crate::block::BlockId) -> bool {
    let s = crate::chunk::CHUNK_SIZE;
    (0..s).any(|x| (0..s).any(|y| (0..s).any(|z| chunk.get(x, y, z) == id)))
}

/// A copy of `chunk` with every block `id` written as AIR.
fn without(chunk: &crate::chunk::Chunk, id: crate::block::BlockId) -> crate::chunk::Chunk {
    let s = crate::chunk::CHUNK_SIZE;
    let mut out = crate::chunk::Chunk::new();
    for x in 0..s {
        for y in 0..s {
            for z in 0..s {
                let b = chunk.get(x, y, z);
                out.set(x, y, z, if b == id { crate::block::AIR } else { b });
            }
        }
    }
    out
}

/// How the size refusal of [`pack_world`] begins: the one text a caller reads it by (`profile_repack_failure`).
pub const PACK_SIZE_REFUSAL_LEAD: &str = "This world is too large to save as one archive";

/// What the web `.axeprofile` export does with a world it could not re-pack [D] (S3, review of C3r,
/// 2026-11-19): `Err` is a refusal of the WHOLE export, with the line to show (the Plan author preflight, and a
/// size refusal, which names the world); `Ok` is a world skipped and counted (a blob that would not read).
/// A bundle replaces the player's earlier backup, so one that silently leaves a world out is a worse file
/// than none: only a failure that is not about this world's content is allowed to skip it. The download bridge
/// is never called after an `Err`.
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
pub fn profile_repack_failure(world_name: &str, err: &str) -> Result<(), String> {
    if err == crate::world_export::PLAN_AUTHOR_REFUSAL {
        return Err(format!("{err} ({world_name})"));
    }
    if err.starts_with(PACK_SIZE_REFUSAL_LEAD) {
        return Err(format!(
            "No profile backup was made: the world \"{world_name}\" is too large to export. Export your other worlds one at a time, or make that world smaller."
        ));
    }
    Ok(())
}

/// Re-pack an owner-persistence blob (which carries the secret) as a
/// shareable archive with the secret stripped. Used by the web Backup download
/// and the web `.axeprofile` export, which start from the raw IndexedDB blob.
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
pub fn strip_secret_from_archive(compressed: &[u8]) -> Result<Vec<u8>, String> {
    let mut scratch = World::new();
    let (meta, save, images) = unpack_world(compressed, &mut scratch)?;
    pack_world_for_export(&meta, save, &scratch, &images)
}

/// The lobby can salvage intact chunks or skip a world with a warning.
/// Before an upgrade, a partial backup could cost the player their only copy.
#[cfg(any(test, target_arch = "wasm32"))]
#[derive(Clone, Copy)]
pub(crate) enum WebExport {
    Lobby,
    UpgradeBackup,
}

#[cfg(any(test, target_arch = "wasm32"))]
impl WebExport {
    pub(crate) fn check_skipped(self, skipped: usize) -> Result<(), String> {
        if matches!(self, Self::UpgradeBackup) && skipped > 0 {
            return Err(format!(
                "No file downloaded. Could not read {skipped} of your saved worlds. Your worlds are unchanged."
            ));
        }
        Ok(())
    }
}

/// Apply the same secret, writing and Plan rules on both paths. The web
/// has no persona to vouch for signs or books. The game's own signs stay.
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) fn strip_for_web_share(
    compressed: &[u8],
    title: Option<&str>,
    description: Option<&str>,
    path: WebExport,
) -> Result<Vec<u8>, String> {
    let mut scratch = World::new();
    let (mut meta, mut save, images) = match path {
        WebExport::Lobby => unpack_world(compressed, &mut scratch)?,
        WebExport::UpgradeBackup => unpack_world_to_play(compressed, &mut scratch)?,
    };
    if let Some(title) = title {
        meta.display_name = title.to_owned();
    }
    if let Some(description) = description {
        meta.description = description.to_owned();
    }
    crate::world_export::book_writers::strip_unrecorded_writing(&mut save);
    pack_world_for_export(&meta, save, &scratch, &images)
}

/// Pack world state into a tar+gzip archive in memory.
///
/// Produces bytes that can be written to a `.axeworld` file.  The format is
/// byte-identical to the WASM export path, so files round-trip freely between
/// the browser and a native binary. `exhibit_images` are added as `exhibits/<ref>`
/// members so a gallery world's art travels with it (build spec §2.3); pass `&[]`
/// for worlds with no art.
///
/// [D] (S3, review of C4, 2026-11-19): the uncompressed tar, with its headers, padding and trailer,
/// may not pass [`MAX_IMPORT_DECOMPRESSED_BYTES`], the size [`unpack_world`] reads back. A world that
/// would pack past it is refused here with an `Err`, so the blob that the reader would refuse never
/// replaces the last playable copy: every caller (the web save, the web import re-pack, the export
/// funnel) returns this error before it writes to its store.
///
/// Tier 3 S9-2: the owner's own copy (the web save, the web import re-pack); the native export goes through
/// [`pack_world_for_export`], which removes Ribbon blocks, so a native build calls this only from tests.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn pack_world(
    meta: &WorldMeta,
    save: &WorldSave,
    world: &World,
    exhibit_images: &[ExhibitImage],
) -> Result<Vec<u8>, String> {
    pack_world_and_size(meta, save, world, exhibit_images).map(|(blob, _)| blob)
}

/// Return the uncompressed tar length counted by the archive guard alongside
/// the compressed blob. IndexedDB quota is a separate, browser-owned limit.
pub(crate) fn pack_world_and_size(
    meta: &WorldMeta,
    save: &WorldSave,
    world: &World,
    exhibit_images: &[ExhibitImage],
) -> Result<(Vec<u8>, u64), String> {
    pack_world_within(meta, save, world, exhibit_images, MAX_IMPORT_DECOMPRESSED_BYTES, Blocks::AsTheyAre)
}

/// Which blocks an archive's chunks carry.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Blocks {
    /// Every block (the owner's own archive).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    AsTheyAre,
    /// Every block but a Ribbon, which is written as AIR (an export, Tier 3 S9-2).
    WithoutRibbons,
}

/// A writer that counts the bytes passing through it and fails the write that would pass `limit`.
struct LimitedWriter<W> {
    inner: W,
    written: u64,
    limit: u64,
    exceeded: bool,
}

impl<W: std::io::Write> std::io::Write for LimitedWriter<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.written.saturating_add(buf.len() as u64) > self.limit {
            self.exceeded = true;
            return Err(std::io::Error::other("the archive passes its size limit"));
        }
        let n = self.inner.write(buf)?;
        self.written += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

/// [`pack_world`] with the uncompressed tar limit as a parameter (the test seam for the limit).
fn pack_world_within(
    meta: &WorldMeta,
    save: &WorldSave,
    world: &World,
    exhibit_images: &[ExhibitImage],
    limit: u64,
    blocks: Blocks,
) -> Result<(Vec<u8>, u64), String> {
    if save.local_personal.is_some() {
        return Err("A bound personal snapshot needs its complete world directory; this archive omits its authority proof.".into());
    }
    let gz_buf = Vec::new();
    let mut gz = GzEncoder::new(gz_buf, Compression::default());
    let mut counted = LimitedWriter { inner: &mut gz, written: 0, limit, exceeded: false };
    let built: Result<(), String> = (|| {
        let mut ar = tar::Builder::new(&mut counted);

        let meta_json = serde_json::to_vec_pretty(meta)
            .map_err(|e| format!("serialise meta: {e}"))?;
        let mut header = tar::Header::new_gnu();
        header.set_size(meta_json.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        ar.append_data(&mut header, "world_meta.json", &meta_json[..])
            .map_err(|e| format!("tar meta: {e}"))?;

        // bincode payload + format-version footer (Spec 02 §8.4).
        let world_dat = crate::save_format::encode_world_save(save)?;
        let mut header = tar::Header::new_gnu();
        header.set_size(world_dat.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        ar.append_data(&mut header, "world.dat", &world_dat[..])
            .map_err(|e| format!("tar world.dat: {e}"))?;

        // Spec 02 §7.5 — loaded + evicted chunks of the columns that differ
        // from generation (§7.5.1, `World::saved_chunks`): the web build's save
        // packs its live world here, so a pristine column is left out and
        // regenerates on load. A world read from a folder or an archive is all
        // `persist`, so an export or a publish carries every saved chunk.
        //
        // [D] (S3, review of C4, 2026-11-19): in coordinate order, so two worlds holding the same
        // chunks pack to the same bytes whatever order the hash maps walk them in.
        let mut saved: Vec<_> = world.saved_chunks().collect();
        saved.sort_unstable_by_key(|&(key, _)| key);
        for ((cx, cy, cz), chunk) in saved {
            if chunk.is_empty() {
                continue;
            }
            let bytes = match blocks {
                Blocks::WithoutRibbons if chunk_holds(chunk, crate::block::RIBBON) => {
                    world.chunk_record_bytes((cx, cy, cz), &without(chunk, crate::block::RIBBON))
                }
                _ => world.chunk_record_bytes((cx, cy, cz), chunk),
            };
            let path = format!("chunks/{cx}_{cy}_{cz}.chunk");
            let mut header = tar::Header::new_gnu();
            header.set_size(bytes.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            ar.append_data(&mut header, &path, &bytes[..])
                .map_err(|e| format!("tar chunk: {e}"))?;
        }

        // Exhibit images (the gallery fix). Sanitise the ref into a flat
        // filename — `exhibits/<ref>` — and skip anything unsafe or oversized.
        for img in exhibit_images {
            let safe = crate::save::sanitize_image_ref(&img.image_ref);
            if safe.is_empty() {
                log::warn!("Skipping exhibit image with unsafe ref: {}", img.image_ref);
                continue;
            }
            if img.bytes.len() > MAX_EXHIBIT_IMAGE_BYTES {
                log::warn!(
                    "Skipping oversized exhibit image '{safe}' ({} bytes > {MAX_EXHIBIT_IMAGE_BYTES})",
                    img.bytes.len()
                );
                continue;
            }
            let path = format!("exhibits/{safe}");
            let mut header = tar::Header::new_gnu();
            header.set_size(img.bytes.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            ar.append_data(&mut header, &path, &img.bytes[..])
                .map_err(|e| format!("tar exhibit image: {e}"))?;
        }

        ar.finish().map_err(|e| format!("tar finish: {e}"))?;
        Ok(())
    })();
    if counted.exceeded {
        return Err(format!(
            "{PACK_SIZE_REFUSAL_LEAD}. It exceeds {} before compression, so nothing was changed.",
            crate::save_headroom::amount(limit)
        ));
    }
    built?;
    let length = counted.written;
    let blob = gz.finish().map_err(|e| format!("gzip finish: {e}"))?;
    Ok((blob, length))
}

/// Unpack a tar+gzip archive into world state.
///
/// Accepts the bytes of a `.axeworld` file (produced by either the WASM client
/// or this native path) and populates `world` with the decoded chunks.
///
/// The decompression is bounded by [`MAX_IMPORT_DECOMPRESSED_BYTES`] to guard
/// against decompression-bomb attacks on imported files.
///
/// Lenient about chunks: a chunk member that fails to decode is skipped (the
/// archive file itself is untouched, so import, backup and replay lose nothing by
/// it). Play and the web upgrade backup use [`unpack_world_to_play`] instead.
pub fn unpack_world(
    compressed: &[u8],
    world: &mut World,
) -> Result<(WorldMeta, WorldSave, Vec<ExhibitImage>), String> {
    unpack_world_inner(compressed, world, false)
}

/// [`unpack_world`] for a world about to be PLAYED from its only copy (the web's
/// IndexedDB record or cloud blob): a chunk member that fails to decode refuses
/// the whole world instead of being skipped. Skipping it would regenerate that
/// chunk and the next save would repack the record without the original — the
/// web has no side file to keep a damaged chunk in, so it is refused with nothing
/// written (Spec 02 §8.4, the load-failure rule).
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
pub fn unpack_world_to_play(
    compressed: &[u8],
    world: &mut World,
) -> Result<(WorldMeta, WorldSave, Vec<ExhibitImage>), String> {
    unpack_world_inner(compressed, world, true)
}

/// Why an archive holding a GNU sparse member is refused (the 2026-12 security review, B1).
pub const SPARSE_MEMBER_REFUSAL: &str =
    "This archive holds a kind of file a world never has. Nothing was imported.";

fn unpack_world_inner(
    compressed: &[u8],
    world: &mut World,
    strict_chunks: bool,
) -> Result<(WorldMeta, WorldSave, Vec<ExhibitImage>), String> {
    // Bounded gunzip — refuse a decompression bomb instead of OOMing the
    // process (engine audit 2026-06-04, A: untrusted cloud/import decode). The
    // bounded tar does NOT by itself bound an entry: a GNU sparse member expands
    // runs of zeros the archive does not hold (the 2026-12 security review, B1),
    // so sparse members are refused and every read below shares one budget.
    let tar_data = crate::save::read_bounded(
        GzDecoder::new(compressed),
        MAX_IMPORT_DECOMPRESSED_BYTES,
    )?;

    let mut ar = tar::Archive::new(&tar_data[..]);
    let mut meta: Option<WorldMeta> = None;
    let mut save: Option<WorldSave> = None;
    let mut images: Vec<ExhibitImage> = Vec::new();

    let mut budget = MAX_IMPORT_DECOMPRESSED_BYTES;
    for entry in ar.entries().map_err(|e| format!("tar entries: {e}"))? {
        let mut entry = entry.map_err(|e| format!("tar entry: {e}"))?;
        let kind = entry.header().entry_type();
        if kind.is_gnu_sparse() {
            return Err(SPARSE_MEMBER_REFUSAL.into());
        }
        if !kind.is_file() {
            // A world archive holds only plain files; a folder, link or device entry is never read.
            continue;
        }
        let path = entry
            .path()
            .map_err(|e| format!("tar path: {e}"))?
            .to_string_lossy()
            .to_string();

        // Reject path traversal attempts in tar entries.
        if path.contains("..") || path.starts_with('/') {
            log::warn!("Skipping suspicious tar entry: {path}");
            continue;
        }

        let mut data = Vec::new();
        (&mut entry)
            .take(budget.saturating_add(1))
            .read_to_end(&mut data)
            .map_err(|e| format!("read {path}: {e}"))?;
        budget = budget
            .checked_sub(data.len() as u64)
            .ok_or_else(|| format!("{path} makes this archive larger than a world can be. Nothing was imported."))?;

        if path == "world_meta.json" {
            let m: WorldMeta = serde_json::from_slice(&data)
                .map_err(|e| format!("world_meta.json is damaged ({e})"))?;
            // A world made by a terrain generator this build doesn't have is
            // refused, never generated with another one.
            m.runnable()?;
            meta = Some(m);
        } else if path == "world.dat" {
            // Tolerant decode shared with the native load paths. Cloud/Stash
            // blobs are byte-identical to local saves, so this protects
            // cloud-restored worlds from the same old-version data loss.
            save = Some(crate::save::read_world_save(&data).map_err(|e| {
                if e.is_newer_version() || matches!(e, crate::save_format::WorldSaveError::TooBigToOpen) {
                    e.to_string()
                } else {
                    format!("world.dat is damaged ({e})")
                }
            })?);
        } else if path.starts_with("chunks/") && path.ends_with(".chunk") {
            let stem = path
                .strip_prefix("chunks/")
                .unwrap()
                .strip_suffix(".chunk")
                .unwrap();
            let parts: Vec<&str> = stem.split('_').collect();
            if parts.len() == 3 {
                let cx: i32 = parts[0].parse().map_err(|_| format!("{path} isn't a chunk file name"))?;
                let cy: i32 = parts[1].parse().map_err(|_| format!("{path} isn't a chunk file name"))?;
                let cz: i32 = parts[2].parse().map_err(|_| format!("{path} isn't a chunk file name"))?;
                match crate::chunk_record::decode(&data) {
                    Some((chunk, free)) => {
                        world.insert_chunk_with_free(cx, cy, cz, chunk, free);
                        // pt1124 review 3 items 6 and 7 — as a folder load does.
                        world.note_loaded_for_support((cx, cy, cz));
                    }
                    None if strict_chunks => return Err(format!("{path} is damaged")),
                    None => log::warn!("skipping damaged chunk {path} in archive"),
                }
            }
        } else if let Some(rest) = path.strip_prefix("exhibits/") {
            // Exhibit image (the gallery fix). The traversal guard above already
            // rejected `..` / leading `/`; sanitise the remainder into a flat
            // filename as belt-and-braces so a crafted ref can't escape the
            // world's own exhibits/ folder when the caller persists it.
            let safe = crate::save::sanitize_image_ref(rest);
            if safe.is_empty() {
                log::warn!("Skipping suspicious exhibit image entry: {path}");
            } else {
                images.push(ExhibitImage { image_ref: safe, bytes: data });
            }
        }
    }

    let meta = meta.ok_or("world_meta.json is missing")?;
    let save = save.ok_or("world.dat is missing")?;
    if save.local_personal.is_some() {
        return Err("This archive has personal state without its authority proof. Nothing was reset.".into());
    }
    Ok((meta, save, images))
}

/// Pick a stored-world name that doesn't collide with `existing`. If `name` is
/// free, return it unchanged. Otherwise append `" (imported)"`, then
/// `" (imported 2)"`, `" (imported 3)"`, … until one is free. Never overwrites.
#[cfg(any(test, target_arch = "wasm32"))]
pub fn dedupe_world_name(name: &str, existing: &[String]) -> String {
    if !existing.iter().any(|e| e == name) {
        return name.to_string();
    }
    let first = format!("{name} (imported)");
    if !existing.iter().any(|e| e == &first) {
        return first;
    }
    for n in 2.. {
        let candidate = format!("{name} (imported {n})");
        if !existing.iter().any(|e| e == &candidate) {
            return candidate;
        }
    }
    unreachable!("infinite range always yields a free name")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::block;

    #[test]
    fn crop_clocks_survive_export_and_import_without_visible_metadata() {
        let mut world = World::new();
        world.set_block(2, 64, 3, block::WHEAT_STAGE_0);
        let mut save = minimal_world_save(12);
        save.crop_clocks = vec![(2, 64, 3, 13)];
        let bytes = pack_world_for_export(&WorldMeta::new("farm"), save, &world, &[]).unwrap();
        let mut back = World::new();
        let (_, imported, _) = unpack_world_for_import(&bytes, &mut back).unwrap();
        assert_eq!(imported.crop_clocks, vec![(2, 64, 3, 13)]);
        crate::save::apply_world_save_state(&mut back, &imported);
        assert_eq!(back.crop_clocks[&(2, 64, 3)].byte(), 13);
        assert_eq!(back.meta_at(2, 64, 3), 0);
    }

    #[test]
    fn exhibit_bytes_for_matches_sanitised_ref() {
        // #127 — the WASM load path looks images up by exhibit `image_ref`
        // among the archive's unpacked members, sanitising the record ref the
        // same way native does (`save::sanitize_image_ref`).
        let images = vec![ExhibitImage {
            image_ref: "dni.jpg".to_string(),
            bytes: vec![1, 2, 3],
        }];
        assert_eq!(exhibit_bytes_for(&images, "dni.jpg"), Some(&[1u8, 2, 3][..]));
        // A record ref carrying junk chars sanitises to the same flat name.
        assert_eq!(exhibit_bytes_for(&images, "d!n@i.jpg"), Some(&[1u8, 2, 3][..]));
        // No matching member → None (caller falls back to the server fetch).
        assert_eq!(exhibit_bytes_for(&images, "missing.png"), None);
        // Traversal junk sanitises to empty → None.
        assert_eq!(exhibit_bytes_for(&images, ".."), None);
    }

    #[test]
    fn archive_sha256_hex_is_deterministic_and_correct() {
        // The publish badge + the publish endpoint's anti-replay binding both
        // depend on this being a stable, standard SHA-256 hex digest.
        let a = archive_sha256_hex(b"hello world");
        assert_eq!(a, archive_sha256_hex(b"hello world"));
        assert_eq!(a.len(), 64);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        // Known SHA-256 of the literal "hello world".
        assert_eq!(a, "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9");
        // Any change in bytes changes the digest (anti-swap).
        assert_ne!(archive_sha256_hex(b"hello worle"), a);
    }

    // -----------------------------------------------------------------------
    // dedupe_world_name (moved from wasm_save — these continue to run on
    // native and are the canonical location for the function's tests)
    // -----------------------------------------------------------------------

    #[test]
    fn no_collision_returns_unchanged() {
        let existing = vec!["Other".to_string(), "World".to_string()];
        assert_eq!(dedupe_world_name("Castle", &existing), "Castle");
    }

    #[test]
    fn one_collision_appends_imported() {
        let existing = vec!["Castle".to_string()];
        assert_eq!(dedupe_world_name("Castle", &existing), "Castle (imported)");
    }

    #[test]
    fn chained_collisions_increment() {
        let existing = vec![
            "Castle".to_string(),
            "Castle (imported)".to_string(),
        ];
        assert_eq!(dedupe_world_name("Castle", &existing), "Castle (imported 2)");
    }

    // -----------------------------------------------------------------------
    // pack_world / unpack_world cross-platform round-trip
    // -----------------------------------------------------------------------

    /// Build the smallest valid WorldSave that bincode will accept.
    pub(crate) fn minimal_world_save(seed: u32) -> WorldSave {
        WorldSave {
            seed,
            player_x: 0.0,
            player_y: 64.0,
            player_z: 0.0,
            player_health: 20.0,
            hotbar_slot: 0,
            inventory: Vec::new(),
            players: Vec::new(),
            campfires: Vec::new(),
            furnaces: Vec::new(),
            vendors: Vec::new(),
            drying_racks: Vec::new(),
            hives: Vec::new(),
            chests: Vec::new(),
            tip_jars: Vec::new(),
            plots: Vec::new(),
            market_hubs: Vec::new(),
            auctions: Vec::new(),
            latent_prints: Vec::new(),
            construction_anchors: Vec::new(),
            architect_plaques: Vec::new(),
            village_anchors: Vec::new(),
            populated_villages: Vec::new(),
            village_bells: Vec::new(),
            village_treasuries: Vec::new(),
            active_raids: Vec::new(),
            raid_scheduler: crate::raid::RaidScheduler::new(),
            raid_kills: Vec::new(),
            brigand_hideouts: Vec::new(),
            bounties: Vec::new(),
            bounty_next_id: 0,
            bounty_last_refresh_tick: 0,
            face_overlays: Vec::new(),
            face_blueprints: Vec::new(),
            face_blueprint_blanks: Vec::new(),
            workshop: Default::default(),
            carts: Vec::new(),
            graves: Vec::new(),
            waypoints: Vec::new(),
            block_meta: Vec::new(),
            power_devices: Vec::new(),
            signs: Vec::new(),
            item_frames: Vec::new(),
            locked_slots: Vec::new(),
            hostile_acts: Vec::new(),
            rigs: Vec::new(),
            exhibits: Vec::new(),
            composters: Vec::new(),
            saved_mobs: Vec::new(),
            satoshi: Default::default(),
            dispensers: Vec::new(),
            rig_clips: Vec::new(),
            local_personal: None,
            quest_world: None,
            worldgen_version: None,
            authority_clock: None,
            block_authors: None,
            region_use: None,
            plan_builds: None,
            plot_succession: None,
            site_boards: None,
            weather_clear_until: None,
            player_offhands: None,
            places: None,
            plan_keep: None,
            plan_makers: None,
            plan_marks: None,
            gates: None,
            works: None,
            sign_writers: Vec::new(),
            library_shelves: None,
            crop_clocks: Vec::new(),
        }
    }

    #[test]
    fn export_carries_no_pop_secret() {
        let world = World::new();
        let mut meta = WorldMeta::new("secret-x");
        meta.pop_secret = Some([7u8; 32]);
        let save = minimal_world_save(1);
        let bytes = pack_world_for_export(&meta, minimal_world_save(1), &world, &[]).expect("pack");
        let mut fresh = World::new();
        let (back, _, _) = unpack_world(&bytes, &mut fresh).expect("unpack");
        assert_eq!(back.pop_secret, None, "an exported archive must not carry the secret");
        // Owner persistence (pack_world) still keeps it.
        let owner = pack_world(&meta, &save, &world, &[]).expect("pack");
        let (kept, _, _) = unpack_world(&owner, &mut World::new()).expect("unpack");
        assert_eq!(kept.pop_secret, Some([7u8; 32]));
        // Stripping an owner blob removes it.
        let stripped = strip_secret_from_archive(&owner).expect("strip");
        let (s, _, _) = unpack_world(&stripped, &mut World::new()).expect("unpack");
        assert_eq!(s.pop_secret, None);
    }

    /// Living world S2 (review SF5) — who placed which block (by npub) is the
    /// owner's record: a shared file carries none, and an import drops any a
    /// hand-made file brings. The owner's own blob keeps the table.
    #[test]
    fn export_carries_no_block_authors_and_import_drops_them() {
        use crate::authorship::{AuthorKey, Authorship};
        let world = World::new();
        let meta = WorldMeta::new("authors-x");
        let with_authors = || {
            let mut a = Authorship::new();
            a.set((0, 0, 0), 1, Some(&AuthorKey::Npub("npub1friend".into())));
            a.set((0, 0, 0), 2, Some(&AuthorKey::Local(0)));
            let mut save = minimal_world_save(1);
            save.block_authors = a.to_saved();
            assert!(save.block_authors.is_some());
            save
        };
        // Owner persistence keeps the table.
        let owner = pack_world(&meta, &with_authors(), &world, &[]).expect("pack");
        let (_, kept, _) = unpack_world(&owner, &mut World::new()).expect("unpack");
        assert!(kept.block_authors.is_some(), "the owner's own blob keeps it");
        // A shared export has none, byte for byte.
        let exported = pack_world_for_export(&meta, with_authors(), &world, &[]).expect("pack");
        let (_, shared, _) = unpack_world(&exported, &mut World::new()).expect("unpack");
        assert!(shared.block_authors.is_none(), "an export never carries who built what");
        let anonymous = pack_world(&meta, &minimal_world_save(1), &world, &[]).expect("pack");
        assert_eq!(archive_member(&exported, "world.dat"), archive_member(&anonymous, "world.dat"));
        // Stripping an owner blob (the web Backup download) removes it.
        let stripped = strip_secret_from_archive(&owner).expect("strip");
        let (_, s, _) = unpack_world(&stripped, &mut World::new()).expect("unpack");
        assert!(s.block_authors.is_none());
        // An incoming file that still carries it is dropped on import.
        let (_, imported, _) = unpack_world_for_import(&owner, &mut World::new()).expect("import");
        assert!(imported.block_authors.is_none(), "an import never adopts a file's author table");
    }

    #[test]
    fn local_signs_keep_their_writers_but_file_imports_trust_no_writer() {
        use crate::save::{SavedSign, SavedSignWriter, SavedSlot};
        use crate::writing::{Reader, Writer};

        let mut save = minimal_world_save(1);
        let me = [7; 32];
        let mut book = crate::book::BookData::blank();
        book.write_page(0, "Directions", Some(&me)).unwrap();
        save.inventory = vec![SavedSlot::Book { data: book }];
        for (x, writer) in [(1, Writer::Game), (2, Writer::Persona(me))] {
            let mut data = crate::sign::SignData::new();
            data.set_text("Sign text");
            save.signs.push(SavedSign { x, y: 80, z: 0, data });
            save.sign_writers.push(SavedSignWriter { x, y: 80, z: 0, writer });
        }
        let bytes = pack_world(&WorldMeta::new("signs"), &save, &World::new(), &[]).unwrap();
        let (_, local, _) = unpack_world_to_play(&bytes, &mut World::new()).unwrap();
        assert_eq!(local.sign_writers, save.sign_writers);
        assert_eq!(local.inventory, save.inventory);

        let mut world = World::new();
        let (_, imported, _) = unpack_world_for_import(&bytes, &mut world).unwrap();
        assert!(imported.sign_writers.is_empty());
        let SavedSlot::Book { data } = &imported.inventory[0] else { panic!("a book") };
        assert_eq!(data.writer, None);
        assert_eq!(data.page(0), "Directions");
        crate::save::apply_world_save_state(&mut world, &imported);
        for x in [1, 2] {
            let sign = world.sign_at((x, 80, 0)).unwrap();
            assert_eq!(sign.text, "Sign text");
            assert!(!Reader::blocked(Some(me)).shows(sign.writer.as_ref()));
            assert!(!Reader::approved(Some(me), vec![me]).shows(sign.writer.as_ref()));
        }
    }

    /// The 2026-12 security review (B6): a waypoint's name is typed text with no writer on record, so an import
    /// keeps the markers under the game's own names.
    #[test]
    fn an_import_carries_no_typed_waypoint_name() {
        use crate::waypoint::{Waypoint, WaypointKind};
        let mut save = minimal_world_save(1);
        let pin = |id, name: &str, kind| Waypoint { id, name: name.into(), pos: [10, 64, -3], colour: [1, 2, 3], kind };
        save.waypoints = vec![
            pin(0, "meet me at the oak", WaypointKind::Manual),
            pin(1, "Death but really a message", WaypointKind::Death),
            pin(2, "home", WaypointKind::Manual),
        ];
        let bytes = pack_world(&WorldMeta::new("pins"), &save, &World::new(), &[]).unwrap();
        let (_, local, _) = unpack_world_to_play(&bytes, &mut World::new()).unwrap();
        assert_eq!(local.waypoints, save.waypoints, "a world of this machine's keeps its names");
        let (_, imported, _) = unpack_world_for_import(&bytes, &mut World::new()).unwrap();
        let names: Vec<&str> = imported.waypoints.iter().map(|w| w.name.as_str()).collect();
        assert_eq!(names, ["Pin 1", "Death (10, -3)", "Pin 2"]);
        assert_eq!(imported.waypoints.iter().map(|w| (w.id, w.pos, w.kind)).collect::<Vec<_>>(),
            save.waypoints.iter().map(|w| (w.id, w.pos, w.kind)).collect::<Vec<_>>(), "the markers themselves stay");
    }

    /// The 2026-12 security review (E1 2): a "the game's" mark from a file stays only on words this build
    /// writes itself (a handover receive keeps it the same way), and a scenario comes in only as this build ships
    /// it, since its names are drawn on the challenge board.
    #[test]
    fn an_import_keeps_the_game_mark_only_on_the_builds_own_words() {
        use crate::save::{SavedSign, SavedSignWriter};
        use crate::writing::Writer;
        let ours = crate::millrace::SIGN_TEXTS[0];
        let mut save = minimal_world_save(1);
        for (x, text) in [(1, ours), (2, "meet me at the oak")] {
            let mut data = crate::sign::SignData::new();
            data.set_text(text);
            save.signs.push(SavedSign { x, y: 80, z: 0, data });
            save.sign_writers.push(SavedSignWriter { x, y: 80, z: 0, writer: Writer::Game });
        }
        let mut meta = WorldMeta::new("marks");
        let mut theirs = crate::scenario::satori_rush_def();
        theirs.display_name = "meet me at the oak".into();
        meta.scenario_def = Some(theirs.to_json().unwrap());
        let bytes = pack_world(&meta, &save, &World::new(), &[]).unwrap();
        let (meta_in, imported, _) = unpack_world_for_import(&bytes, &mut World::new()).unwrap();
        assert_eq!(imported.sign_writers, vec![SavedSignWriter { x: 1, y: 80, z: 0, writer: Writer::Game }]);
        assert_eq!(meta_in.scenario_def, None, "a changed scenario is not the build's");

        meta.scenario_def = Some(crate::scenario::satori_rush_def().to_json().unwrap());
        let bytes = pack_world(&meta, &save, &World::new(), &[]).unwrap();
        let (meta_in, _, _) = unpack_world_for_import(&bytes, &mut World::new()).unwrap();
        assert_eq!(meta_in.scenario_def, meta.scenario_def, "the build's own scenario comes in");
    }

    /// A Satori Rush world saved by 0.7.2 (its definition had no arena pad yet) imports with its run.
    #[test]
    fn an_imported_0_7_2_satori_rush_world_keeps_its_run() {
        let save = minimal_world_save(1);
        let mut meta = WorldMeta::new("rush");
        meta.scenario_def = Some(crate::scenario::SATORI_RUSH_0_7_2_SAVED.to_string());
        let bytes = pack_world(&meta, &save, &World::new(), &[]).unwrap();
        let (meta_in, _, _) = unpack_world_for_import(&bytes, &mut World::new()).unwrap();
        assert_eq!(meta_in.scenario_def, meta.scenario_def, "the released scenario comes in");
    }

    #[test]
    fn only_the_local_trials_layout_restores_the_game_mark_on_an_imported_sign() {
        let layout = crate::trials_island_build::layout_for(&crate::trials::TrialBests::default());
        let sign = layout.signs.first().expect("island sign");
        let [x, y, z] = sign.pos;
        let mut save = minimal_world_save(1);
        let mut data = crate::sign::SignData::new();
        data.set_text("From the file");
        save.signs.push(crate::save::SavedSign { x, y, z, data });
        save.sign_writers.push(crate::save::SavedSignWriter { x, y, z, writer: crate::writing::Writer::Game });
        let bytes = pack_world(&WorldMeta::new("island"), &save, &World::new(), &[]).unwrap();
        let mut world = World::new();
        let (_, imported, _) = unpack_world_for_import(&bytes, &mut world).unwrap();
        crate::save::apply_world_save_state(&mut world, &imported);
        assert_eq!(world.sign_at((x, y, z)).unwrap().writer, None);
        let side = crate::chunk::CHUNK_SIZE as i32;
        crate::trials_island_build::apply_column(&mut world, &layout, x.div_euclid(side), z.div_euclid(side));
        let restored = world.sign_at((x, y, z)).unwrap();
        assert_eq!(restored.text, sign.text);
        assert_eq!(restored.writer, Some(crate::writing::Writer::Game));
    }

    /// Tier 3 S9-1 fix round (review major) — a Work Plaque or a Ribbon is never an item: an export writes none
    /// that a save's containers hold (its `world.dat` is byte for byte the export of the save without them), and
    /// an import of a file that still carries them restores none; the stones beside them travel.
    #[test]
    fn export_and_import_carry_no_never_item_stack() {
        use crate::works::fixtures::{plant_containers, planted_left};
        let world = World::new();
        let meta = WorldMeta::new("never-items-x");
        let planted = || {
            let mut s = minimal_world_save(1);
            plant_containers(&mut s);
            s
        };
        let mut clean = planted();
        for c in &mut clean.chests {
            c.data.slots.iter_mut().for_each(|s| if s.as_ref().is_some_and(|s| matches!(s.item, crate::item::Item::Block(b) if crate::works::never_an_item(b))) { *s = None });
        }
        for d in &mut clean.dispensers {
            d.data.chest.slots.iter_mut().for_each(|s| if s.as_ref().is_some_and(|s| matches!(s.item, crate::item::Item::Block(b) if crate::works::never_an_item(b))) { *s = None });
        }
        for f in &mut clean.item_frames {
            f.data.item = None;
        }
        for g in &mut clean.graves {
            g.data.slots.iter_mut().for_each(|s| if s.as_ref().is_some_and(|s| matches!(s.item, crate::item::Item::Block(b) if crate::works::never_an_item(b))) { *s = None });
        }
        assert_eq!(planted_left(&clean), (0, 7));
        let exported = pack_world_for_export(&meta, planted(), &world, &[]).expect("pack");
        let expected = pack_world_for_export(&meta, clean, &world, &[]).expect("pack");
        assert_eq!(archive_member(&exported, "world.dat"), archive_member(&expected, "world.dat"), "the export carries none");
        let owner = pack_world(&meta, &planted(), &world, &[]).expect("pack");
        let (_, imported, _) = unpack_world_for_import(&owner, &mut World::new()).expect("import");
        assert_eq!(planted_left(&imported), (0, 7), "an import restores none, and every stone");
    }

    /// Living world Tier 2 S4 — the Plan build counts hold no identities, so
    /// an export and an import keep them (unlike the author table).
    #[test]
    fn export_and_import_keep_the_plan_build_counts() {
        let world = World::new();
        let meta = WorldMeta::new("plan-builds-x");
        let rows = Some(crate::plan_builds::SavedPlanBuilds { rows: vec![([3; 32], 2, 1)] });
        let mut save = minimal_world_save(1);
        save.plan_builds = rows.clone();
        let exported = pack_world_for_export(&meta, save, &world, &[]).expect("pack");
        let (_, shared, _) = unpack_world(&exported, &mut World::new()).expect("unpack");
        assert_eq!(shared.plan_builds, rows, "an export keeps the counts");
        let (_, imported, _) = unpack_world_for_import(&exported, &mut World::new()).expect("import");
        assert_eq!(imported.plan_builds, rows, "and so does an import");
    }

    /// Living world Tier 2 S5 — when each Plot owner was last here holds npubs
    /// and times: an export and an import carry none, the owner's own blob keeps it.
    #[test]
    fn export_and_import_drop_the_plot_succession_table() {
        let world = World::new();
        let meta = WorldMeta::new("succession-x");
        let table = Some(crate::succession::SavedSuccession {
            last_seen: vec![("npub1owner".into(), 1_800_000_000)],
            passed_on: vec![(0, 64, 0)],
            last_running: 1_800_000_100,
        });
        let mut save = minimal_world_save(1);
        save.plot_succession = table.clone();
        let kept = pack_world(&meta, &save, &world, &[]).expect("pack");
        let (_, owner_copy, _) = unpack_world(&kept, &mut World::new()).expect("unpack");
        assert_eq!(owner_copy.plot_succession, table, "the owner's own blob keeps it");
        let exported = pack_world_for_export(&meta, save, &world, &[]).expect("pack");
        let (_, shared, _) = unpack_world(&exported, &mut World::new()).expect("unpack");
        assert!(shared.plot_succession.is_none(), "an export never carries when anyone was last here");
        let mut handed = minimal_world_save(1);
        handed.plot_succession = table;
        let blob = pack_world(&meta, &handed, &world, &[]).expect("pack");
        let (_, imported, _) = unpack_world_for_import(&blob, &mut World::new()).expect("import");
        assert!(imported.plot_succession.is_none(), "an import never adopts a file's table");
    }

    /// Living world Tier 2 S7 — a Site Board's list holds no identities (a job is
    /// a number, a tick a bool), so a shared world file carries it and an import
    /// adopts it, with the boards' blocks.
    #[test]
    fn export_and_import_keep_the_site_boards() {
        let world = World::new();
        let meta = WorldMeta::new("boards-x");
        let mut boards = std::collections::BTreeMap::new();
        let mut b = crate::site_board::SiteBoard::default();
        crate::site_board::apply(&mut b, crate::site_board::Op::add(crate::site_board::Job::BuildRoof)).unwrap();
        boards.insert((2, 64, 2), b);
        let table = crate::site_board::to_saved(&boards);
        let mut save = minimal_world_save(1);
        save.site_boards = table.clone();
        let exported = pack_world_for_export(&meta, save, &world, &[]).expect("pack");
        let (_, shared, _) = unpack_world(&exported, &mut World::new()).expect("unpack");
        assert_eq!(shared.site_boards, table, "an export keeps the job lists");
        let (_, imported, _) = unpack_world_for_import(&exported, &mut World::new()).expect("import");
        assert_eq!(imported.site_boards, table, "and so does an import");
    }

    #[test]
    fn import_discards_incoming_secret_and_gets_a_fresh_one() {
        let world = World::new();
        let mut meta = WorldMeta::new("secret-y");
        meta.pop_secret = Some([9u8; 32]);
        let save = minimal_world_save(1);
        // Even a (hand-crafted / pre-fix) archive that still carries a secret.
        let bytes = pack_world(&meta, &save, &world, &[]).expect("pack");
        let (imp, _, _) = unpack_world_for_import(&bytes, &mut World::new()).expect("unpack");
        let got = imp.pop_secret.expect("an import is given a fresh secret");
        assert_ne!(got, [9u8; 32], "an import must not keep the source's secret");
        // A stripped archive also gets one.
        let exp = pack_world_for_export(&meta, minimal_world_save(1), &world, &[]).expect("pack");
        let (imp2, _, _) = unpack_world_for_import(&exp, &mut World::new()).expect("unpack");
        assert!(imp2.pop_secret.is_some());
        assert_ne!(imp2.pop_secret, Some([9u8; 32]));
    }

    #[test]
    fn round_trip_preserves_blocks_and_meta() {
        // Build a small world with a few known blocks at distinct coords.
        let mut world = World::new();
        world.set_block(0, 0, 0, block::STONE);
        world.set_block(1, 0, 0, block::DIRT);
        world.set_block(0, 1, 0, block::GRASS);
        // A block in a different chunk to exercise multi-chunk archiving.
        world.set_block(16, 0, 0, block::COAL_ORE);

        let meta = WorldMeta::new("rt-test");
        let save = minimal_world_save(42);

        // Pack → Vec<u8>.
        let bytes = pack_world(&meta, &save, &world, &[])
            .expect("pack_world failed");
        assert!(!bytes.is_empty(), "archive should be non-empty");

        // Unpack into a fresh world.
        let mut fresh = World::new();
        let (meta2, save2, _images) = unpack_world(&bytes, &mut fresh)
            .expect("unpack_world failed");

        // Check metadata survived the round-trip.
        assert_eq!(meta2.display_name, "rt-test");
        assert_eq!(save2.seed, 42);

        // Check blocks in the first chunk.
        assert_eq!(fresh.get_block(0, 0, 0), block::STONE,
            "STONE at (0,0,0) must survive round-trip");
        assert_eq!(fresh.get_block(1, 0, 0), block::DIRT,
            "DIRT at (1,0,0) must survive round-trip");
        assert_eq!(fresh.get_block(0, 1, 0), block::GRASS,
            "GRASS at (0,1,0) must survive round-trip");
        // An unset position must be AIR.
        assert_eq!(fresh.get_block(5, 5, 5), block::AIR,
            "unset block must unpack as AIR");

        // Check the block in the second chunk.
        assert_eq!(fresh.get_block(16, 0, 0), block::COAL_ORE,
            "COAL_ORE at (16,0,0) (different chunk) must survive round-trip");
    }

    #[test]
    fn exhibits_survive_pack_unpack_round_trip() {
        use crate::exhibit::{Exhibit, Presentation};
        let world = World::new();
        let meta = WorldMeta::new("gallery-rt");
        let mut save = minimal_world_save(7);
        save.exhibits = vec![Exhibit {
            x: 4,
            y: 65,
            z: -2,
            presentation: Presentation::Standing,
            image_ref: "statue.png".to_string(),
            width: 1.5,
            height: 3.0,
            yaw: 0.78,
            label: "The Sentinel".to_string(),
            link: None,
            sku: None,
            price: None,
        }];

        // The gallery fix (build spec §2.3): the exhibit's IMAGE bytes travel
        // inside the archive, not just the placement.
        let img_bytes = b"\x89PNG\r\n\x1a\n fake image payload".to_vec();
        let images = vec![ExhibitImage {
            image_ref: "statue.png".to_string(),
            bytes: img_bytes.clone(),
        }];

        let bytes = pack_world(&meta, &save, &world, &images).expect("pack");
        let mut fresh = World::new();
        let (_, save2, images2) = unpack_world(&bytes, &mut fresh).expect("unpack");

        assert_eq!(save2.exhibits.len(), 1, "exhibit must survive round-trip");
        let e = &save2.exhibits[0];
        assert_eq!(e.presentation, Presentation::Standing);
        assert_eq!(e.image_ref, "statue.png");
        assert_eq!(e.label, "The Sentinel");
        assert!((e.width - 1.5).abs() < 1e-6 && (e.height - 3.0).abs() < 1e-6);

        // The image file came back byte-for-byte under its ref.
        assert_eq!(images2.len(), 1, "exhibit image must survive round-trip");
        assert_eq!(images2[0].image_ref, "statue.png");
        assert_eq!(images2[0].bytes, img_bytes, "image bytes must be identical");
    }

    #[test]
    fn pack_skips_exhibit_image_with_unsafe_ref() {
        // A traversal-style ref must not produce an escaping tar member; it's
        // sanitised to empty and skipped on pack.
        let world = World::new();
        let meta = WorldMeta::new("g");
        let save = minimal_world_save(1);
        let images = vec![ExhibitImage {
            image_ref: "../../etc/passwd".to_string(),
            bytes: b"nope".to_vec(),
        }];
        let bytes = pack_world(&meta, &save, &world, &images).expect("pack");
        let mut fresh = World::new();
        let (_, _, images2) = unpack_world(&bytes, &mut fresh).expect("unpack");
        assert!(images2.is_empty(), "unsafe-ref image must be dropped, not carried");
    }

    #[test]
    fn empty_world_round_trips() {
        // An empty world should still pack and unpack cleanly (no chunks emitted).
        let world = World::new();
        let meta = WorldMeta::new("empty");
        let save = minimal_world_save(0);

        let bytes = pack_world(&meta, &save, &world, &[]).expect("pack empty world");
        let mut fresh = World::new();
        let (meta2, _, _) = unpack_world(&bytes, &mut fresh).expect("unpack empty world");
        assert_eq!(meta2.display_name, "empty");
        // All blocks default to AIR.
        assert_eq!(fresh.get_block(0, 0, 0), block::AIR);
    }

    /// A shared world's exhibits AND their image bytes survive the real
    /// export → import pair (`pack_world_for_export` → `unpack_world_for_import`),
    /// which is how an external world pack (e.g. the art Gallery `.axeworld`)
    /// reaches a player. Two images, one reused by two exhibits.
    #[test]
    fn exhibit_world_survives_export_then_import() {
        use crate::exhibit::{Exhibit, Presentation};
        let mut world = World::new();
        world.set_block(3, 80, 0, block::SANDSTONE);
        let mut meta = WorldMeta::new("two-piece-show");
        meta.game_mode = "adventure".into();
        meta.time_lock = "day".into();
        meta.mobs_enabled = false;
        let mut save = minimal_world_save(11);
        let wall = |x: i32, image_ref: &str, label: &str| Exhibit {
            x,
            y: 81,
            z: 0,
            presentation: Presentation::Wall,
            image_ref: image_ref.to_string(),
            width: 1.7,
            height: 1.7,
            yaw: std::f32::consts::FRAC_PI_2,
            label: label.to_string(),
            link: None,
            sku: None,
            price: None,
        };
        save.exhibits = vec![
            wall(4, "one.jpg", "One - Artist A"),
            wall(4, "one-plaque.jpg", ""),
            wall(6, "two.jpg", "Two - Artist B"),
        ];
        let one: Vec<u8> = (0..40_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let two: Vec<u8> = (0..90_000u32).map(|i| (i * 13 % 241) as u8).collect();
        let images = vec![
            ExhibitImage { image_ref: "one.jpg".into(), bytes: one.clone() },
            ExhibitImage { image_ref: "one-plaque.jpg".into(), bytes: two.clone() },
            ExhibitImage { image_ref: "two.jpg".into(), bytes: two.clone() },
        ];

        let exhibits_before = save.exhibits.clone();
        let bytes = pack_world_for_export(&meta, save, &world, &images).expect("export");
        let mut fresh = World::new();
        let (meta2, save2, images2) =
            unpack_world_for_import(&bytes, &mut fresh).expect("import");

        assert_eq!(save2.exhibits, exhibits_before, "exhibits must be identical");
        assert_eq!(images2, images, "image bytes must be identical, in order");
        for e in &save2.exhibits {
            assert!(
                exhibit_bytes_for(&images2, &e.image_ref).is_some(),
                "{} does not resolve",
                e.image_ref
            );
        }
        assert_eq!(meta2.game_mode, "adventure");
        assert_eq!(meta2.time_lock, "day");
        assert!(!meta2.mobs_enabled);
        assert_eq!(fresh.get_block(3, 80, 0), block::SANDSTONE);
    }

    // ── world.dat format-version footer (gap-audit T1-7, Spec 02 §8.4) ──

    /// The raw bytes of one archive member.
    fn archive_member(blob: &[u8], name: &str) -> Vec<u8> {
        let tar = crate::save::read_bounded(GzDecoder::new(blob), MAX_IMPORT_DECOMPRESSED_BYTES)
            .unwrap();
        let mut ar = tar::Archive::new(&tar[..]);
        for entry in ar.entries().unwrap() {
            let mut entry = entry.unwrap();
            if entry.path().unwrap().to_string_lossy() == name {
                let mut out = Vec::new();
                entry.read_to_end(&mut out).unwrap();
                return out;
            }
        }
        panic!("no {name} in archive");
    }

    /// A `.axeworld` holding `world_dat` verbatim (e.g. one from a newer build).
    pub(crate) fn archive_with_world_dat(meta: &WorldMeta, world_dat: &[u8]) -> Vec<u8> {
        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        {
            let mut ar = tar::Builder::new(&mut gz);
            for (path, bytes) in [
                ("world_meta.json", serde_json::to_vec(meta).unwrap()),
                ("world.dat", world_dat.to_vec()),
            ] {
                let mut header = tar::Header::new_gnu();
                header.set_size(bytes.len() as u64);
                header.set_mode(0o644);
                header.set_cksum();
                ar.append_data(&mut header, path, &bytes[..]).unwrap();
            }
            ar.finish().unwrap();
        }
        gz.finish().unwrap()
    }

    #[test]
    fn pack_world_writes_the_footer() {
        let blob = pack_world(&WorldMeta::new("f"), &minimal_world_save(5), &World::new(), &[])
            .unwrap();
        let dat = archive_member(&blob, "world.dat");
        assert_eq!(
            crate::save_format::split_save_footer(&dat).1,
            Some(crate::save_format::SAVE_FORMAT_VERSION)
        );
    }

    #[test]
    fn footer_89_web_play_keeps_the_work_and_a_shared_copy_uses_92_without_credits() {
        use crate::save_format::{footer_bytes, split_save_footer};
        use crate::works::{save as works, testing};

        let mut save = minimal_world_save(77);
        let work = testing::raised(crate::places::state::PlaceKey::new(0, 0), (8, 80, 8));
        assert!(!work.keys().is_empty());
        save.works = works::encode(&testing::field(vec![work.clone()]));
        let mut old = crate::save::body_before_library_shelves(&bincode::serialize(&save).unwrap());
        old.extend_from_slice(&footer_bytes(89));
        let blob = archive_with_world_dat(&WorldMeta::new("Harbour"), &old);
        let (_, local, _) = unpack_world_to_play(&blob, &mut World::new()).unwrap();
        assert_eq!(local.works, save.works);
        let shared = strip_for_web_share(&blob, None, None, WebExport::Lobby).unwrap();
        let dat = archive_member(&shared, "world.dat");
        assert_eq!(split_save_footer(&dat).1, Some(92));
        let exported = crate::save::read_world_save(&dat).unwrap();
        let (_, imported, _) = unpack_world_for_import(&blob, &mut World::new()).unwrap();
        for copy in [exported, imported] {
            let rows = works::decode(copy.works.as_ref().unwrap()).unwrap().works;
            assert_eq!(rows.len(), 1);
            assert_eq!((rows[0].id, &rows[0].raisings), (work.id, &work.raisings));
            assert!(rows[0].keys().is_empty());
        }
    }

    /// Web, cloud, `.axeworld` and `.axeprofile` imports all unpack through here:
    /// a world from a newer build is refused with the lobby message, and a
    /// footer-less archive from an older build still opens.
    #[test]
    fn unpack_refuses_a_world_from_a_newer_build() {
        let meta = WorldMeta::new("n");
        let mut newer = bincode::serialize(&minimal_world_save(5)).unwrap();
        newer.extend_from_slice(&crate::save_format::footer_bytes(
            crate::save_format::SAVE_FORMAT_VERSION + 1,
        ));
        let blob = archive_with_world_dat(&meta, &newer);
        let err = unpack_world(&blob, &mut World::new()).err().expect("refused");
        assert!(crate::save_format::is_newer_world_error(&err), "{err}");
        let err = unpack_world_to_play(&blob, &mut World::new()).err().expect("refused");
        assert!(crate::save_format::is_newer_world_error(&err), "{err}");
        for path in [WebExport::Lobby, WebExport::UpgradeBackup] {
            let err = strip_for_web_share(&blob, None, None, path).expect_err("a backup cannot strip a future footer");
            assert!(crate::save_format::is_newer_world_error(&err), "{err}");
        }
        let err = unpack_world_for_import(&blob, &mut World::new()).err().expect("refused");
        assert!(crate::save_format::is_newer_world_error(&err), "{err}");

        let legacy = archive_with_world_dat(&meta, &bincode::serialize(&minimal_world_save(6)).unwrap());
        let (_, save, _) = unpack_world(&legacy, &mut World::new()).expect("footer-less loads");
        assert_eq!(save.seed, 6);
    }

    /// Preserve a valid world and edited chunk alongside a broken neighbour.
    fn archives_with_and_without_damage() -> (Vec<u8>, Vec<u8>) {
        let mut good = World::new();
        good.set_block(3, 64, 5, block::BEDROCK);
        let packed = pack_world(&WorldMeta::new("d"), &minimal_world_save(5), &good, &[]).unwrap();
        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        {
            let mut ar = tar::Builder::new(&mut gz);
            for (path, bytes) in [
                ("world_meta.json", archive_member(&packed, "world_meta.json")),
                ("world.dat", archive_member(&packed, "world.dat")),
                ("chunks/0_4_0.chunk", archive_member(&packed, "chunks/0_4_0.chunk")),
                ("chunks/1_4_1.chunk", vec![7u8; 100]),
            ] {
                let mut header = tar::Header::new_gnu();
                header.set_size(bytes.len() as u64);
                header.set_mode(0o644);
                header.set_cksum();
                ar.append_data(&mut header, path, &bytes[..]).unwrap();
            }
            ar.finish().unwrap();
        }
        (gz.finish().unwrap(), packed)
    }

    #[test]
    fn web_upgrade_backup_refuses_one_damaged_chunk_and_any_skipped_world() {
        let (damaged, intact) = archives_with_and_without_damage();
        let backup = WebExport::UpgradeBackup;
        let err = strip_for_web_share(&damaged, None, None, backup).unwrap_err();
        assert_eq!(err, "chunks/1_4_1.chunk is damaged");
        // A read failure counts towards the total. Refuse before handing
        // anything to the browser even if every other world could be read.
        assert_eq!(profile_repack_failure("bank", &err), Ok(()));
        assert!(backup.check_skipped(1).unwrap_err().contains("Could not read 1 of"));
        assert!(backup.check_skipped(2).unwrap_err().contains("Could not read 2 of"));
        backup.check_skipped(0).unwrap();

        for (path, source) in [(backup, &intact), (WebExport::Lobby, &damaged)] {
            let bytes = strip_for_web_share(source, Some("Bank"), Some("River"), path).unwrap();
            let mut recovered = World::new();
            let (meta, _, _) = unpack_world_to_play(&bytes, &mut recovered).unwrap();
            assert_eq!(meta.display_name, "Bank");
            assert_eq!(meta.description, "River");
            assert_eq!(recovered.get_block(3, 64, 5), block::BEDROCK);
        }
        WebExport::Lobby.check_skipped(1).expect("lobby salvage stays available");
    }

    /// The web PLAY path (Spec 02 §8.4) refuses a damaged chunk. Import
    /// can skip it because the original file stays on disk.
    #[test]
    fn play_unpack_refuses_a_damaged_chunk_that_import_skips() {
        let (blob, packed) = archives_with_and_without_damage();

        let err = unpack_world_to_play(&blob, &mut World::new()).err().expect("refused");
        assert_eq!(err, "chunks/1_4_1.chunk is damaged");
        let mut lenient = World::new();
        unpack_world(&blob, &mut lenient).expect("import skips the damaged chunk");
        assert_eq!(lenient.get_block(3, 64, 5), block::BEDROCK);
        // An intact archive plays.
        unpack_world_to_play(&packed, &mut World::new()).expect("an intact world plays");
    }

    /// The uncompressed tar of a packed archive.
    fn tar_of(blob: &[u8]) -> Vec<u8> {
        crate::save::read_bounded(GzDecoder::new(blob), MAX_IMPORT_DECOMPRESSED_BYTES).expect("gunzips")
    }

    /// [D] (S3, review of C4, 2026-11-19): `pack_world` refuses a tar over the reader's limit,
    /// counting headers, padding and the trailer, so a blob the reader would refuse never replaces
    /// the last playable copy. The limit is a parameter of the inner function; the boundary is the
    /// exact tar length.
    #[test]
    fn pack_refuses_a_world_whose_tar_passes_the_limit() {
        let mut world = World::new();
        world.set_block(0, 64, 0, block::STONE);
        world.set_block(16, 64, 0, block::DIRT);
        let meta = WorldMeta::new("big");
        let save = minimal_world_save(3);

        let (open, measured) = pack_world_within(&meta, &save, &world, &[], u64::MAX, Blocks::AsTheyAre).expect("no limit");
        let tar_len = tar_of(&open).len() as u64;
        assert_eq!(measured, tar_len);
        assert_ne!(measured, open.len() as u64, "the limit applies before gzip");
        // Two chunk members of 8,704 bytes (and a 512-byte header each) are in it, and the trailer.
        assert!(tar_len > 2 * (8_704 + 512) + 1_024, "the tar holds the members and the trailer: {tar_len}");

        // Exactly at the limit packs (to the same bytes); one byte under is refused.
        let at = pack_world_within(&meta, &save, &world, &[], tar_len, Blocks::AsTheyAre).expect("a tar at the limit packs");
        assert_eq!(at.0, open);
        assert_eq!(at.1, tar_len);
        let err = pack_world_within(&meta, &save, &world, &[], tar_len - 1, Blocks::AsTheyAre).err().expect("one byte over is refused");
        assert!(err.contains("too large") && err.contains("nothing was changed"), "{err}");
        // The bytes before the trailer alone are under the limit, so the trailer is counted too.
        assert!(pack_world_within(&meta, &save, &world, &[], tar_len - 1_024, Blocks::AsTheyAre).is_err());
        // A far lower limit is refused as well, with the same plain line.
        let low = pack_world_within(&meta, &save, &world, &[], 1_000, Blocks::AsTheyAre).err().expect("refused");
        assert!(low.contains("too large"), "{low}");

        // The public funnel packs a world this size under the real limit.
        assert_eq!(pack_world(&meta, &save, &world, &[]).expect("packs"), open);
    }

    #[test]
    fn a_browser_retry_with_the_book_in_the_offhand_keeps_every_page() {
        use crate::item::{Item, ItemStack};
        use crate::save_headroom::Notice;

        let world = World::new();
        let meta = WorldMeta::new("book");
        let mut seat = crate::player_slot::PlayerSlot::new(0, glam::Vec3::ZERO, 1.0);
        let item = ItemStack {
            item: Item::Book(Box::new(crate::book::BookData {
                pages: vec!["a".repeat(crate::book::PAGE_MAX_CHARS); 4],
                ..Default::default()
            })),
            count: 1,
        };
        seat.inventory.set_slot(9, Some(item.clone()));
        let pack = |seat: &crate::player_slot::PlayerSlot, limit| {
            let save = crate::save::try_build_world_save(&world, std::slice::from_ref(seat), 1, &[], &[], None, None)?;
            pack_world_within(&meta, &save, &world, &[], limit, Blocks::AsTheyAre)
        };
        let limit = pack(&seat, MAX_IMPORT_DECOMPRESSED_BYTES).unwrap().1 - 1;
        assert!(pack(&seat, limit).unwrap_err().starts_with(PACK_SIZE_REFUSAL_LEAD));
        let advice = Notice::refused(std::slice::from_ref(&seat)).message();
        assert!(advice.contains("book from bag row 1, slot 1"));
        let mut cursor = seat.inventory.take_slot(9);
        crate::hands::click_offhand(&mut seat.offhand, &mut cursor, false);
        assert!(cursor.is_none());
        let (blob, length) = pack(&seat, limit).expect("fits the very same archive cap");
        assert!(length <= limit);
        let (_, saved, _) = unpack_world_to_play(&blob, &mut World::new()).expect("ordinary local open");
        assert!(matches!(saved.players[0].inventory[9], crate::save::SavedSlot::Empty));
        assert_eq!(crate::save::restore_offhand(saved.player_offhands.as_ref(), 0), Some(item));
    }

    /// [D] (S3, review of C3r, 2026-11-19): a size refusal of any listed world refuses the whole profile
    /// export, naming the world, before the download bridge is called (the web export reads the verdict
    /// through `profile_repack_failure`, the one decision; the bridge call itself is wasm-only). A refusal
    /// that is not about the world's content (a blob that would not read) still only skips the world.
    #[test]
    fn a_size_refusal_refuses_the_whole_profile_export_naming_the_world() {
        let mut world = World::new();
        world.set_block(0, 64, 0, block::STONE);
        let meta = WorldMeta::new("big");
        let size = pack_world_within(&meta, &minimal_world_save(3), &world, &[], 1_000, Blocks::AsTheyAre).err().expect("over the limit");
        assert!(size.starts_with(PACK_SIZE_REFUSAL_LEAD), "{size}");
        let refusal = profile_repack_failure("Castle", &size).expect_err("a size refusal refuses the export");
        assert!(refusal.contains("Castle") && refusal.contains("No profile backup was made"), "{refusal}");
        // The Plan author preflight still refuses, naming the world.
        let plan = profile_repack_failure("Castle", crate::world_export::PLAN_AUTHOR_REFUSAL).expect_err("refused");
        assert!(plan.contains("Castle") && plan.starts_with(crate::world_export::PLAN_AUTHOR_REFUSAL), "{plan}");
        // A blob that would not read is skipped and counted, as before.
        assert_eq!(profile_repack_failure("Castle", "not a gzip stream"), Ok(()));
    }

    /// [D] (S3, review of C3r, 2026-11-19): anchor rows follow no hash order in any save builder. Two
    /// equivalent worlds whose ten construction anchors were inserted in opposite orders (each map has its own
    /// hash state) save to the same `world.dat` bytes through the handover's record, the manual save and the
    /// autosave.
    #[test]
    fn two_equivalent_worlds_with_their_anchors_inserted_in_opposite_orders_save_the_same_bytes() {
        let anchor = |at: (i32, i32, i32)| crate::plan::ConstructionAnchorData {
            plan: crate::plan::PlanData::debug_3x3_stone(),
            rotations: 0,
            anchor: at,
            placed_index: 0,
            locked_materials: vec![crate::item::ItemStack::new_block(block::STONE, 9)],
            is_creative_build: false,
            pace_divider: 1,
            pace_counter: 0,
            builder_credit: None,
        };
        let spots: Vec<(i32, i32, i32)> = (0..10).map(|i| (i * 40 + 3, 64, 7 - i)).collect();
        let build = |order: &[(i32, i32, i32)]| {
            let mut w = World::new();
            for &at in order {
                w.construction_anchors.insert(at, anchor(at));
            }
            w
        };
        let mut backwards = spots.clone();
        backwards.reverse();
        let (a, b) = (build(&spots), build(&backwards));
        let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(0.0, 70.0, 0.0), 1.0);
        let slots = std::slice::from_ref(&slot);
        let record = |w: &World| {
            let save = crate::save::build_world_save(w, slots, 42, &[], &[], None, None).expect("a record");
            crate::save_format::encode_world_save(&save).expect("encodes")
        };
        assert_eq!(record(&a), record(&b), "the handover's record (and the manual save's) is canonical");
        let _root = crate::save::WorldsRootGuard::new("c3s-anchor-order");
        for (name, w) in [("anchors-a", &a), ("anchors-b", &b)] {
            crate::save::save_world(name, w, slots, 42, &[], &[], None, None).expect("saves");
            crate::save::autosave_world(name, w, slots, 42, &[], &[], None, None).expect("autosaves");
        }
        let read = |name: &str, rel: &str| std::fs::read(crate::save::world_dir(name).join(rel)).expect("a world.dat");
        assert_eq!(read("anchors-a", "world.dat"), read("anchors-b", "world.dat"), "the manual save");
        assert_eq!(read("anchors-a", "autosave/world.dat"), read("anchors-b", "autosave/world.dat"), "the autosave");
    }

    /// A `.axeworld` holding one GNU sparse member that claims `real` bytes of zeros and stores none.
    fn sparse_archive(real: u64) -> Vec<u8> {
        let octal = |n: u64| {
            let mut f = [0u8; 12];
            f[..11].copy_from_slice(format!("{n:011o}").as_bytes());
            f
        };
        let mut header = tar::Header::new_gnu();
        header.set_path("chunks/0_0_0.chunk").unwrap();
        header.set_entry_type(tar::EntryType::GNUSparse);
        header.set_size(0);
        header.set_mode(0o644);
        {
            let gnu = header.as_gnu_mut().unwrap();
            // One block: `real` bytes of hole, then zero stored bytes (ASCII "0", which tar does not skip).
            gnu.sparse[0].offset = octal(real);
            gnu.sparse[0].numbytes = octal(0);
            gnu.realsize = octal(real);
        }
        header.set_cksum();
        let mut tar_bytes = header.as_bytes().to_vec();
        tar_bytes.extend_from_slice(&[0u8; 1024]);
        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        std::io::Write::write_all(&mut gz, &tar_bytes).unwrap();
        gz.finish().unwrap()
    }

    /// The 2026-12 security review, B1: a GNU sparse member is refused before it is read, so a ~1.5 KB archive
    /// cannot make the import allocate the gigabyte of zeros its header claims.
    #[test]
    fn a_sparse_member_is_refused_not_expanded() {
        let blob = sparse_archive(1 << 30);
        assert!(blob.len() < 2048, "the archive itself is tiny: {}", blob.len());
        let started = std::time::Instant::now();
        let err = unpack_world_for_import(&blob, &mut World::new()).err().expect("refused");
        assert_eq!(err, SPARSE_MEMBER_REFUSAL);
        assert!(started.elapsed() < std::time::Duration::from_secs(2), "nothing was expanded");
        let err = unpack_world_to_play(&blob, &mut World::new()).err().expect("the play path refuses it too");
        assert_eq!(err, SPARSE_MEMBER_REFUSAL);
    }

    /// [D] (S3, review of C4, 2026-11-19): chunk members are appended in coordinate order, so two
    /// worlds holding the same chunks, inserted in opposite orders, pack to identical tar bytes.
    #[test]
    fn pack_appends_chunks_in_coordinate_order() {
        let cells: Vec<i32> = (0..24).map(|i| (i * 7 % 24) * 16).collect();
        let build = |order: &[i32]| {
            let mut w = World::new();
            for &x in order {
                w.set_block(x, 64, (x / 16) * 16, block::STONE);
            }
            w
        };
        let mut reversed = cells.clone();
        reversed.reverse();
        let (a, b) = (build(&cells), build(&reversed));
        let meta = WorldMeta::new("order");
        let save = minimal_world_save(4);
        let pa = pack_world(&meta, &save, &a, &[]).expect("pack a");
        let pb = pack_world(&meta, &save, &b, &[]).expect("pack b");
        let (ta, tb) = (tar_of(&pa), tar_of(&pb));
        assert_eq!(ta, tb, "the same chunks pack to the same tar bytes");
        assert_eq!(pa, pb, "and to the same archive bytes");

        // The members are in ascending coordinate order.
        let mut ar = tar::Archive::new(&ta[..]);
        let keys: Vec<(i32, i32, i32)> = ar
            .entries()
            .expect("entries")
            .filter_map(|e| {
                let path = e.expect("entry").path().expect("path").to_string_lossy().to_string();
                let stem = path.strip_prefix("chunks/")?.strip_suffix(".chunk")?.to_string();
                let p: Vec<i32> = stem.split('_').map(|n| n.parse().expect("number")).collect();
                Some((p[0], p[1], p[2]))
            })
            .collect();
        assert_eq!(keys.len(), 24);
        assert!(keys.windows(2).all(|w| w[0] < w[1]), "{keys:?}");
    }
}
