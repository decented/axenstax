//! A failed manual save may have added sections after the last autosave.
//! Keep the original generation recoverable before letting a later save
//! combine the older bags with any of those newer sections (Spec 02 §8.4).
use super::*;
use crate::{bounded, chunk_record, world::World};

fn read(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    bounded::read_regular_file(path, limit)
        .map_err(|e| err(path, e))?
        .ok_or_else(|| err(path, "missing file"))
}

fn modified(path: &Path) -> Result<std::time::SystemTime, String> {
    fs::symlink_metadata(path)
        .and_then(|m| m.modified())
        .map_err(|e| err(path, e))
}

fn sections(dir: &Path) -> Result<Vec<PathBuf>, String> {
    if !exists(dir, true)? {
        return Err(err(dir, "missing section folder"));
    }
    let mut paths = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| err(dir, e))? {
        let entry = entry.map_err(|e| err(dir, e))?;
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.contains(".chunk.corrupt-") {
            return Err(err(&path, "incomplete section set"));
        }
        let Some(stem) = name.strip_suffix(".chunk") else {
            continue;
        };
        let mut parts = stem.split('_');
        for _ in 0..3 {
            let part = parts.next().unwrap_or_default();
            if !part.parse::<i32>().is_ok_and(|v| v.to_string() == part) {
                return Err(err(&path, "ambiguous section name"));
            }
        }
        if parts.next().is_some()
            || chunk_record::decode(&read(&path, chunk_record::FREE_LEN as u64)?).is_none()
        {
            return Err(err(&path, "invalid section"));
        }
        paths.push(path);
    }
    paths.sort();
    Ok(paths)
}

// A plausible file count cannot establish that the autosave still holds
// the blocks its inventories, Plans, authors and railway lines depend on.
fn check_references(save: &save::WorldSave, world: &World, meta: &save::WorldMeta) -> Result<(), String> {
    use crate::block;
    macro_rules! require_blocks {
        ($rows:expr, $kind:pat) => {
            for row in $rows {
                if !matches!(world.get_block(row.x, row.y, row.z), $kind) {
                    return Err(format!(
                        "missing autosave block at {}, {}, {}",
                        row.x, row.y, row.z
                    ));
                }
            }
        };
    }
    for c in &save.chests {
        if crate::chest::ChestTier::from_block(world.get_block(c.x, c.y, c.z)) != Some(c.data.tier)
        {
            return Err("missing or mismatched autosave chest".into());
        }
    }
    // The normal restore reconciles devices with their blocks and discards
    // mismatches, including a generator's fuel. Check before keeping files
    // aside. Use the restore's kind table so lit and moving variants agree.
    for device in &save.power_devices {
        let id = world.get_block(device.x, device.y, device.z);
        if crate::power::device_kind_for_block(id) != Some(device.data.kind) {
            return Err(format!(
                "missing or mismatched autosave power device at {}, {}, {}",
                device.x, device.y, device.z
            ));
        }
    }
    // Only the legacy pickup needs its own block. A modern Plan or sheet
    // occupies the top face of a solid floor (blueprint_attach).
    require_blocks!(&save.latent_prints, block::LATENT_PRINT);
    check_blueprints(save, world)?;
    require_blocks!(&save.furnaces, block::FURNACE | block::FURNACE_LIT);
    require_blocks!(&save.campfires, block::CAMPFIRE | block::CAMPFIRE_UNLIT);
    require_blocks!(&save.dispensers, block::DISPENSER);
    require_blocks!(&save.graves, block::GRAVE);
    require_blocks!(&save.vendors, block::VENDOR_BLOCK);
    require_blocks!(&save.tip_jars, block::TIP_JAR);
    require_blocks!(&save.auctions, block::AUCTION_BLOCK);
    require_blocks!(&save.item_frames, block::ITEM_FRAME);
    require_blocks!(&save.drying_racks, block::DRYING_RACK | block::AGING_RACK);
    require_blocks!(&save.composters, block::COMPOSTER);
    check_hives(save, world, meta)?;
    require_blocks!(&save.construction_anchors, block::CONSTRUCTION_ANCHOR);
    require_blocks!(&save.architect_plaques, block::ARCHITECT_PLAQUE);
    if let Some(gates) = &save.gates {
        require_blocks!(&gates.lines, block::GATE_ARCH);
    }
    if let Some(keep) = &save.plan_keep {
        require_blocks!(&keep.plaques, block::ARCHITECT_PLAQUE);
    }
    if let Some(authors) = &save.block_authors {
        for &(cx, cy, cz, ref cells) in &authors.chunks {
            let section = world.persistable_chunk(cx, cy, cz);
            for &(cell, _) in cells {
                let (x, y, z) = crate::authorship::local_of(cell);
                if y >= crate::chunk::CHUNK_SIZE
                    || !section
                        .is_some_and(|c| c.is_placed(x, y, z) && c.get(x, y, z) != block::AIR)
                {
                    return Err(format!(
                        "missing authored block in autosave section {cx}_{cy}_{cz}"
                    ));
                }
            }
        }
    }
    Ok(())
}

