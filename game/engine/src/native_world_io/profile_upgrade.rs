//! Read a real browser download in a separate desktop process. The source
//! and profile come from the disposable route in tools/smoke/profile-upgrade.mjs.

use crate::{profile_bundle, save, save_format, world::World, world_archive};

fn fixture(name: &str) -> Vec<u8> {
    let file = std::env::var_os(name).expect("see docs/testing/millrace-upgrade.md");
    std::fs::read(file).expect("read disposable fixture")
}

fn same_landing(original: &save::WorldSave, source: &World, save: &save::WorldSave, back: &World) {
    assert_eq!(save.seed, original.seed);
    assert_eq!(save.players.len(), 1);
    assert_eq!(original.players.len(), 1);
    let (p, q) = (&original.players[0], &save.players[0]);
    assert_eq!((p.x, p.y, p.z, p.yaw, p.pitch), (q.x, q.y, q.z, q.yaw, q.pitch));
    assert_eq!((p.health, p.hunger, p.hotbar_slot), (q.health, q.hunger, q.hotbar_slot));
    assert_eq!(p.inventory, q.inventory);
    assert_eq!(original.player_offhands, save.player_offhands);

    let mut count = 0;
    for (key, chunk) in source.persistable_chunks().filter(|(_, c)| !c.is_empty()) {
        let loaded = back.persistable_chunk(key.0, key.1, key.2).expect("missing section");
        assert!(
            source.chunk_record_bytes(key, chunk) == back.chunk_record_bytes(key, loaded),
            "terrain or free cells changed in {key:?}"
        );
        count += 1;
    }
    assert!(count > 0);
    assert_eq!(count, back.persistable_chunks().filter(|(_, c)| !c.is_empty()).count());
}

#[test]
#[ignore = "needs the compiled browser export and source from the upgrade exercise"]
fn reopen_the_browser_backup_from_the_upgrade_prompt() {
    let _root = save::WorldsRootGuard::new("preflight-browser-to-native");
    let bytes = fixture("AXENSTAX_PREVIOUS_WORLD");
    let profile = fixture("AXENSTAX_UPGRADE_PROFILE");
    let mut source = World::new();
    let (old_meta, original, _) = world_archive::unpack_world_to_play(&bytes, &mut source).unwrap();
    let entries = profile_bundle::unpack(&profile).unwrap();
    assert_eq!(entries.len(), 2);
    assert!(entries.iter().any(|entry| entry.kind == profile_bundle::EntryKind::Trials));
    let entry = entries.iter().find(|e| e.kind == profile_bundle::EntryKind::World).unwrap();
    assert_eq!(entry.name, "valley");
    let mut unpacked = World::new();
    let (card, packed, _) = world_archive::unpack_world_to_play(&entry.bytes, &mut unpacked).unwrap();
    assert!(card.pop_secret.is_none());
    assert_eq!(card.display_name, "The lower landing");
    assert_eq!(card.description, "From the old tab");
    same_landing(&original, &source, &packed, &unpacked);

    let result = super::import_profile_native(&profile).unwrap();
    assert_eq!((result.imported, result.failed, result.renamed), (1, 0, 0));
    assert!(result.trials_merged);
    let meta = save::load_world_meta("valley");
    assert!(meta.pop_secret.is_some() && meta.pop_secret != old_meta.pop_secret);
    assert_eq!(meta.display_name, card.display_name);
    assert_eq!(meta.description, card.description);
    assert_eq!(meta.total_ticks, old_meta.total_ticks);
    let dat = save::world_dir("valley").join("world.dat");
    assert_eq!(save_format::file_footer_version(&dat).unwrap(), Some(save_format::SAVE_FORMAT_VERSION));
    let mut opened = World::new();
    let (save, _) = save::load_world("valley", &mut opened).unwrap();
    same_landing(&original, &source, &save, &opened);
}