// A wild hive's contents survive even when its pristine tree column
// regenerates on entry. Never regenerate over a saved column, or use the
// generated stock instead of the saved contents.
fn check_hives(save: &save::WorldSave, world: &World, meta: &save::WorldMeta) -> Result<(), String> {
    use crate::{biome, block::BEE_HIVE, chunk::CHUNK_SIZE};
    let mut seen = std::collections::HashSet::new();
    let mut missing = std::collections::BTreeMap::<_, Vec<_>>::new();
    let cs = CHUNK_SIZE as i32;
    for hive in &save.hives {
        let (x, y, z) = (hive.x, hive.y, hive.z);
        if !(0..crate::world::WORLD_HEIGHT).contains(&y) || !seen.insert((x, y, z)) {
            return Err(format!("invalid autosave hive at {x}, {y}, {z}"));
        }
        if world.get_block(x, y, z) == BEE_HIVE {
            continue;
        }
        // Keep generation within the travel range plus a streaming margin.
        let limit = crate::commands::builtins::tp::MAX_COORD as u32 + cs as u32 * 64;
        let (cx, cz) = (x.div_euclid(cs), z.div_euclid(cs));
        if x.unsigned_abs() > limit || z.unsigned_abs() > limit
            || world.is_column_present_at(x, z)
            || (0..=crate::world::MAX_CHUNK_Y).any(|cy| world.knows_disk_chunk((cx, cy, cz)))
        {
            return Err(format!("missing autosave hive at {x}, {y}, {z}"));
        }
        missing.entry((cx, cz)).or_default().push((x, y, z));
    }
    if missing.is_empty() {
        return Ok(());
    }
    let generator = biome::Generator::from_version(save.worldgen_version.unwrap_or(biome::LEGACY_GENERATOR))?;
    if meta.seed != save.seed || meta.generator()? != generator {
        return Err("autosave hive terrain disagrees with world information".into());
    }
    let terrain = biome::BiomeGenerator::new(save.seed, generator);
    for ((cx, cz), cells) in missing {
        let mut scratch = World::new();
        scratch.apply_meta_rules(meta);
        scratch.generate_column(cx, cz, &terrain);
        for (x, y, z) in cells {
            if scratch.get_block(x, y, z) != BEE_HIVE {
                return Err(format!("no wild hive in autosave terrain at {x}, {y}, {z}"));
            }
        }
    }
    Ok(())
}

fn check_blueprints(save: &save::WorldSave, world: &World) -> Result<(), String> {
    if save.face_blueprints.is_empty() && save.face_blueprint_blanks.is_empty() {
        return Ok(());
    }
    let registry = crate::block::BlockRegistry::new();
    let mut floors = std::collections::HashSet::new();
    let plans = save.face_blueprints.iter().map(|p| (p.x, p.y, p.z, p.face));
    let blanks = save.face_blueprint_blanks.iter().map(|p| (p.x, p.y, p.z, p.face));
    for (x, y, z, face) in plans.chain(blanks) {
        // Two records for the same face would silently overwrite each other.
        if face as usize != crate::mesh::Face::Top.index()
            || !(0..crate::world::WORLD_HEIGHT).contains(&y)
            || !floors.insert((x, y, z))
        {
            return Err(format!("invalid autosave blueprint face at {x}, {y}, {z}"));
        }
        // Laying paper edits no blocks. Its natural floor can regenerate
        // (§7.5.1). Only a section actually on disk can contradict the paper.
        let (cx, cy, cz) = World::block_to_chunk(x, y, z);
        if world.persistable_chunk(cx, cy, cz).is_some() && !world.is_solid(x, y, z, &registry) {
            return Err(format!("missing autosave blueprint floor at {x}, {y}, {z}"));
        }
    }
    Ok(())
}

/// Return only after the live folder is safe to supersede. A cut before the
/// last move leaves a damaged manual record, so the next open repeats this
/// check. The complete first backup survives retries and ordinary save cleanup.
pub(crate) fn open(
    name: &str,
    world: &mut World,
    meta: &save::WorldMeta,
) -> Result<(save::WorldSave, u32, PathBuf), String> {
    let root = save::world_dir(name);
    let _lock = lock(&root)?;
    crate::handover::live::authority::open_guard(&root).map_err(|e| e.0.to_string())?;
    let auto = root.join("autosave");
    let dat = root.join("world.dat");
    let older = auto.join("world.dat");
    if pending(&root)? || !exists(&auto, true)? || exists(&root.join("chunks.new"), true)? {
        return Err("unfinished save or missing autosave".into());
    }
    // An inert preparation left by a completed recovery is safe once
    // the root has synced, just as in recover().
    if exists(&root.join(PREP), true)? {
        sync(&root)?;
    }
    // A damaged manual record cannot authenticate newer visitors' bags
    // against older chest contents. Never publish or discard their stage.
    let visitors = root.join("joiners");
    if exists(&root.join(joiner_stage::STAGED_JOINERS), true)?
        || exists(&auto.join(joiner_stage::COPIES), false)?
        || (exists(&visitors, true)?
            && fs::read_dir(&visitors)
                .map_err(|e| err(&visitors, e))?
                .next()
                .is_some())
    {
        return Err("cannot match visitor inventories to the older autosave".into());
    }
    // Recheck under the save lock. A read failure or a newer format is
    // never permission to roll a world back.
    let limit = crate::save_format::world_dat_cap() as u64;
    if !matches!(
        save::read_world_save_reporting(&read(&dat, limit)?),
        Err(save::WorldSaveError::Undecodable(_))
    ) {
        return Err("manual save changed or could not be confirmed damaged".into());
    }
    let old = modified(&older)?;
    let new = modified(&dat)?;
    if old >= new {
        return Err("uncertain save order".into());
    }
    let bytes = read(&older, limit)?;
    // Earlier records tolerate missing trailing fields, even a complete
    // loss of every player's record after the legacy inventory prefix.
    if !matches!(crate::save_format::split_save_footer(&bytes).1, Some(53..)) {
        return Err("the autosave has no verifiable full record".into());
    }
    let (save, partial) = save::read_world_save_reporting(&bytes).map_err(|e| e.to_string())?;
    if partial {
        return Err("the autosave only partly decodes".into());
    }
    let source = root.join("chunks");
    let fallback = auto.join("chunks");
    let count = sections(&fallback)?.len();
    let manual = sections(&source)?;
    if count == 0 && !manual.is_empty() {
        return Err("no autosave sections to verify".into());
    }
    let mut later = Vec::new();
    for path in &manual {
        if !exists(&fallback.join(path.file_name().unwrap()), false)? {
            let time = modified(path)?;
            if time <= old || time > new {
                return Err(err(path, "cannot tell which save owns this section"));
            }
            later.push(path);
        }
    }

    let loaded = save::load_fallback_sections(&fallback, world)?;
    if loaded as usize != count {
        return Err("missing autosave section".into());
    }
    check_references(&save, world, meta)?;
    let kept = save::copy_damaged_aside(&dat)
        .map_err(|e| format!("world.dat couldn't be kept aside ({e})"))?;
    fsync::sync_regular(&kept).map_err(|e| err(&kept, e))?;
    let backup = root.join(format!(
        "{}.chunks",
        kept.file_name().unwrap().to_string_lossy()
    ));
    save_fence::commit(&root, || {
        fs::create_dir(&backup).map_err(|e| err(&backup, e))?;
        for batch in manual.chunks(BATCH) {
            let mut copies = Vec::new();
            for path in batch {
                copies.extend(pin(path, &backup.join(path.file_name().unwrap()))?);
            }
            sync_copies(copies)?;
        }
        sync(&backup)?;
        sync(&root)
    })?;
    // Keep the whole snapshot above, including the shared sections a future
    // save can overwrite. Only proven later additions leave the live scan.
    isolate(&source, &backup, &later)?;
    save::apply_world_save_state(world, &save);
    Ok((save, loaded, kept))
}

fn isolate(source: &Path, backup: &Path, later: &[&PathBuf]) -> Result<(), String> {
    save_fence::commit(source, || {
        let mut moved: Vec<(&Path, PathBuf)> = Vec::new();
        for path in later {
            let to = backup
                .join(path.file_name().unwrap())
                .with_extension("later");
            if let Err(e) = fs::rename(path, &to) {
                for (from, to) in moved.into_iter().rev() {
                    fs::rename(&to, from).map_err(|e| err(&to, e))?;
                }
                return Err(err(path, e));
            }
            moved.push((path.as_path(), to));
        }
        sync(backup)?;
        sync(source)
    })
}
