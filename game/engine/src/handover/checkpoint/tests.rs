//! Real file/codecs and fault boundaries; these are utility proofs, not consent.
use super::super::{
    certificate::Core,
    context::RootContext,
    manifest::{Agreement, MemberKind},
    phase::Authority,
};
use super::*;
use crate::{
    chunk::Chunk,
    save::{WorldMeta, WorldSave},
    world::World,
};
use nostr::{JsonUtil, Keys, SecretKey, ToBech32};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let root = std::env::temp_dir();
        Self(files::owned_dir(&root, "handover-io-test").unwrap())
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
struct Fixture {
    source: Keys,
    recipient: Keys,
    root: RootContext,
    core: Core,
}
impl Fixture {
    fn new() -> Self {
        let source = Keys::new(SecretKey::from_slice(&[11; 32]).unwrap());
        let recipient = Keys::new(SecretKey::from_slice(&[22; 32]).unwrap());
        let root = RootContext::new(
            source.public_key().to_bytes(),
            &source.public_key().to_bech32().unwrap(),
            900,
            &["wss://relay.example".into()],
            100,
        )
        .unwrap();
        let core = Core {
            context: root.digest(),
            root_runtime: root.runtime(),
            root_persona: root.persona(),
            root_expiry: 900,
            lineage: [1; 16],
            snapshot_world: [2; 16],
            manifest: [3; 32],
            generation: 1,
            epoch: 1,
            predecessor: [0; 32],
            transfer: [4; 16],
            source_runtime: root.runtime(),
            source_persona: root.persona(),
            successor_runtime: recipient.public_key().to_bytes(),
            successor_persona: recipient.public_key().to_bytes(),
            issued_at: 100,
            not_before: 100,
            expires_at: 800,
            remaining_hops: 3,
        };
        Self {
            source,
            recipient,
            root,
            core,
        }
    }
    fn binding(&self, mut agreements: Vec<Agreement>) -> PackBinding {
        agreements.sort_by_key(|a| a.participant);
        PackBinding {
            source: self.core.source_persona,
            receiver: self.core.successor_persona,
            world: self.core.snapshot_world,
            lineage: self.core.lineage,
            transfer: self.core.transfer,
            generation: self.core.generation,
            agreements,
        }
    }
    fn admitted(&self, manifest: &super::super::manifest::Manifest) -> AdmittedManifest {
        let mut core = self.core.clone();
        core.manifest = manifest.digest().unwrap();
        let challenge = [55; 16];
        let offer = pollster::block_on(sign_offer(&self.source, &core, challenge))
            .unwrap()
            .as_json();
        AdmittedManifest::verify(
            &manifest.encode().unwrap(),
            offer.as_bytes(),
            OfferContext {
                core,
                root: &self.root,
                authority: &Authority::root(&self.root, [1; 16]).unwrap(),
                challenge,
                recipient_runtime: self.recipient.public_key().to_bytes(),
                recipient_persona: self.recipient.public_key().to_bytes(),
                now: 100,
            },
        )
        .unwrap()
    }
}
fn feed(import: &mut Import, archive: &Path) {
    let mut file = fs::File::open(archive).unwrap();
    let mut buf = [0; super::super::stream::CHUNK_LIMIT];
    let mut offset = 0;
    loop {
        let n = file.read(&mut buf).unwrap();
        if n == 0 {
            break;
        }
        import
            .accept(
                &super::super::stream::Chunk {
                    transfer: [4; 16],
                    offset,
                    bytes: buf[..n].to_vec(),
                },
                0,
            )
            .unwrap();
        offset += n as u64;
    }
}
fn simple_pack(f: &Fixture, parent: &Path) -> PackedCheckpoint {
    let meta = transfer_metadata(&WorldMeta::new("source")).unwrap();
    pack(
        CheckpointSource {
            meta: &meta,
            save: &neutral_save(42),
            world: &World::new(),
            disk_chunks: None,
            exhibit_dir: None,
            participants: &[],
        },
        f.binding(vec![]),
        parent,
    )
    .unwrap()
}
fn neutral_save(seed: u32) -> WorldSave {
    WorldSave {
        seed,
        player_x: 0.0,
        player_y: 0.0,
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
fn handover_checkpoint_real_world_roundtrip_preserves_members_and_source() {
    let t = Temp::new();
    let f = Fixture::new();
    let disk = t.0.join("chunks");
    fs::create_dir(&disk).unwrap();
    let images = t.0.join("images");
    fs::create_dir(&images).unwrap();
    fs::write(images.join("art.png"), b"reference image bytes").unwrap();
    let mut old = Chunk::new();
    old.set(1, 1, 1, crate::block::STONE);
    for x in [0, 3, 4] {
        fs::write(disk.join(format!("{x}_0_0.chunk")), old.wire_bytes()).unwrap();
    }
    let mut world = World::new();
    world.set_block(1, 1, 1, crate::block::GLASS);
    world.set_block(33, 1, 1, crate::block::GLASS);
    assert!(world.evict_column(2, 0));
    let mut spill = Chunk::new();
    spill.set(2, 2, 2, crate::block::STONE);
    world.insert_chunk(2, 0, 0, spill);
    world.insert_chunk(4, 0, 0, Chunk::new());
    let mut save = neutral_save(42);
    let mut pet = crate::wolf::WolfData::untamed();
    pet.ownership.owner_pubkey = hex::encode(f.core.source_persona);
    save.saved_mobs.push(crate::save::SavedTamedPet {
        x: 5.0,
        y: 6.0,
        z: 7.0,
        data: crate::save::SavedTamedPetData::Wolf(pet),
    });
    let cart = crate::cart::CartData {
        cell: (8, 1, 2),
        progress: 0.45,
        speed: 0.07,
        ..Default::default()
    };
    save.carts.push(crate::save::SavedCart { data: cart });
    save.campfires.push(crate::save::SavedCampfire {
        x: 1,
        y: 2,
        z: 3,
        data: crate::campfire::CampfireData {
            fuel_ticks: 40,
            ..Default::default()
        },
    });
    let plan = crate::plan::PlanData::debug_3x3_stone();
    let marker = crate::plan::marker(&plan);
    save.face_blueprints.push(crate::save::SavedFaceBlueprint {
        x: 2,
        y: 3,
        z: 4,
        face: 1,
        plan,
    });
    save.exhibits.push(crate::exhibit::Exhibit {
        x: 3,
        y: 4,
        z: 5,
        presentation: crate::exhibit::Presentation::Wall,
        image_ref: "art.png".into(),
        width: 1.0,
        height: 1.0,
        yaw: 0.0,
        label: "Work".into(),
        link: None,
        sku: None,
        price: None,
    });
    let original_save = crate::save_format::encode_world_save(&save).unwrap();
    let mut original = WorldMeta::new("History");
    original.genesis_block_found = true;
    original.total_work = 57;
    original.cloud_save = true;
    let original_json = serde_json::to_vec(&original).unwrap();
    let meta = transfer_metadata(&original).unwrap();
    let mut a = crate::server::ServerPlayer::new(glam::Vec3::new(1.0, 2.0, 3.0));
    a.combat.health = 13.0;
    let mut b = crate::server::ServerPlayer::new(glam::Vec3::new(4.0, 5.0, 6.0));
    b.combat.health = 9.0;
    let row_a = crate::joiner_save::JoinerSave::capture(&a, [7; 16]).encode_seed().unwrap();
    let row_b = crate::joiner_save::JoinerSave::capture(&b, [7; 16]).encode_seed().unwrap();
    let npub_a = f.source.public_key().to_bech32().unwrap();
    let npub_b = f.recipient.public_key().to_bech32().unwrap();
    let participants = [
        ParticipantMember {
            npub: &npub_a,
            kind: MemberKind::Sidecar,
            schema: 1,
            bytes: &row_a,
        },
        ParticipantMember {
            npub: &npub_b,
            kind: MemberKind::Sidecar,
            schema: 1,
            bytes: &row_b,
        },
    ];
    let agreements = vec![
        Agreement {
            participant: f.core.source_persona,
            proof: [1; 32],
        },
        Agreement {
            participant: f.core.successor_persona,
            proof: [2; 32],
        },
    ];
    let packed = pack(
        CheckpointSource {
            meta: &meta,
            save: &save,
            world: &world,
            disk_chunks: Some(&disk),
            exhibit_dir: Some(&images),
            participants: &participants,
        },
        f.binding(agreements),
        &t.0,
    )
    .unwrap();
    assert!(
        !packed
            .manifest()
            .members
            .iter()
            .any(|m| m.path == "chunks/4_0_0.chunk"),
        "current all-air deletes stale disk content"
    );
    let mut import = Import::new(f.admitted(packed.manifest()), &t.0, 0).unwrap();
    feed(&mut import, packed.archive());
    let receipt = import.complete(0, &mut import::NoFault).unwrap();
    let raw = receipt.received_world();
    let working = receipt.working_world();
    let current = Chunk::from_wire_bytes(&fs::read(raw.join("chunks/0_0_0.chunk")).unwrap()).unwrap();
    assert_eq!(current.get(1, 1, 1), crate::block::GLASS);
    let evicted = Chunk::from_wire_bytes(&fs::read(raw.join("chunks/2_0_0.chunk")).unwrap()).unwrap();
    assert_eq!(evicted.get(1, 1, 1), crate::block::GLASS);
    assert_eq!(evicted.get(2, 2, 2), crate::block::AIR);
    let disk_only = Chunk::from_wire_bytes(&fs::read(raw.join("chunks/3_0_0.chunk")).unwrap()).unwrap();
    assert_eq!(disk_only.get(1, 1, 1), crate::block::STONE);
    let back = bounded_decode::world(&fs::read(raw.join("world.dat")).unwrap()).unwrap();
    assert_eq!(back.carts[0].data.progress, 0.45);
    assert_eq!(back.campfires[0].data.fuel_ticks, 40);
    assert_eq!(back.saved_mobs, save.saved_mobs);
    assert_eq!(crate::plan::marker(&back.face_blueprints[0].plan), marker);
    assert_eq!(
        fs::read(raw.join("exhibits/art.png")).unwrap(),
        b"reference image bytes"
    );
    assert_eq!(
        fs::read(raw.join(format!("joiners/{npub_a}.dat"))).unwrap(),
        row_a
    );
    assert_eq!(
        fs::read(raw.join(format!("joiners/{npub_b}.dat"))).unwrap(),
        row_b
    );
    let received: WorldMeta =
        serde_json::from_slice(&fs::read(working.join("world_meta.json")).unwrap()).unwrap();
    assert!(received.pop_secret.is_some());
    assert_ne!(received.pop_secret, original.pop_secret);
    assert!(!received.cloud_save);
    assert!(received.published_to.is_none());
    assert!(received.genesis_block_found);
    assert_eq!(received.total_work, 57);
    assert_eq!(serde_json::to_vec(&original).unwrap(), original_json);
    assert_eq!(
        crate::save_format::encode_world_save(&save).unwrap(),
        original_save
    );
    assert_eq!(receipt.manifest_hash(), packed.manifest().digest().unwrap());
    assert_eq!(receipt.transform_version(), 2);
    assert!(
        !receipt.directory().join("world.dat").exists(),
        "inactive wrapper is not an ordinary world"
    );
    drop(import);
    assert!(
        receipt.directory().exists(),
        "late cleanup must not delete an admitted copy"
    );
    let mut resumed = Import::resume(f.admitted(packed.manifest()), &t.0).unwrap();
    assert_eq!(
        resumed
            .complete(0, &mut import::NoFault)
            .unwrap()
            .manifest_hash(),
        receipt.manifest_hash()
    );
}
#[test]
fn handover_checkpoint_personal_rows_and_operator_metadata_refused() {
    let t = Temp::new();
    let f = Fixture::new();
    let mut save = neutral_save(42);
    let clean = transfer_metadata(&WorldMeta::new("safe")).unwrap();
    save.player_y = 64.0;
    assert!(
        pack(
            CheckpointSource {
                meta: &clean,
                save: &save,
                world: &World::new(),
                disk_chunks: None,
                exhibit_dir: None,
                participants: &[]
            },
            f.binding(vec![]),
            &t.0
        )
        .is_err()
    );
    save.player_y = 0.0;
    save.locked_slots.push(1);
    assert!(validate_neutral(&save).is_err());
    save.locked_slots.clear();
    save.inventory.push(crate::save::SavedSlot::Empty);
    assert!(validate_neutral(&save).is_err());
    save.inventory.clear();
    assert!(validate_neutral(&save).is_ok());
    // Seat-numbered ownership the session never mapped refuses at the packer.
    let seat_owned: [fn(&mut WorldSave); 5] = [
        // Living world Tier 2 S2: a block's author named by seat number.
        |s| s.block_authors = Some(crate::authorship::SavedAuthorship {
            keys: vec![crate::authorship::AuthorKey::Local(0)],
            chunks: vec![(0, 4, 0, vec![(1, 0)])],
            starters: Vec::new(),
        }),
        |s| s.plots.push(crate::plot::PlotData::from_marker(crate::plot::PlotOwner::LocalPlayer(0), 0, 64, 0)),
        |s| s.raid_kills.push(((0, 0), 0, 1)),
        |s| {
            let mut d = crate::wolf::WolfData::untamed();
            d.ownership.owner_pubkey = "local-player-0".into();
            s.saved_mobs.push(crate::save::SavedTamedPet {
                x: 0.0,
                y: 64.0,
                z: 0.0,
                data: crate::save::SavedTamedPetData::Wolf(d),
            });
        },
        |s| s.waypoints.push(crate::waypoint::Waypoint {
            id: 0,
            name: "pin".into(),
            pos: [0; 3],
            colour: crate::waypoint::MANUAL_COLOUR,
            kind: crate::waypoint::WaypointKind::Manual,
        }),
    ];
    for (i, case) in seat_owned.iter().enumerate() {
        let mut s = neutral_save(42);
        case(&mut s);
        assert!(validate_neutral(&s).is_err(), "seat-owned case {i} must refuse");
    }
    let dirty = WorldMeta::new("secret");
    assert!(validate_metadata(&dirty).is_err());
    let mut published = clean.clone();
    published.cloud_save = true;
    assert!(validate_metadata(&published).is_err());
}
#[test]
fn handover_checkpoint_strict_footer_payload_and_hostile_sequence_refused() {
    let bytes = crate::save_format::encode_world_save(&neutral_save(42)).unwrap();
    assert!(bounded_decode::world(&bytes).is_ok());
    let payload = &bytes[..bytes.len() - crate::save_format::SAVE_FOOTER_LEN];
    assert!(bounded_decode::world(payload).is_err());
    let mut truncated = payload[..payload.len() - 1].to_vec();
    truncated.extend_from_slice(&crate::save_format::footer_bytes(
        crate::save_format::SAVE_FORMAT_VERSION,
    ));
    assert!(bounded_decode::world(&truncated).is_err());
    let mut trailing = payload.to_vec();
    trailing.push(0);
    trailing.extend_from_slice(&crate::save_format::footer_bytes(
        crate::save_format::SAVE_FORMAT_VERSION,
    ));
    assert!(bounded_decode::world(&trailing).is_err());
    let mut newer = payload.to_vec();
    newer.extend_from_slice(&crate::save_format::footer_bytes(
        crate::save_format::SAVE_FORMAT_VERSION + 1,
    ));
    assert!(bounded_decode::world(&newer).is_err());
    // First Vec length follows seed, four floats and the64-bit hotbar index.
    let mut hostile = bytes.clone();
    hostile[28..36].copy_from_slice(&u64::MAX.to_le_bytes());
    assert!(bounded_decode::world(&hostile).is_err());
    let mut bad = bytes;
    bad[4..8].copy_from_slice(&f32::NAN.to_le_bytes());
    assert!(bounded_decode::world(&bad).is_err());
}
#[test]
fn handover_checkpoint_signed_offer_rejects_challenge_identity_and_context_substitution() {
    let t = Temp::new();
    let f = Fixture::new();
    let packed = simple_pack(&f, &t.0);
    let mut core = f.core.clone();
    core.manifest = packed.manifest().digest().unwrap();
    let challenge = [55; 16];
    let offer = pollster::block_on(sign_offer(&f.source, &core, challenge))
        .unwrap()
        .as_json();
    let manifest = packed.manifest().encode().unwrap();
    let authority = Authority::root(&f.root, [1; 16]).unwrap();
    for changed in 0..5 {
        let mut altered = core.clone();
        let mut ch = challenge;
        let mut recipient = f.core.successor_runtime;
        let mut offer = offer.clone();
        let mut now = 100;
        match changed {
            0 => ch = [56; 16],
            1 => altered.generation += 1,
            2 => recipient = f.core.source_runtime,
            3 => offer = offer.replace("checkpoint-offer", "forged"),
            _ => now = 801,
        };
        // Signed content is Base64; forcase3 corrupt signature explicitly.
        if changed == 3 {
            let mut event: serde_json::Value = serde_json::from_str(&offer).unwrap();
            event["sig"] = serde_json::Value::String("00".repeat(64));
            offer = event.to_string();
        }
        assert!(
            AdmittedManifest::verify(
                &manifest,
                offer.as_bytes(),
                OfferContext {
                    core: altered,
                    root: &f.root,
                    authority: &authority,
                    challenge: ch,
                    recipient_runtime: recipient,
                    recipient_persona: f.core.successor_persona,
                    now
                }
            )
            .is_err()
        );
    }
    let wrong = Authority::root(&f.root, [9; 16]).unwrap();
    assert!(
        AdmittedManifest::verify(
            &manifest,
            offer.as_bytes(),
            OfferContext {
                core,
                root: &f.root,
                authority: &wrong,
                challenge,
                recipient_runtime: f.core.successor_runtime,
                recipient_persona: f.core.successor_persona,
                now: 100
            }
        )
        .is_err()
    );
}
#[test]
fn handover_checkpoint_allocation_and_stream_caps_precede_growth() {
    let data = bincode::serialize(&vec![vec![7u8; 64]; 2]).unwrap();
    assert!(bounded_decode::binary::<Vec<Vec<u8>>>(&data, 128).is_err());
    assert_eq!(
        bounded_decode::binary::<Vec<Vec<u8>>>(&data, 65536).unwrap(),
        vec![vec![7u8; 64]; 2]
    );
    let hostile = u64::MAX.to_le_bytes();
    assert!(bounded_decode::binary::<Vec<()>>(&hostile, 128).is_err());
    let mut count = files::Count {
        inner: Vec::new(),
        bytes: 0,
        limit: 3,
    };
    use std::io::Write;
    assert!(count.write_all(&[1, 2, 3, 4]).is_err());
    assert_eq!(
        count.inner.capacity(),
        0,
        "cap rejects before output allocation"
    );
    let mut counted = files::Count {
        inner: Vec::new(),
        bytes: 0,
        limit: 1024,
    };
    let bomb = vec![0u8; 65536];
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(&bomb).unwrap();
    let compressed = gz.finish().unwrap();
    let mut decoder = flate2::read::GzDecoder::new(compressed.as_slice());
    assert!(std::io::copy(&mut decoder, &mut counted).is_err());
    assert!(counted.inner.len() <= 1024);
}
struct Fault {
    boundary: ImportBoundary,
    suffix: Option<&'static str>,
    fired: bool,
}
impl ImportObserver for Fault {
    fn reached(&mut self, b: ImportBoundary, path: &Path) -> std::io::Result<()> {
        if !self.fired
            && b == self.boundary
            && self
                .suffix
                .is_none_or(|s| path.to_string_lossy().ends_with(s))
        {
            self.fired = true;
            return Err(std::io::Error::other("injected actual I/O boundary"));
        }
        Ok(())
    }
}
#[test]
fn handover_checkpoint_real_io_faults_cleanup_and_postrename_restart_retry() {
    for boundary in [
        ImportBoundary::Write,
        ImportBoundary::FileSync,
        ImportBoundary::DirectorySync,
        ImportBoundary::BeforeRename,
        ImportBoundary::Renamed,
        ImportBoundary::ParentSynced,
    ] {
        let t = Temp::new();
        let f = Fixture::new();
        let packed = simple_pack(&f, &t.0);
        let mut importing = Import::new(f.admitted(packed.manifest()), &t.0, 0).unwrap();
        feed(&mut importing, packed.archive());
        let mut fault = Fault {
            boundary,
            suffix: None,
            fired: false,
        };
        assert!(importing.complete(0, &mut fault).is_err());
        assert!(fault.fired);
        if [ImportBoundary::Renamed, ImportBoundary::ParentSynced].contains(&boundary) {
            // Real process-restart semantics: old object is dropped, renamed
            // owned evidence survives and new authenticated admission resumes.
            drop(importing);
            let mut restart = Import::resume(f.admitted(packed.manifest()), &t.0).unwrap();
            let receipt = restart.complete(0, &mut import::NoFault).unwrap();
            assert!(receipt.received_world().join("world.dat").is_file());
            drop(restart);
            assert!(receipt.directory().exists());
        } else {
            drop(importing);
            assert!(!fs::read_dir(&t.0).unwrap().any(|e| {
                e.unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".handover-receive-")
            }));
        }
    }
}
#[test]
fn handover_checkpoint_collisions_never_replace_file_or_incomplete_world() {
    for directory in [false, true] {
        let t = Temp::new();
        let f = Fixture::new();
        let packed = simple_pack(&f, &t.0);
        let mut importer = Import::new(f.admitted(packed.manifest()), &t.0, 0).unwrap();
        feed(&mut importer, packed.archive());
        let destination = t.0.join(format!(
            "handover-{}-{}",
            hex::encode([2u8; 16]),
            hex::encode([4u8; 16])
        ));
        if directory {
            fs::create_dir(&destination).unwrap();
            fs::write(destination.join("Workshop"), b"retained").unwrap();
        } else {
            fs::write(&destination, b"retained").unwrap();
        }
        assert!(importer.complete(0, &mut import::NoFault).is_err());
        if directory {
            assert_eq!(fs::read(destination.join("Workshop")).unwrap(), b"retained");
        } else {
            assert_eq!(fs::read(&destination).unwrap(), b"retained");
        }
        assert!(Import::new(f.admitted(packed.manifest()), &t.0, 0).is_err());
    }
}
#[test]
fn handover_checkpoint_raw_receipt_corruption_fails_closed_on_restart() {
    let t = Temp::new();
    let f = Fixture::new();
    let packed = simple_pack(&f, &t.0);
    let mut importer = Import::new(f.admitted(packed.manifest()), &t.0, 0).unwrap();
    feed(&mut importer, packed.archive());
    let receipt = importer.complete(0, &mut import::NoFault).unwrap();
    let raw = receipt.received_world().join("world.dat");
    fs::write(raw, b"corrupted").unwrap();
    assert!(Import::resume(f.admitted(packed.manifest()), &t.0).is_err());
    drop(importer);
    assert!(receipt.directory().exists());
}
struct TestMember {
    path: String,
    bytes: Vec<u8>,
    kind: tar::EntryType,
}
fn altered_archive(
    p: &PackedCheckpoint,
    alter: impl FnOnce(&mut Vec<TestMember>),
    update_hashes: bool,
) -> (PathBuf, super::super::manifest::Manifest) {
    let gz = flate2::read::GzDecoder::new(fs::File::open(p.archive()).unwrap());
    let mut tar = tar::Archive::new(gz);
    let mut rows: Vec<_> = tar
        .entries()
        .unwrap()
        .map(|entry| {
            let mut e = entry.unwrap();
            let path = e.path().unwrap().to_string_lossy().to_string();
            let mut bytes = Vec::new();
            e.read_to_end(&mut bytes).unwrap();
            assert!(bytes.len() < 65536);
            TestMember {
                path,
                bytes,
                kind: tar::EntryType::Regular,
            }
        })
        .collect();
    alter(&mut rows);
    let file = p.archive().parent().unwrap().join("altered.tar.gz");
    let mut gz = flate2::write::GzEncoder::new(
        fs::File::create(&file).unwrap(),
        flate2::Compression::default(),
    );
    {
        let mut tar = tar::Builder::new(&mut gz);
        for row in &rows {
            let mut h = tar::Header::new_ustar();
            h.set_size(row.bytes.len() as u64);
            h.set_mode(0o600);
            h.set_entry_type(row.kind);
            // Raw header construction intentionally allows malformed traversal names.
            assert!(row.path.len() <= 100);
            h.as_mut_bytes()[..row.path.len()].copy_from_slice(row.path.as_bytes());
            h.set_cksum();
            tar.append(&h, row.bytes.as_slice()).unwrap();
        }
        tar.finish().unwrap();
    }
    gz.finish().unwrap();
    let mut manifest = p.manifest().clone();
    let (length, hash) = files::digest(
        fs::File::open(&file).unwrap(),
        super::super::manifest::COMPRESSED_LIMIT,
    )
    .unwrap();
    manifest.stream_length = length;
    manifest.stream_hash = hash;
    if update_hashes {
        for member in &mut manifest.members {
            if let Some(row) = rows.iter().find(|r| r.path == member.path) {
                member.length = row.bytes.len() as u64;
                member.digest = super::super::hash(&row.bytes);
            }
        }
    }
    (file, manifest)
}
#[test]
fn handover_checkpoint_member_hash_footer_missing_extra_duplicate_and_types_refused() {
    for case in 0..11 {
        let t = Temp::new();
        let f = Fixture::new();
        let p = simple_pack(&f, &t.0);
        let (file, manifest) = altered_archive(
            &p,
            |rows| match case {
                0 => rows[0].bytes[0] ^= 1,
                1 => {
                    rows.pop();
                }
                2 => rows.push(TestMember {
                    path: "unexpected".into(),
                    bytes: vec![1],
                    kind: tar::EntryType::Regular,
                }),
                3 => rows.insert(
                    1,
                    TestMember {
                        path: rows[0].path.clone(),
                        bytes: rows[0].bytes.clone(),
                        kind: tar::EntryType::Regular,
                    },
                ),
                4 => rows[0].path = "../world.dat".into(),
                5 => rows[0].kind = tar::EntryType::Symlink,
                6 => rows[0].kind = tar::EntryType::Link,
                7 => rows[0].kind = tar::EntryType::Char,
                8 => rows[0].kind = tar::EntryType::GNULongName,
                9 => {
                    let at = rows.iter().position(|r| r.path == "world.dat").unwrap();
                    let len = rows[at].bytes.len();
                    rows[at].bytes[len - 1] ^= 1;
                }
                _ => rows.reverse(),
            },
            case == 9,
        );
        let mut importing = Import::new(f.admitted(&manifest), &t.0, 0).unwrap();
        feed(&mut importing, &file);
        assert!(
            importing.complete(0, &mut import::NoFault).is_err(),
            "malformed case{case}"
        );
    }
}
#[test]
fn handover_checkpoint_actual_compressed_and_logical_caps_and_bomb_tail() {
    let t = Temp::new();
    let f = Fixture::new();
    let meta = transfer_metadata(&WorldMeta::new("small")).unwrap();
    let save = neutral_save(42);
    let world = World::new();
    for limits in [
        Limits {
            compressed: 8,
            logical: 512 * 1024 * 1024,
            members: 65536,
        },
        Limits {
            compressed: 128 * 1024 * 1024,
            logical: 8,
            members: 65536,
        },
        Limits {
            compressed: 128 * 1024 * 1024,
            logical: 512 * 1024 * 1024,
            members: 1,
        },
    ] {
        assert!(
            pack_limited(
                CheckpointSource {
                    meta: &meta,
                    save: &save,
                    world: &world,
                    disk_chunks: None,
                    exhibit_dir: None,
                    participants: &[]
                },
                f.binding(vec![]),
                &t.0,
                limits
            )
            .is_err()
        );
    }
    let packed = simple_pack(&f, &t.0);
    let mut decoded = Vec::new();
    flate2::read::GzDecoder::new(fs::File::open(packed.archive()).unwrap())
        .read_to_end(&mut decoded)
        .unwrap();
    assert!(decoded.len() < 65536);
    // A source-signed stream whose valid tar ends before a highly compressed
    // zero suffix still hits the same bounded decompressor in real import.
    decoded.extend_from_slice(&[0u8; 65536]);
    let path = t.0.join("bomb.gz");
    let mut gz = flate2::write::GzEncoder::new(
        fs::File::create(&path).unwrap(),
        flate2::Compression::default(),
    );
    use std::io::Write;
    gz.write_all(&decoded).unwrap();
    gz.finish().unwrap();
    let mut manifest = packed.manifest().clone();
    let (n, h) = files::digest(fs::File::open(&path).unwrap(), 128 * 1024 * 1024).unwrap();
    manifest.stream_length = n;
    manifest.stream_hash = h;
    let logical = manifest.members.iter().map(|m| m.length).sum();
    let limits = Limits {
        compressed: 128 * 1024 * 1024,
        logical,
        members: 65536,
    };
    let mut importer = Import::new_limited(f.admitted(&manifest), &t.0, 0, limits).unwrap();
    feed(&mut importer, &path);
    assert!(importer.complete(0, &mut import::NoFault).is_err());
}
#[test]
fn handover_checkpoint_required_image_sidecar_codec_and_unsafe_disk_entry_refused() {
    let t = Temp::new();
    let f = Fixture::new();
    let meta = transfer_metadata(&WorldMeta::new("safe")).unwrap();
    let mut save = neutral_save(42);
    let world = World::new();
    save.exhibits.push(crate::exhibit::Exhibit {
        x: 0,
        y: 0,
        z: 0,
        presentation: crate::exhibit::Presentation::Wall,
        image_ref: "required.png".into(),
        width: 1.0,
        height: 1.0,
        yaw: 0.0,
        label: String::new(),
        link: None,
        sku: None,
        price: None,
    });
    assert!(
        pack(
            CheckpointSource {
                meta: &meta,
                save: &save,
                world: &world,
                disk_chunks: None,
                exhibit_dir: None,
                participants: &[]
            },
            f.binding(vec![]),
            &t.0
        )
        .is_err()
    );
    let images = t.0.join("images");
    fs::create_dir(&images).unwrap();
    assert!(
        pack(
            CheckpointSource {
                meta: &meta,
                save: &save,
                world: &world,
                disk_chunks: None,
                exhibit_dir: Some(&images),
                participants: &[]
            },
            f.binding(vec![]),
            &t.0
        )
        .is_err()
    );
    fs::File::create(images.join("required.png"))
        .unwrap()
        .set_len(8 * 1024 * 1024 + 1)
        .unwrap();
    assert!(
        pack(
            CheckpointSource {
                meta: &meta,
                save: &save,
                world: &world,
                disk_chunks: None,
                exhibit_dir: Some(&images),
                participants: &[]
            },
            f.binding(vec![]),
            &t.0
        )
        .is_err()
    );
    save.exhibits.clear();
    let npub = f.source.public_key().to_bech32().unwrap();
    let bad = [ParticipantMember {
        npub: &npub,
        kind: MemberKind::Sidecar,
        schema: 1,
        bytes: b"not current JoinerSave",
    }];
    assert!(
        pack(
            CheckpointSource {
                meta: &meta,
                save: &save,
                world: &world,
                disk_chunks: None,
                exhibit_dir: None,
                participants: &bad
            },
            f.binding(vec![]),
            &t.0
        )
        .is_err()
    );
    let bad_path = [ParticipantMember {
        npub: "../private",
        kind: MemberKind::Progression,
        schema: 1,
        bytes: b"opaque",
    }];
    assert!(
        pack(
            CheckpointSource {
                meta: &meta,
                save: &save,
                world: &world,
                disk_chunks: None,
                exhibit_dir: None,
                participants: &bad_path
            },
            f.binding(vec![]),
            &t.0
        )
        .is_err()
    );
    let chunks = t.0.join("chunks");
    fs::create_dir(&chunks).unwrap();
    fs::write(chunks.join("01_0_0.chunk"), vec![0; 8192]).unwrap();
    assert!(
        pack(
            CheckpointSource {
                meta: &meta,
                save: &save,
                world: &world,
                disk_chunks: Some(&chunks),
                exhibit_dir: None,
                participants: &[]
            },
            f.binding(vec![]),
            &t.0
        )
        .is_err()
    );
}
#[test]
fn handover_checkpoint_required_exhibit_and_sidecar_write_failures_abort_import() {
    for suffix in ["received/exhibits/art.png", "received/joiners"] {
        let t = Temp::new();
        let f = Fixture::new();
        let images = t.0.join("images");
        fs::create_dir(&images).unwrap();
        fs::write(images.join("art.png"), b"required bytes").unwrap();
        let mut save = neutral_save(42);
        save.exhibits.push(crate::exhibit::Exhibit {
            x: 0,
            y: 0,
            z: 0,
            presentation: crate::exhibit::Presentation::Wall,
            image_ref: "art.png".into(),
            width: 1.0,
            height: 1.0,
            yaw: 0.0,
            label: String::new(),
            link: None,
            sku: None,
            price: None,
        });
        let row = crate::joiner_save::JoinerSave::capture(
            &crate::server::ServerPlayer::new(glam::Vec3::ZERO),
            [7; 16],
        ).encode_seed().unwrap();
        let npub = f.source.public_key().to_bech32().unwrap();
        let participants = [ParticipantMember {
            npub: &npub,
            kind: MemberKind::Sidecar,
            schema: 1,
            bytes: &row,
        }];
        let meta = transfer_metadata(&WorldMeta::new("parts")).unwrap();
        let packed = pack(
            CheckpointSource {
                meta: &meta,
                save: &save,
                world: &World::new(),
                disk_chunks: None,
                exhibit_dir: Some(&images),
                participants: &participants,
            },
            f.binding(vec![Agreement {
                participant: f.core.source_persona,
                proof: [1; 32],
            }]),
            &t.0,
        )
        .unwrap();
        let mut importing = Import::new(f.admitted(packed.manifest()), &t.0, 0).unwrap();
        feed(&mut importing, packed.archive());
        struct MemberFault<'a>(&'a str, bool);
        impl ImportObserver for MemberFault<'_> {
            fn reached(&mut self, b: ImportBoundary, p: &Path) -> std::io::Result<()> {
                if b == ImportBoundary::Write && p.to_string_lossy().contains(self.0) {
                    self.1 = true;
                    return Err(std::io::Error::other("required member write"));
                }
                Ok(())
            }
        }
        let mut fault = MemberFault(suffix, false);
        assert!(importing.complete(0, &mut fault).is_err());
        assert!(fault.1);
        drop(importing);
        assert!(!fs::read_dir(&t.0).unwrap().any(|e| {
            e.unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("handover-")
        }));
    }
}
#[cfg(unix)]
#[test]
fn handover_checkpoint_symlink_source_and_atomic_directory_collision_refused() {
    let t = Temp::new();
    let real = t.0.join("real");
    fs::write(&real, b"private").unwrap();
    let link = t.0.join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    assert!(files::open(&link).is_err());
    let source = t.0.join("source");
    let destination = t.0.join("destination");
    fs::create_dir(&source).unwrap();
    fs::create_dir(&destination).unwrap();
    fs::write(destination.join("retained"), b"original").unwrap();
    assert!(files::rename_new(&source, &destination).is_err());
    assert!(source.exists());
    assert_eq!(fs::read(destination.join("retained")).unwrap(), b"original");
    // Ordinary rename replaces an EMPTY existing directory; no-replace must
    // preserve the target inode and all source state in this exact race seam.
    use std::os::unix::fs::MetadataExt;
    let empty = t.0.join("empty-existing");
    fs::create_dir(&empty).unwrap();
    let target_inode = fs::metadata(&empty).unwrap().ino();
    let source_inode = fs::metadata(&source).unwrap().ino();
    fs::write(source.join("source-state"), b"untouched").unwrap();
    assert!(files::rename_new(&source, &empty).is_err());
    assert_eq!(fs::metadata(&empty).unwrap().ino(), target_inode);
    assert_eq!(fs::metadata(&source).unwrap().ino(), source_inode);
    assert_eq!(fs::read(source.join("source-state")).unwrap(), b"untouched");
    assert_eq!(fs::read(destination.join("retained")).unwrap(), b"original");
}
#[test]
fn handover_checkpoint_signed_archive_missing_required_image_refused_by_importer() {
    let t = Temp::new();
    let f = Fixture::new();
    let packed = simple_pack(&f, &t.0);
    let (file, manifest) = altered_archive(
        &packed,
        |rows| {
            let at = rows.iter().position(|r| r.path == "world.dat").unwrap();
            let mut save = neutral_save(42);
            save.exhibits.push(crate::exhibit::Exhibit {
                x: 0,
                y: 1,
                z: 2,
                presentation: crate::exhibit::Presentation::Wall,
                image_ref: "missing.png".into(),
                width: 1.0,
                height: 1.0,
                yaw: 0.0,
                label: String::new(),
                link: None,
                sku: None,
                price: None,
            });
            rows[at].bytes = crate::save_format::encode_world_save(&save).unwrap();
        },
        true,
    );
    // Genuine new signed offer, correct member hashes and compressed hash:
    // this specifically exercises cross-member validation, not hash rejection.
    let mut importer = Import::new(f.admitted(&manifest), &t.0, 0).unwrap();
    feed(&mut importer, &file);
    assert!(matches!(
        importer.complete(0, &mut import::NoFault),
        Err(Error::Invalid("required exhibit member absent"))
    ));
}
#[test]
fn handover_checkpoint_offline_evidence_reverifies_offer_and_fails_closed_on_tamper() {
    let t = Temp::new();
    let f = Fixture::new();
    let packed = simple_pack(&f, &t.0);
    let mut importer = Import::new(f.admitted(packed.manifest()), &t.0, 0).unwrap();
    feed(&mut importer, packed.archive());
    let receipt = importer.complete(0, &mut import::NoFault).unwrap();
    drop(importer);
    let expected = || OfflineRecovery {
        expected_context: f.root.digest(),
        recipient_runtime: f.core.successor_runtime,
        recipient_persona: f.core.successor_persona,
        source_authority: None,
    };
    // No live source/fresh offer or current-time assertion: recovery is ONLY
    // historical file evidence and local fsync, never current lifecycle power.
    let recovered = RecoveredCheckpoint::recover(&t.0, [2; 16], [4; 16], expected()).unwrap();
    assert_eq!(recovered.manifest_hash(), receipt.manifest_hash());
    let wrong = OfflineRecovery {
        expected_context: [99; 32],
        ..expected()
    };
    assert!(RecoveredCheckpoint::recover(&t.0, [2; 16], [4; 16], wrong).is_err());
    let path = receipt.directory().join("admission.dat");
    let original = fs::read(&path).unwrap();
    let mut corrupted = original.clone();
    corrupted[10] ^= 1;
    fs::write(&path, &corrupted).unwrap();
    assert!(RecoveredCheckpoint::recover(&t.0, [2; 16], [4; 16], expected()).is_err());
    // Recompute the accidental checksum around an invalid Schnorr signature:
    // true signed-offer verification must still reject it.
    let mut forged = original;
    let at = forged.windows(7).position(|w| w == b"\"sig\":\"").unwrap() + 7;
    forged[at] = if forged[at] == b'0' { b'1' } else { b'0' };
    let end = forged.len() - 32;
    let checksum = super::super::hash(&forged[..end]);
    forged[end..].copy_from_slice(&checksum);
    fs::write(&path, &forged).unwrap();
    assert!(RecoveredCheckpoint::recover(&t.0, [2; 16], [4; 16], expected()).is_err());
    assert!(
        receipt.directory().exists(),
        "failed recovery never deletes retained data"
    );
}
#[test]
fn handover_checkpoint_participant_record_is_strictly_bound_to_manifest_context() {
    use super::super::personal::{PersonalRecord, RecordContext};
    let t = Temp::new();
    let f = Fixture::new();
    let npub = f.recipient.public_key().to_bech32().unwrap();
    let pk = f.recipient.public_key().to_bytes();
    let context = |transfer, generation| RecordContext {
        participant: pk,
        lineage: f.core.lineage,
        generation,
        transfer,
    };
    let rep = [((1, 2), -5i16)];
    let record = |c| {
        PersonalRecord::from_maps(c, rep.iter().map(|(k, v)| (k, v)), [], [], None)
            .unwrap()
            .encode_schema1()
            .unwrap()
    };
    let meta = transfer_metadata(&WorldMeta::new("source")).unwrap();
    let save = neutral_save(42);
    let world = World::new();
    let agreement = vec![Agreement {
        participant: pk,
        proof: [9; 32],
    }];
    let pack_with = |bytes: &[u8]| {
        let rows = [ParticipantMember {
            npub: &npub,
            kind: MemberKind::Progression,
            schema: 1,
            bytes,
        }];
        pack(
            CheckpointSource {
                meta: &meta,
                save: &save,
                world: &world,
                disk_chunks: None,
                exhibit_dir: None,
                participants: &rows,
            },
            f.binding(agreement.clone()),
            &t.0,
        )
    };
    // A record bound to another transfer is refused before it is packed.
    assert_eq!(
        pack_with(&record(context([5; 16], f.core.generation))).err(),
        Some(super::super::Error::Invalid("participant context"))
    );
    let good = record(context(f.core.transfer, f.core.generation));
    let p = pack_with(&good).unwrap();
    let mut importing = Import::new(f.admitted(p.manifest()), &t.0, 0).unwrap();
    feed(&mut importing, p.archive());
    let done = importing.complete(0, &mut import::NoFault).unwrap();
    let path = format!("participants/{npub}.dat");
    assert_eq!(fs::read(done.received_world().join(&path)).unwrap(), good);
    // The importer decodes against the MANIFEST context on its own: a
    // genuinely hashed and signed member bound to another generation fails.
    let t2 = Temp::new();
    let p2 = pack_with(&good).unwrap();
    let foreign = record(context(f.core.transfer, f.core.generation + 1));
    let (file, manifest) = altered_archive(
        &p2,
        |rows| {
            let at = rows.iter().position(|r| r.path == path).unwrap();
            rows[at].bytes = foreign.clone();
        },
        true,
    );
    let mut importing = Import::new(f.admitted(&manifest), &t2.0, 0).unwrap();
    feed(&mut importing, &file);
    assert_eq!(
        importing.complete(0, &mut import::NoFault).err(),
        Some(super::super::Error::Invalid("participant context"))
    );
}

#[cfg(test)]
mod sync_pool_tests {
    use super::super::sync_pool::SyncPool;
    use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};

    #[cfg(unix)]
    #[test]
    fn handover_import_sync_pool_propagates_a_real_flush_failure() {
        let mut pool = SyncPool::new().unwrap();
        let file = crate::fsync::open_written(&mut std::fs::OpenOptions::new(), std::path::Path::new("/dev/null")).unwrap();
        pool.submit(file).unwrap();
        assert!(pool.finish().is_err(), "a real fsync failure was hidden");
    }

    #[test]
    fn handover_import_sync_pool_drains_every_file_after_a_worker_error() {
        let temp = super::Temp::new();
        let attempts = Arc::new(AtomicUsize::new(0));
        let counted = attempts.clone();
        let mut pool = SyncPool::start(move |file| {
            counted.fetch_add(1, Ordering::SeqCst);
            if file.metadata()?.len() == 1 {
                Err(std::io::Error::other("injected worker sync error"))
            } else {
                crate::fsync::sync_written(file)
            }
        }).unwrap();
        for i in 0..37 {
            let file = super::files::new_written(&temp.0.join(format!("member-{i}"))).unwrap();
            file.set_len(if i == 0 { 1 } else { 2 }).unwrap();
            pool.submit(file).unwrap();
        }
        assert!(pool.finish().is_err(), "a worker sync error was lost");
        assert_eq!(attempts.load(Ordering::SeqCst), 37, "finish returned before every worker joined");
    }

    #[test]
    fn handover_import_sync_pool_joins_before_scratch_cleanup() {
        // An extraction/observer error exits before finish: Drop must still
        // drain and join, so scratch cleanup cannot race an open writer.
        let temp = super::Temp::new();
        let attempts = Arc::new(AtomicUsize::new(0));
        let counted = attempts.clone();
        let gate = Arc::new((std::sync::Mutex::new(false), std::sync::Condvar::new()));
        let blocked = gate.clone();
        let mut pool = SyncPool::start(move |file| {
            let (lock, wake) = &*blocked;
            let _released = wake.wait_while(lock.lock().unwrap(), |released| !*released).unwrap();
            counted.fetch_add(1, Ordering::SeqCst);
            crate::fsync::sync_written(file)
        }).unwrap();
        for i in 0..8 {
            pool.submit(super::files::new_written(&temp.0.join(format!("cancel-{i}"))).unwrap()).unwrap();
        }
        let (begun, waiting) = std::sync::mpsc::channel();
        let (done, finished) = std::sync::mpsc::channel();
        let cleanup = std::thread::spawn(move || {
            begun.send(()).unwrap();
            drop(pool);
            done.send(()).unwrap();
        });
        waiting.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        let early = finished.recv_timeout(std::time::Duration::from_millis(250)).is_ok();
        let (lock, wake) = &*gate;
        *lock.lock().unwrap() = true;
        wake.notify_all();
        if !early {
            finished.recv_timeout(std::time::Duration::from_secs(5)).expect("cleanup never joined its workers");
        }
        cleanup.join().unwrap();
        assert!(!early, "scratch cleanup returned while its sync workers were still blocked");
        assert_eq!(attempts.load(Ordering::SeqCst), 8, "scratch cleanup raced a sync worker");
    }
}


#[test]
fn handover_checkpoint_refuses_mutable_or_legacy_sidecars_before_ready() {
    let saved = crate::joiner_save::JoinerSave::capture(&crate::server::ServerPlayer::new(glam::Vec3::ZERO), [7; 16]);
    let seed = saved.encode_seed().unwrap();
    assert_eq!(seed[0], 2);
    super::bounded_decode::sidecar(&seed).unwrap();
    let mutable = saved.encode().unwrap();
    assert_eq!(mutable[0], 6);
    assert!(super::bounded_decode::sidecar(&mutable).is_err(), "Ready accepted an unbound live v3 that cannot bootstrap");
    let mut legacy = seed; legacy[0] = 1;
    assert!(super::bounded_decode::sidecar(&legacy).is_err(), "private legacy checkpoint bypassed the immutable seed contract");
}

/// Off-hand review B2: an empty off-hand keeps the seed byte for byte the v2
/// layout (v1's fields, then the owed list and the history), so a frozen
/// checkpoint and its digests are unchanged. Built here field by field, not
/// through the seed's own struct.
#[test]
fn handover_checkpoint_an_empty_off_hand_seed_is_the_v2_layout_byte_for_byte() {
    use crate::item::{ItemStack, MaterialId};
    use crate::saved_item_slot::SavedItemSlot;
    let mut window = crate::window_events::EffectiveWindow {
        inv: crate::inventory::Inventory::new(),
        armour: [None; 4],
        offhand: None,
        cursor: Some(ItemStack::new_block(crate::block::DIRT, 3)),
        grid: Default::default(),
    };
    window.inv.set_slot(4, Some(ItemStack::new_block(crate::block::GLASS, 9)));
    window.grid[2][2] = Some(ItemStack::new_material(MaterialId::Diamond, 2));
    let saved = crate::joiner_save::JoinerSave::from_parts(&window, 7.0, 9, [1.5, 70.0, -2.5], [9; 16], Some(4));
    let seed = saved.encode_seed().unwrap();
    let slots: Vec<SavedItemSlot> = (0..36)
        .map(|i| SavedItemSlot::capture(window.inv.slot(i)))
        .chain(std::iter::once(SavedItemSlot::capture(window.cursor.as_ref())))
        .chain(window.grid.iter().flatten().map(|s| SavedItemSlot::capture(s.as_ref())))
        .collect();
    let v2 = bincode::serialize(&(
        2u8,
        slots,
        crate::save::serialize_armour_slots(&window.armour),
        7.0f32,
        9u8,
        [1.5f32, 70.0, -2.5],
        [9u8; 16],
        Some(4u32),
        Vec::<u8>::new(),
        crate::joiner_save::ObligationHistory::Complete,
    ))
    .unwrap();
    assert_eq!(seed, v2, "an empty off-hand's seed is the v2 layout");
    // The bytes the code wrote before the off-hand seed existed (taken from
    // that build, 2026-11-13).
    assert_eq!(
        (seed.len(), hex::encode(super::super::hash(&seed)).as_str()),
        (442, "6541d10fea7df1d9094d5ab26991603613041b35032a68e8399ef3275bea6e64"),
    );
    super::bounded_decode::sidecar(&seed).unwrap();
    // The off-hand seed's form with an empty off-hand is not canonical (v2 is
    // that seed's one form): refused by Ready and by the record reader.
    let mut forged = seed.clone();
    forged[0] = crate::joiner_save::SEED_OFFHAND;
    forged.extend(bincode::serialize(&SavedItemSlot::capture(None)).unwrap());
    assert!(super::bounded_decode::sidecar(&forged).is_err(), "Ready accepted a second form of a v2 seed");
    assert!(crate::joiner_save::JoinerSave::decode(&forged).is_err());
}

/// Off-hand review B2: a seat whose off-hand holds an item is frozen in a seed
/// that carries it (and no import binding), and Ready admits it as it admits
/// v2. A record's leading byte on it is refused, as a v6 record is.
#[test]
fn handover_checkpoint_admits_a_seed_that_carries_the_off_hand() {
    use crate::item::ItemStack;
    let mut sp = crate::server::ServerPlayer::new(glam::Vec3::ZERO);
    sp.inventory.set_slot(3, Some(ItemStack::new_block(crate::block::GLASS, 9)));
    let torch = ItemStack::new_block(crate::block::TORCH, 5);
    sp.offhand = Some(torch.clone());
    let saved = crate::joiner_save::JoinerSave::capture(&sp, [7; 16]);
    let seed = saved.encode_seed().unwrap();
    assert_ne!(seed[0], 2, "the v2 layout has no place for the off-hand");
    super::bounded_decode::sidecar(&seed).unwrap();
    let back = crate::joiner_save::JoinerSave::decode(&seed).unwrap();
    assert!(back.personal.is_none(), "a seed carries no import binding");
    let window = back.window().unwrap();
    assert_eq!(window.offhand, Some(torch));
    assert_eq!(window.inv.slot(3).map(|s| s.count), Some(9));
    let mut relabelled = seed.clone();
    relabelled[0] = 6;
    assert!(super::bounded_decode::sidecar(&relabelled).is_err(), "Ready accepted a record's version on a seed");
    let mut trailing = seed;
    trailing.push(0);
    assert!(super::bounded_decode::sidecar(&trailing).is_err(), "Ready accepted trailing bytes");
}

#[test]
fn handover_checkpoint_native_metadata_accepts_pretty_history_and_refuses_recovery() {
    let mut original = WorldMeta::new("Authored world");
    original.description = "History must stay exact".into();
    original.genesis_block_found = true;
    original.cheats_used = true;
    original.pure_survival = false;
    original.difficulty = "easy".into();
    let pretty = serde_json::to_vec_pretty(&original).unwrap();
    let parsed = source_metadata(&pretty).unwrap();
    assert_eq!(serde_json::to_value(parsed).unwrap(), serde_json::to_value(&original).unwrap());
    assert!(bounded_decode::metadata(&pretty).is_err(), "archive canonical validation was relaxed");
    let mut historical = serde_json::to_value(&original).unwrap();
    historical.as_object_mut().unwrap().remove("cloud_save");
    assert!(!source_metadata(&serde_json::to_vec_pretty(&historical).unwrap()).unwrap().cloud_save);
    assert!(source_metadata(&pretty[..pretty.len()/2]).is_err(), "torn JSON became recovered metadata");
    assert!(source_metadata(&[]).is_err());
    assert!(source_metadata(&vec![b' '; 2 * 1024 * 1024 + 1]).is_err());
}

/// Keep slice 2a: the world's clock crosses a handover inside `world.dat`, and a
/// handed-over joiner's night mark stands under the calendar the recipient
/// restores from it. The source here has restarted (its run id is not its
/// calendar's), which is the case the mark was once captured wrongly for.
#[test]
fn handover_checkpoint_carries_the_authority_clock_and_a_sleep_mark_under_its_calendar() {
    let t = Temp::new();
    let f = Fixture::new();
    let mut server = crate::server::GameServer::new(1, "clock-handover".into(), 42);
    {
        let sp = &mut server.players[0];
        sp.server_simulated = true;
        sp.verified_pubkey = Some([1; 32]);
        sp.enter_world();
        sp.slept_night = Some(3);
    }
    server.run_id = [3; 16];
    server.calendar_id = [8; 16];
    let clock = crate::sim_clock::SavedClock {
        tick_counter: 90_000,
        world_time: 15_000,
        rain_until: 91_000,
        storm_until: 90_500,
        clear_until: 0,
        weather_lock_applied: Some("storm".into()),
        nights: 12,
        was_night: Some(true),
        calendar_id: server.calendar_id,
        day_remainder: 15_000,
        day_last_tick: Some(90_000),
    };
    let row = super::super::live::capture::seat_record(&server, 0).encode_seed().unwrap();
    let mut save = neutral_save(42);
    save.authority_clock = Some(clock.clone());
    let meta = transfer_metadata(&WorldMeta::new("source")).unwrap();
    let npub_a = f.source.public_key().to_bech32().unwrap();
    let npub_b = f.recipient.public_key().to_bech32().unwrap();
    let participants = [
        ParticipantMember { npub: &npub_a, kind: MemberKind::Sidecar, schema: 1, bytes: &row },
        ParticipantMember { npub: &npub_b, kind: MemberKind::Sidecar, schema: 1, bytes: &row },
    ];
    let agreements = vec![
        Agreement { participant: f.core.source_persona, proof: [1; 32] },
        Agreement { participant: f.core.successor_persona, proof: [2; 32] },
    ];
    let packed = pack(
        CheckpointSource {
            meta: &meta,
            save: &save,
            world: &World::new(),
            disk_chunks: None,
            exhibit_dir: None,
            participants: &participants,
        },
        f.binding(agreements),
        &t.0,
    )
    .unwrap();
    let mut import = Import::new(f.admitted(packed.manifest()), &t.0, 0).unwrap();
    feed(&mut import, packed.archive());
    let receipt = import.complete(0, &mut import::NoFault).unwrap();
    let raw = receipt.received_world();

    let back = bounded_decode::world(&fs::read(raw.join("world.dat")).unwrap()).unwrap();
    assert_eq!(back.authority_clock, Some(clock.clone()), "the clock arrives whole");
    assert_eq!(back.clock(), Some(&clock));

    let seed = fs::read(raw.join(format!("joiners/{npub_b}.dat"))).unwrap();
    let record = crate::joiner_save::JoinerSave::decode(&seed).unwrap();
    let mut recipient = crate::server::ServerPlayer::new(glam::Vec3::ZERO);
    record.restore_vitals(&mut recipient, back.clock().unwrap().calendar_id);
    assert_eq!(recipient.slept_night, Some(3), "the mark stands under the calendar the recipient restores");
    record.restore_vitals(&mut recipient, server.run_id);
    assert_eq!(recipient.slept_night, None, "and means nothing under the source's run id");
}

#[test]
fn handover_checkpoint_refuses_a_clock_no_build_could_have_written() {
    let t = Temp::new();
    let f = Fixture::new();
    let meta = transfer_metadata(&WorldMeta::new("source")).unwrap();
    let mut save = neutral_save(42);
    save.authority_clock = Some(crate::sim_clock::SavedClock {
        tick_counter: 1,
        world_time: 0,
        rain_until: u64::MAX,
        storm_until: 0,
        clear_until: 0,
        weather_lock_applied: None,
        nights: 0,
        was_night: None,
        calendar_id: [1; 16],
        day_remainder: 0,
        day_last_tick: None,
    });
    assert!(validate_neutral(&save).is_err(), "a window that never ends is refused");
    assert!(
        pack(
            CheckpointSource { meta: &meta, save: &save, world: &World::new(), disk_chunks: None, exhibit_dir: None, participants: &[] },
            f.binding(vec![]),
            &t.0
        )
        .is_err()
    );
}

/// Tier 3 T §2.2: the handover import is one of the paths that carries a world's pace inside the
/// metadata it copies. The pace survives the transfer copy, the packed archive and the received
/// working world, and none of the three decides it.
#[test]
fn a_handover_copy_keeps_the_pace() {
    for pace in 0..=crate::save::PACE_MAX {
        let t = Temp::new();
        let f = Fixture::new();
        let mut original = WorldMeta::new("source");
        original.pace = pace;
        let meta = transfer_metadata(&original).unwrap();
        assert_eq!(meta.pace, pace, "pace {pace}: the transfer copy keeps it");
        let packed = pack(
            CheckpointSource { meta: &meta, save: &neutral_save(42), world: &World::new(), disk_chunks: None, exhibit_dir: None, participants: &[] },
            f.binding(vec![]),
            &t.0,
        )
        .unwrap();
        let mut import = Import::new(f.admitted(packed.manifest()), &t.0, 0).unwrap();
        feed(&mut import, packed.archive());
        let receipt = import.complete(0, &mut import::NoFault).unwrap();
        let read = |dir: PathBuf| -> WorldMeta { serde_json::from_slice(&fs::read(dir.join("world_meta.json")).unwrap()).unwrap() };
        assert_eq!(read(receipt.received_world()).pace, pace, "pace {pace}: the received copy keeps it");
        assert_eq!(read(receipt.working_world()).pace, pace, "pace {pace}: the working world keeps it");
    }
}

/// Tier 3 S3 C4 (T §11.2, "Chunk records"): a handover pack carries a chunk's free bits in its member, and
/// the import hands them to the received world as they were packed: a loaded chunk, an evicted one, a
/// snapshot's owned copy, and a chunk file taken from disk as it is. Called by
/// `test_integration::chunk_records::free_provenance_survives_every_chunk_writer_and_reader`.
pub(crate) fn free_provenance_through_a_handover() {
    let decode_member = |raw: &Path, name: &str| {
        crate::chunk_record::decode(&fs::read(raw.join("chunks").join(name)).unwrap()).expect("a record")
    };
    for via_snapshot in [false, true] {
        let t = Temp::new();
        let f = Fixture::new();
        let disk = t.0.join("chunks");
        fs::create_dir(&disk).unwrap();
        // A chunk file on disk with a free section, packed as it is.
        let mut on_disk = Chunk::new();
        on_disk.set(1, 1, 1, crate::block::OAK_LOG);
        on_disk.set_placed(1, 1, 1, true);
        let mut mask = [0u64; crate::chunk::PLACED_WORDS];
        let idx = 1 + 16 + 256; // x + z * 16 + y * 256 with (1, 1, 1)
        mask[idx / 64] |= 1u64 << (idx % 64);
        fs::write(disk.join("9_0_0.chunk"), crate::chunk_record::encode(&on_disk, Some(&mask))).unwrap();
        let mut world = World::new();
        for c in [(1, 70, 1), (40, 70, 1)] {
            world.place_player_block_as_deciding(c.0, c.1, c.2, crate::block::OAK_LOG, None, true);
        }
        world.place_player_block_as_deciding(3, 70, 3, crate::block::OAK_LOG, None, false);
        assert!(world.evict_column(2, 0), "the second free log's column is evicted");
        let meta = transfer_metadata(&WorldMeta::new("source")).unwrap();
        let save = neutral_save(42);
        let packed = if via_snapshot {
            let snap = Snapshot::take(
                neutral_save(42),
                SnapshotSource { meta: &meta, world: &world, disk_chunks: Some(&disk), exhibit_dir: None, participants: &[] },
                Limits::default(),
            )
            .unwrap();
            pack_snapshot(snap, f.binding(vec![]), &t.0, Limits::default(), &PackControl::default()).unwrap()
        } else {
            pack(
                CheckpointSource { meta: &meta, save: &save, world: &world, disk_chunks: Some(&disk), exhibit_dir: None, participants: &[] },
                f.binding(vec![]),
                &t.0,
            )
            .unwrap()
        };
        let mut import = Import::new(f.admitted(packed.manifest()), &t.0, 0).unwrap();
        feed(&mut import, packed.archive());
        let receipt = import.complete(0, &mut import::NoFault).unwrap();
        let raw = receipt.received_world();
        let bit = |m: &Option<[u64; crate::chunk::PLACED_WORDS]>, x: usize, y: usize, z: usize| {
            let i = x + z * 16 + y * 256;
            m.as_ref().is_some_and(|m| (m[i / 64] >> (i % 64)) & 1 == 1)
        };
        // Loaded: (1, 70, 1) is free; (3, 70, 3), beside it, is paid, so the mask names one cell.
        let (_, m) = decode_member(&raw, "0_4_0.chunk");
        assert!(bit(&m, 1, 6, 1) && !bit(&m, 3, 6, 3), "snapshot {via_snapshot}: the loaded chunk's free bit, and only it");
        // Evicted: (40, 70, 1) lives in the evicted store, and its mask went with it.
        let (_, m) = decode_member(&raw, "2_4_0.chunk");
        assert!(bit(&m, 8, 6, 1), "snapshot {via_snapshot}: the evicted chunk's free bit");
        // A disk file the pack takes as it is keeps its section.
        let (_, m) = decode_member(&raw, "9_0_0.chunk");
        assert!(bit(&m, 1, 1, 1), "snapshot {via_snapshot}: the disk file carries its section");
        // [D] (S3, review of C4, 2026-11-19): the successor's WORKING copy, loaded the way a world is
        // loaded, holds the free blocks: the import's chunk members reached the world it plays.
        let _root = crate::save::WorldsRootGuard::new("c4-handover-working");
        fn copy_tree(from: &Path, to: &Path) {
            fs::create_dir_all(to).unwrap();
            for entry in fs::read_dir(from).unwrap() {
                let entry = entry.unwrap();
                let target = to.join(entry.file_name());
                if entry.file_type().unwrap().is_dir() {
                    copy_tree(&entry.path(), &target);
                } else {
                    fs::copy(entry.path(), &target).unwrap();
                }
            }
        }
        copy_tree(&receipt.working_world(), &crate::save::world_dir("c4-successor"));
        let mut back = World::new();
        crate::save::load_world_writing_nothing("c4-successor", &mut back).expect("the working copy loads");
        assert!(back.is_free_cell(1, 70, 1), "snapshot {via_snapshot}: the loaded free block is free in the working copy");
        assert!(back.is_free_cell(40, 70, 1), "snapshot {via_snapshot}: the evicted free block is free in the working copy");
        assert!(!back.is_free_cell(3, 70, 3), "snapshot {via_snapshot}: the paid block is paid in the working copy");
        assert!(back.is_free_cell(9 * 16 + 1, 1, 1), "snapshot {via_snapshot}: the disk file's free block is free in the working copy");
    }
}

/// [D] (S3, review of C4, 2026-11-19): the import's member check reads a chunk member through the record
/// codec, so a member of a length no record has is refused here, whatever the manifest said of it.
#[test]
fn the_import_member_check_refuses_a_chunk_of_a_wrong_length() {
    use super::super::manifest::{Manifest, Member};
    let t = Temp::new();
    let manifest = Manifest {
        source: [0; 32],
        receiver: [0; 32],
        world: [1; 16],
        lineage: [1; 16],
        transfer: [1; 16],
        generation: 0,
        stream_length: 1,
        stream_hash: [1; 32],
        agreements: vec![],
        members: vec![],
    };
    let check = |len: usize| {
        let path = t.0.join("member.chunk");
        fs::write(&path, vec![0u8; len]).unwrap();
        let member = Member { path: "chunks/0_0_0.chunk".into(), kind: MemberKind::Chunk, length: len as u64, digest: [0; 32], schema: 1 };
        import::validate_member(&path, &member, &manifest)
    };
    for len in [0usize, 1, 100, 8_191, 8_193, 8_703, 8_705, 9_215, 9_217] {
        assert!(check(len).is_err(), "{len} bytes is not a chunk record");
    }
    for len in [8_192usize, 8_704, 9_216] {
        assert!(check(len).is_ok(), "{len} bytes is a chunk record");
    }
}

/// Tier 3 S3 C4: a chunk member is 8,192, 8,704 or 9,216 bytes, and the pack refuses a file of any
/// other length from the disk index before it writes a member.
#[test]
fn a_handover_pack_refuses_a_chunk_file_of_a_wrong_length() {
    for len in [0usize, 1, 8_191, 8_193, 8_703, 8_705, 9_215, 9_217, 9_300] {
        let t = Temp::new();
        let f = Fixture::new();
        let disk = t.0.join("chunks");
        fs::create_dir(&disk).unwrap();
        fs::write(disk.join("0_0_0.chunk"), vec![0u8; len]).unwrap();
        let meta = transfer_metadata(&WorldMeta::new("source")).unwrap();
        let result = pack(
            CheckpointSource { meta: &meta, save: &neutral_save(42), world: &World::new(), disk_chunks: Some(&disk), exhibit_dir: None, participants: &[] },
            f.binding(vec![]),
            &t.0,
        );
        assert!(result.is_err(), "{len} bytes is not a chunk record");
    }
    for len in [8_192usize, 8_704, 9_216] {
        let t = Temp::new();
        let f = Fixture::new();
        let disk = t.0.join("chunks");
        fs::create_dir(&disk).unwrap();
        fs::write(disk.join("0_0_0.chunk"), vec![0u8; len]).unwrap();
        let meta = transfer_metadata(&WorldMeta::new("source")).unwrap();
        let result = pack(
            CheckpointSource { meta: &meta, save: &neutral_save(42), world: &World::new(), disk_chunks: Some(&disk), exhibit_dir: None, participants: &[] },
            f.binding(vec![]),
            &t.0,
        );
        assert!(result.is_ok(), "{len} bytes is a chunk record");
    }
}

/// Tier 3 S3 C3s (T §6.2, T §11.2), [D] (S3, review of C3r, 2026-11-19): a Plan build carried by a handover
/// reaches the successor presettled. The source holds a three-plank build (nothing free: no Place) with its
/// first two paid planks standing; the pack's save is the handover's own (`save::build_world_save`, which adds
/// the presettled debits back, here none, so the lock is the source's three). The successor's working copy,
/// loaded the way a world is loaded, debits the two standing planks (one unit left) and ends with three paid
/// planks from three units. Called by
/// `test_integration::plan_cut_matrix::a_successor_and_a_keep_restore_presettle_a_handed_over_plan`.
pub(crate) fn a_handed_over_plan_is_presettled_by_the_successor() {
    use crate::block::OAK_PLANKS as PLANK;
    use crate::plan::{CapturedCell, ConstructionAnchorData, PlanData};
    let t = Temp::new();
    let f = Fixture::new();
    let anchor = (400, 63, 420);
    let mut design = PlanData::debug_3x3_stone();
    (design.width, design.depth, design.height) = (3, 1, 1);
    design.cells = (0..3u8).map(|x| CapturedCell { rx: x, ry: 0, rz: 0, block_id: PLANK, meta: 0 }).collect();
    let mut world = World::new();
    world.set_block(anchor.0, anchor.1, anchor.2, crate::block::DIRT);
    world.place_player_block(anchor.0, anchor.1 + 1, anchor.2, PLANK);
    world.place_player_block(anchor.0 + 1, anchor.1 + 1, anchor.2, PLANK);
    world.construction_anchors.insert(
        anchor,
        ConstructionAnchorData {
            plan: design,
            rotations: 0,
            anchor,
            placed_index: 0,
            locked_materials: vec![crate::item::ItemStack::new_block(PLANK, 3)],
            is_creative_build: false,
            pace_divider: 1,
            pace_counter: 0,
            builder_credit: None,
        },
    );
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(0.0, 70.0, 0.0), 1.0);
    // The handover's own rows for the anchors (`build_world_save` adds the presettled debits back), in the pack's
    // neutral save (no personal attribution).
    let record = crate::save::build_world_save(&world, std::slice::from_ref(&slot), 42, &[], &[], None, None).expect("the handover's record");
    let mut save = neutral_save(42);
    save.construction_anchors = record.construction_anchors;
    let meta = transfer_metadata(&WorldMeta::new("source")).unwrap();
    let packed = pack(
        CheckpointSource { meta: &meta, save: &save, world: &world, disk_chunks: None, exhibit_dir: None, participants: &[] },
        f.binding(vec![]),
        &t.0,
    )
    .unwrap();
    let mut import = Import::new(f.admitted(packed.manifest()), &t.0, 0).unwrap();
    feed(&mut import, packed.archive());
    let receipt = import.complete(0, &mut import::NoFault).unwrap();
    let _root = crate::save::WorldsRootGuard::new("c3s-handover-plan");
    fn copy_tree(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy_tree(&entry.path(), &target);
            } else {
                fs::copy(entry.path(), &target).unwrap();
            }
        }
    }
    copy_tree(&receipt.working_world(), &crate::save::world_dir("c3s-successor"));
    let mut back = World::new();
    crate::save::load_world_writing_nothing("c3s-successor", &mut back).expect("the working copy loads");
    let locked = |w: &World| -> u32 {
        w.construction_anchors[&anchor].locked_materials.iter().map(|s| u32::from(s.count)).sum()
    };
    assert_eq!(locked(&back), 1, "the successor's restore debited the two standing paid planks");
    assert_eq!(back.presettled.get(&anchor).map(|s| s.len()), Some(2), "both are presettled");
    while !crate::plan::build_is_complete(&back, anchor) {
        crate::plan::tick_build_reporting(&mut back, anchor);
    }
    let paid = (0..3).filter(|dx| back.get_block(anchor.0 + dx, anchor.1 + 1, anchor.2) == PLANK && !back.is_free_cell(anchor.0 + dx, anchor.1 + 1, anchor.2)).count();
    assert_eq!(paid, 3, "three paid planks from three units");
    let done = crate::plan::complete_build(&mut back, anchor).expect("completed");
    assert!(done.leftovers.is_empty(), "nothing is returned: {:?}", done.leftovers);
}

// ── Tier 3 S7: a crew's build through a handover, and the bounded decode of field 64 ──

/// Tier 3 S7 (T §8, test T7a) — a crew's build under way is packed with its crew row (field 64) and the
/// successor's working copy, opened the way a server opens a world folder (its meta's pace applied, nothing
/// forced), keeps the row and its first machine beat stamps four cells. Called by `test_integration::crews::a_checkpoint_and_a_handover_resume_a_crew_at_its_pace`.
pub(crate) fn a_handed_over_crew_resumes_at_its_pace() {
    use crate::block::STONE;
    use crate::plan::{CapturedCell, ConstructionAnchorData, PlanData};
    let t = Temp::new();
    let f = Fixture::new();
    let anchor = (400, 63, 420);
    let mut design = PlanData::debug_3x3_stone();
    (design.width, design.depth, design.height) = (10, 1, 1);
    design.cells = (0..10u8).map(|x| CapturedCell { rx: x, ry: 0, rz: 0, block_id: STONE, meta: 0 }).collect();
    let mut world = World::new();
    world.pace = 2;
    world.set_block(anchor.0, anchor.1, anchor.2, crate::block::DIRT);
    world.construction_anchors.insert(
        anchor,
        ConstructionAnchorData {
            plan: design,
            rotations: 0,
            anchor,
            placed_index: 0,
            locked_materials: vec![crate::item::ItemStack::new_block(STONE, 10)],
            is_creative_build: false,
            pace_divider: 1,
            pace_counter: 0,
            builder_credit: None,
        },
    );
    world.places.crews.insert(anchor);
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(0.0, 70.0, 0.0), 1.0);
    let record = crate::save::build_world_save(&world, std::slice::from_ref(&slot), 42, &[], &[], None, None).expect("the handover's record");
    let mut save = neutral_save(42);
    save.construction_anchors = record.construction_anchors;
    save.places = record.places;
    assert_eq!(save.places.as_ref().map(|p| p.crews.clone()), Some(vec![anchor]), "the pack carries the row");
    let mut source_meta = WorldMeta::new("source");
    source_meta.pace = 2;
    let meta = transfer_metadata(&source_meta).unwrap();
    assert_eq!(meta.pace, 2, "the handover's metadata carries the pace");
    let packed = pack(
        CheckpointSource { meta: &meta, save: &save, world: &world, disk_chunks: None, exhibit_dir: None, participants: &[] },
        f.binding(vec![]),
        &t.0,
    )
    .unwrap();
    let mut import = Import::new(f.admitted(packed.manifest()), &t.0, 0).unwrap();
    feed(&mut import, packed.archive());
    let receipt = import.complete(0, &mut import::NoFault).unwrap();
    let _root = crate::save::WorldsRootGuard::new("s7-handover-crew");
    fn copy_tree(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy_tree(&entry.path(), &target);
            } else {
                fs::copy(entry.path(), &target).unwrap();
            }
        }
    }
    copy_tree(&receipt.working_world(), &crate::save::world_dir("s7-successor"));
    // The successor opens the working copy as a server opens a world folder: its meta's rules (the pace)
    // applied by the open, nothing forced; its first beat is its own machine tick.
    let mut server = crate::server::GameServer::new(0, "s7-successor".into(), 42);
    server.initial_load_generating(false).expect("the working copy opens");
    assert_eq!(server.world.pace, 2, "the successor runs at the source's pace, from the handed-over meta");
    assert!(server.world.places.crews.contains(&anchor), "the successor keeps the crew row");
    server.simulates_block_machines = true;
    let mut h = crate::test_harness::TestHost::adopt(server);
    let mut moved = None;
    for _ in 0..4 {
        h.tick(1);
        let now = h.server.world.construction_anchors.get(&anchor).map(|d| d.placed_index);
        if now != Some(0) {
            moved = now;
            break;
        }
    }
    assert_eq!(moved, Some(4), "the successor's first beat stamps four cells");
}

/// Tier 3 S7 (test T7b) — the handover's bounded `world.dat` decode (`bounded_decode::world`), for a test outside
/// this module.
pub(crate) fn bounded_world_decode(bytes: &[u8]) -> Result<WorldSave> {
    super::bounded_decode::world(bytes)
}

/// Does the handover's bounded decode refuse `bytes`?
pub(crate) fn bounded_world_decode_refuses(bytes: &[u8]) -> bool {
    bounded_world_decode(bytes).is_err()
}

/// The neutral `WorldSave` a handover's pack holds, for a test outside this module.
pub(crate) fn neutral_save_for_tests(seed: u32) -> WorldSave {
    neutral_save(seed)
}

// ── Tier 3 S6a F2b: the keep (WorldSave field 65) through the packer and the importer ──

/// The `i`th full-size kept body: an award just under 1 MiB whose lineage hashes do not compress.
fn full_size_body(i: u32) -> crate::plan_keep_save::SavedKeptPlan {
    use sha2::{Digest, Sha256};
    let mut p = crate::plan::PlanData::debug_3x3_stone();
    p.derivation_chain = (0..12_000u32)
        .map(|k| crate::plan::DerivationLink {
            author_npub: String::new(),
            plan_name: String::new(),
            license: Default::default(),
            captured_at: 0,
            plan_hash: Sha256::digest([i.to_le_bytes(), k.to_le_bytes()].concat()).into(),
        })
        .collect();
    let award = crate::plan_wash::washed(&p);
    assert!(crate::plan_wash::is_keepable(&award, crate::plan_wash::blocks()), "a full-size award");
    let body = crate::plan_keep::deflate(&crate::plan_keep::encode(&award)).into_vec();
    crate::plan_keep_save::SavedKeptPlan { marker: crate::plan::marker(&award), body }
}

/// Full-size kept bodies, more of them than the importer's budget admits in one save (it charges twice a
/// blob's length against 128 MiB less the file). Made once.
fn bodies_past_the_budget() -> &'static [crate::plan_keep_save::SavedKeptPlan] {
    static BODIES: std::sync::OnceLock<Vec<crate::plan_keep_save::SavedKeptPlan>> = std::sync::OnceLock::new();
    BODIES.get_or_init(|| {
        let (mut out, mut total) = (Vec::new(), 0usize);
        for i in 0u32.. {
            if total > 48 * 1024 * 1024 {
                break;
            }
            let b = full_size_body(1000 + i);
            total += b.body.len();
            out.push(b);
        }
        out
    })
}

/// A neutral save whose keep holds the first `n` of [`bodies_past_the_budget`], each bound at a cell.
fn save_with_bodies(n: usize) -> WorldSave {
    use crate::plan_keep_save::{SavedPlanKeep, SavedPlaquePlan};
    let bodies = bodies_past_the_budget()[..n].to_vec();
    let plaques = bodies
        .iter()
        .enumerate()
        .map(|(i, b)| SavedPlaquePlan { x: i as i32, y: 65, z: 0, marker: b.marker, generated: false })
        .collect();
    let mut s = neutral_save(42);
    s.plan_keep = Some(SavedPlanKeep { bodies, plaques });
    s
}

/// `save` as the packer writes `world.dat`: the encoding and the current footer.
fn world_dat_bytes(save: &WorldSave) -> Vec<u8> {
    let mut b = bincode::serialize(save).unwrap();
    b.extend_from_slice(&crate::save_format::footer_bytes(crate::save_format::SAVE_FORMAT_VERSION));
    b
}

/// The most full-size bodies the importer's own bounded decode admits in a save, found by bisection with
/// that decoder. Since the pack washes the keep (review finding 6), only Plans a copy would accept reach
/// the packer's own importer check, so the budget is met with real awards, not filler bytes.
fn importer_boundary() -> usize {
    static BOUNDARY: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *BOUNDARY.get_or_init(|| {
        let (mut lo, mut hi) = (0usize, bodies_past_the_budget().len());
        assert!(super::bounded_decode::world(&world_dat_bytes(&save_with_bodies(lo))).is_ok());
        assert!(super::bounded_decode::world(&world_dat_bytes(&save_with_bodies(hi))).is_err(), "past the budget");
        while hi - lo > 1 {
            let mid = lo + (hi - lo) / 2;
            if super::bounded_decode::world(&world_dat_bytes(&save_with_bodies(mid))).is_ok() {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        lo
    })
}

fn pack_save(f: &Fixture, t: &Temp, save: &WorldSave) -> Result<PackedCheckpoint> {
    let meta = transfer_metadata(&WorldMeta::new("source")).unwrap();
    pack(
        CheckpointSource { meta: &meta, save, world: &World::new(), disk_chunks: None, exhibit_dir: None, participants: &[] },
        f.binding(vec![]),
        &t.0,
    )
}

fn import_packed(f: &Fixture, t: &Temp, packed: &PackedCheckpoint) -> WorldSave {
    let mut import = Import::new(f.admitted(packed.manifest()), &t.0, 0).unwrap();
    feed(&mut import, packed.archive());
    let receipt = import.complete(0, &mut import::NoFault).expect("the import completes");
    crate::save::read_world_save(&fs::read(receipt.received_world().join("world.dat")).unwrap()).expect("world.dat reads")
}

/// Tier 3 S12a (D14) — the checkpoint boundary and its member: the packer refuses a save whose lines field is
/// populated (the receiver's decoder runs the same `validate_neutral`), and the neutral copy's `world.dat`
/// member, packed and admitted, holds no line and no byte of the persona. Called by
/// `test_integration::gates::lines_are_scrubbed_from_every_copy_another_owner_can_hold`.
pub(crate) fn a_checkpoint_member_carries_no_line(lines: crate::gates::SavedGates, persona: [u8; 32]) {
    let (t, f) = (Temp::new(), Fixture::new());
    let mut save = neutral_save(42);
    save.gates = Some(lines);
    assert!(pack_save(&f, &t, &save).is_err(), "the packer refuses a populated lines field");
    save.gates = None;
    let packed = pack_save(&f, &t, &save).expect("the neutral copy packs");
    let mut import = Import::new(f.admitted(packed.manifest()), &t.0, 0).unwrap();
    feed(&mut import, packed.archive());
    let receipt = import.complete(0, &mut import::NoFault).expect("the import completes");
    let member = fs::read(receipt.received_world().join("world.dat")).unwrap();
    assert_eq!(crate::save::read_world_save(&member).expect("world.dat reads").gates, None, "the member has no line");
    assert!(!member.windows(32).any(|w| w == persona), "nor the persona's bytes");
}

/// S11b, S12a-15 — the receiver's own check, not only the packer's: an otherwise valid signed checkpoint whose
/// `world.dat` member was crafted with a populated lines field (field 68, under the current footer, the
/// manifest's member hashes matching) is refused by the importer (`bounded_decode::world` runs
/// `validate_neutral`), and the same member with the field empty is admitted (the control).
#[test]
fn a_crafted_member_with_a_line_is_refused_by_the_receiver() {
    let lines = crate::gates::SavedGates {
        lines: vec![crate::gates::SavedLine { x: 30, y: 123, z: -13, destination: [0xA7; 32], ordinal: 1 }],
        next_ordinal: 2,
    };
    for populated in [true, false] {
        let (t, f) = (Temp::new(), Fixture::new());
        let packed = simple_pack(&f, &t.0);
        let (file, manifest) = altered_archive(
            &packed,
            |rows| {
                let at = rows.iter().position(|r| r.path == "world.dat").unwrap();
                let mut save = neutral_save(42);
                save.gates = populated.then(|| lines.clone());
                rows[at].bytes = crate::save_format::encode_world_save(&save).unwrap();
            },
            true,
        );
        let mut importer = Import::new(f.admitted(&manifest), &t.0, 0).unwrap();
        feed(&mut importer, &file);
        let got = importer.complete(0, &mut import::NoFault);
        if populated {
            assert!(
                matches!(got, Err(Error::Invalid("a line names a person"))),
                "the receiver refuses a member naming a line: {:?}",
                got.as_ref().err()
            );
        } else {
            assert!(got.is_ok(), "the same member with no line is admitted: {:?}", got.as_ref().err());
        }
    }
}

/// The share filled with full-size Plans (awards just under 1 MiB whose lineage hashes do not compress)
/// travels through a handover: packed, then admitted by the importer's bounded decoder, which charges a
/// sequence 128 bytes and more an element and a byte blob twice its length, so only the blob shape fits.
#[test]
fn a_handover_carries_a_full_keep() {
    use crate::plan_keep_save::{SavedPlanKeep, SavedPlaquePlan};
    let mut keep = SavedPlanKeep::default();
    let mut total = 0u64;
    for i in 0u32.. {
        let body = full_size_body(i);
        if total + body.body.len() as u64 > crate::plan_keep::SHARE_BYTES {
            break;
        }
        total += body.body.len() as u64;
        keep.plaques.push(SavedPlaquePlan { x: i as i32, y: 65, z: 0, marker: body.marker, generated: false });
        keep.bodies.push(body);
    }
    assert!(total > crate::plan_keep::SHARE_BYTES - 1024 * 1024, "the share is full: {total}");
    keep.bodies.sort_by_key(|k| k.marker);
    let mut save = neutral_save(42);
    save.plan_keep = Some(keep);
    let (t, f) = (Temp::new(), Fixture::new());
    let packed = pack_save(&f, &t, &save).expect("packs");
    assert_eq!(import_packed(&f, &t, &packed).plan_keep, save.plan_keep, "the keep arrives whole");
}

/// A world whose `world.dat` passes the 64 MiB file cap but whose keep's blobs the importer's decoder will
/// not admit is refused by the packer itself, with the importer's own error, and nothing is left behind.
#[test]
fn a_world_too_big_for_the_importer_is_refused_by_the_packer_with_the_importers_message() {
    let save = save_with_bodies(importer_boundary() + 1);
    let bytes = world_dat_bytes(&save);
    assert!(bytes.len() < super::bounded_decode::WORLD_BYTES, "the file cap alone would let it through");
    let importer = super::bounded_decode::world(&bytes).err().expect("the importer refuses it");
    let (t, f) = (Temp::new(), Fixture::new());
    let packer = pack_save(&f, &t, &save).err().expect("the packer refuses it");
    assert_eq!(format!("{packer:?}"), format!("{importer:?}"), "with the importer's message");
    assert_eq!(fs::read_dir(&t.0).unwrap().count(), 0, "no archive or scratch is left");
}

/// The longest blob the importer admits packs, imports, and arrives whole.
#[test]
fn one_just_inside_the_importers_budget_packs_and_imports() {
    let n = importer_boundary();
    let save = save_with_bodies(n);
    let len: usize = bodies_past_the_budget()[..n].iter().map(|b| b.body.len()).sum();
    assert!(len > 32 * 1024 * 1024, "the budget, not the share, sets it: {len}");
    let (t, f) = (Temp::new(), Fixture::new());
    let packed = pack_save(&f, &t, &save).expect("packs");
    let back = import_packed(&f, &t, &packed);
    assert_eq!(back.plan_keep, save.plan_keep, "the bodies arrive whole");
}

/// Tier 3 S6a, review finding 6 — a handover never carries an unwashed body. An imported world's keep (its
/// blobs kept unread by the load) holds, under its own true marker, an award with an author npub written
/// into it, stored without compression so the npub's own bytes are in the blob, bound at one plaque; beside
/// it a shipped award bound at another. Handed over before either plaque is used, through the session's
/// pack (a snapshot): the recipient's `world.dat` (received and working copies) holds no byte of that npub
/// nor of its blob, the authored plaque's binding is gone (its plaque reads "not kept") and the other still
/// copies. The packer itself refuses the unwashed save, and nothing is left behind.
#[test]
fn a_handover_never_carries_a_kept_body_that_names_an_author() {
    use crate::plan_keep_save::{SavedKeptPlan, SavedPlanKeep, SavedPlaquePlan};
    use std::io::Write;
    let npub = crate::world_export::tests::key_npub();
    let award = crate::plan_wash::award_shipped(&crate::satoshi::starter_hut_plan());
    let mut authored = crate::plan_wash::washed(&crate::satoshi::starter_hut_plan());
    authored.name = "Named Elsewhere".into();
    authored.author_npub = npub.clone();
    let stored = {
        let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::none());
        e.write_all(&crate::plan_keep::encode(&authored)).unwrap();
        e.finish().unwrap()
    };
    let has = |hay: &[u8], needle: &[u8]| hay.windows(needle.len()).any(|w| w == needle);
    assert!(has(&stored, npub.as_bytes()), "the npub's bytes are in the stored blob");
    let (bad, good) = ((3, 65, 0), (5, 65, 0));
    let bad_marker = crate::plan::marker(&authored);
    let mut save = neutral_save(42);
    let mut bodies = vec![
        SavedKeptPlan { marker: bad_marker, body: stored.clone() },
        SavedKeptPlan { marker: crate::plan::marker(&award), body: crate::plan_keep::deflate(&crate::plan_keep::encode(&award)).into_vec() },
    ];
    bodies.sort_by_key(|b| b.marker);
    save.plan_keep = Some(SavedPlanKeep {
        bodies,
        plaques: vec![
            SavedPlaquePlan { x: bad.0, y: bad.1, z: bad.2, marker: bad_marker, generated: false },
            SavedPlaquePlan { x: good.0, y: good.1, z: good.2, marker: crate::plan::marker(&award), generated: false },
        ],
    });
    assert!(has(&world_dat_bytes(&save), npub.as_bytes()), "the source's own save holds the npub");

    let (t, f) = (Temp::new(), Fixture::new());
    let refused = pack_save(&f, &t, &save);
    assert!(matches!(refused, Err(Error::Invalid(_))), "the packer refuses an unwashed keep");
    assert_eq!(fs::read_dir(&t.0).unwrap().count(), 0, "and leaves nothing behind");

    let meta = transfer_metadata(&WorldMeta::new("source")).unwrap();
    let world = World::new();
    let snap = Snapshot::take(
        save,
        SnapshotSource { meta: &meta, world: &world, disk_chunks: None, exhibit_dir: None, participants: &[] },
        Limits::default(),
    )
    .unwrap();
    let packed = pack_snapshot(snap, f.binding(vec![]), &t.0, Limits::default(), &PackControl::default()).expect("packs");
    let mut import = Import::new(f.admitted(packed.manifest()), &t.0, 0).unwrap();
    feed(&mut import, packed.archive());
    let receipt = import.complete(0, &mut import::NoFault).expect("the import completes");
    for dir in [receipt.received_world(), receipt.working_world()] {
        let dat = fs::read(dir.join("world.dat")).unwrap();
        assert!(!has(&dat, npub.as_bytes()), "{dir:?}: no byte of the npub");
        assert!(!has(&dat, &stored[..64]), "{dir:?}: nor of its blob");
        let back = crate::save::read_world_save(&dat).expect("world.dat reads");
        let keep = back.plan_keep.as_ref().expect("Some");
        assert!(keep.bodies.iter().all(|b| b.marker != bad_marker), "the authored body is gone");
        let mut w = World::new();
        crate::plan_keep_save::restore(&mut w, &back);
        assert_eq!(w.plan_keep.binding(bad), None, "its plaque is unbound");
        assert_eq!(crate::plan_copy::body_for(&mut w, bad), Err(crate::plan_copy::CopyRefusal::NotKept), "and reads not kept");
        assert_eq!(crate::plan_copy::body_for(&mut w, good), Ok(award.clone()), "the shipped award still copies");
    }
}

/// Tier 3 S9-1 fix round (review major) — a received `world.dat` whose containers hold a Work Plaque or a Ribbon
/// (a sender from before the fix) lands without them: the receiver's one transform drops them before it writes
/// the `received` and `working` copies (read here by the bounded decoder, which does not scrub), the stones beside
/// them stay, and the receipt binds the scrubbed `world.dat` on resume.
#[test]
fn a_received_never_item_stack_lands_scrubbed() {
    use crate::works::fixtures::{plant_containers, planted_left};
    let mut save = neutral_save(42);
    plant_containers(&mut save);
    assert_eq!(planted_left(&save), (8, 7), "planted");
    let dat = world_dat_bytes(&save);
    let (t, f) = (Temp::new(), Fixture::new());
    let packed = simple_pack(&f, &t.0);
    let (file, manifest) = altered_archive(
        &packed,
        |rows| {
            let at = rows.iter().position(|r| r.path == "world.dat").unwrap();
            rows[at].bytes = dat.clone();
        },
        true,
    );
    let mut import = Import::new(f.admitted(&manifest), &t.0, 0).unwrap();
    feed(&mut import, &file);
    let receipt = import.complete(0, &mut import::NoFault).expect("the checkpoint lands");
    for dir in [receipt.received_world(), receipt.working_world()] {
        let back = bounded_decode::world(&fs::read(dir.join("world.dat")).unwrap()).expect("world.dat decodes");
        assert_eq!(planted_left(&back), (0, 7), "{dir:?}: no never item, every stone");
    }
    assert!(Import::resume(f.admitted(&manifest), &t.0).is_ok(), "the receipt binds the scrubbed world.dat");
}

/// The 2026-12 security review (E1 2, B2 path 4): a sender cannot vouch for a sign. A checkpoint whose
/// `world.dat` marks a sign with any words as the game's lands with that mark gone (so a reader whose chat is off
/// does not see them), as a file import keeps it: only words this build writes itself keep it. A scenario whose
/// names are the sender's lands without it. The receipt binds the washed `world.dat` on resume.
#[test]
fn a_neutral_copy_carries_no_game_marked_sign() {
    use crate::save::{SavedSign, SavedSignWriter};
    use crate::writing::Writer;
    let mut save = neutral_save(42);
    let ours = crate::millrace::SIGN_TEXTS[2];
    for (x, text) in [(1, "meet me at the oak"), (2, ours)] {
        save.signs.push(SavedSign { x, y: 80, z: 0, data: crate::sign::SignData { text: text.into(), writer: None } });
        save.sign_writers.push(SavedSignWriter { x, y: 80, z: 0, writer: Writer::Game });
    }
    assert!(validate_neutral(&save).is_ok(), "the neutral check lets the game's mark through");
    let dat = world_dat_bytes(&save);
    let mut meta = transfer_metadata(&WorldMeta::new("source")).unwrap();
    let mut theirs = crate::scenario::satori_rush_def();
    theirs.display_name = "meet me at the oak".into();
    meta.scenario_def = Some(theirs.to_json().unwrap());
    let meta_bytes = serde_json::to_vec(&meta).unwrap();
    let (t, f) = (Temp::new(), Fixture::new());
    let packed = simple_pack(&f, &t.0);
    let (file, manifest) = altered_archive(
        &packed,
        |rows| {
            let at = rows.iter().position(|r| r.path == "world.dat").unwrap();
            rows[at].bytes = dat.clone();
            let at = rows.iter().position(|r| r.path == "world_meta.json").unwrap();
            rows[at].bytes = meta_bytes.clone();
        },
        true,
    );
    let mut import = Import::new(f.admitted(&manifest), &t.0, 0).unwrap();
    feed(&mut import, &file);
    let receipt = import.complete(0, &mut import::NoFault).expect("the checkpoint lands");
    for dir in [receipt.received_world(), receipt.working_world()] {
        let back = bounded_decode::world(&fs::read(dir.join("world.dat")).unwrap()).expect("world.dat decodes");
        assert_eq!(back.sign_writers, vec![SavedSignWriter { x: 2, y: 80, z: 0, writer: Writer::Game }], "{dir:?}");
        let mut w = World::new();
        crate::save::apply_world_save_state(&mut w, &back);
        let sign = w.sign_at((1, 80, 0)).expect("the sign stands");
        assert!(!crate::writing::Reader::blocked(Some([7; 32])).shows(sign.writer.as_ref()), "{dir:?}");
    }
    let working: WorldMeta =
        serde_json::from_slice(&fs::read(receipt.working_world().join("world_meta.json")).unwrap()).unwrap();
    assert_eq!(working.scenario_def, None, "the sender's scenario text does not land");
    assert!(Import::resume(f.admitted(&manifest), &t.0).is_ok(), "the receipt binds the washed world.dat");
}

/// A Satori Rush world saved by 0.7.2 (no arena pad in its definition yet) is handed over with its run.
#[test]
fn a_handed_over_0_7_2_satori_rush_world_keeps_its_run() {
    let save = neutral_save(42);
    let dat = world_dat_bytes(&save);
    let mut meta = transfer_metadata(&WorldMeta::new("source")).unwrap();
    meta.scenario_def = Some(crate::scenario::SATORI_RUSH_0_7_2_SAVED.to_string());
    let meta_bytes = serde_json::to_vec(&meta).unwrap();
    let (t, f) = (Temp::new(), Fixture::new());
    let packed = simple_pack(&f, &t.0);
    let (file, manifest) = altered_archive(
        &packed,
        |rows| {
            let at = rows.iter().position(|r| r.path == "world.dat").unwrap();
            rows[at].bytes = dat.clone();
            let at = rows.iter().position(|r| r.path == "world_meta.json").unwrap();
            rows[at].bytes = meta_bytes.clone();
        },
        true,
    );
    let mut import = Import::new(f.admitted(&manifest), &t.0, 0).unwrap();
    feed(&mut import, &file);
    let receipt = import.complete(0, &mut import::NoFault).expect("the checkpoint lands");
    let working: WorldMeta =
        serde_json::from_slice(&fs::read(receipt.working_world().join("world_meta.json")).unwrap()).unwrap();
    assert_eq!(working.scenario_def, meta.scenario_def, "the released scenario lands");
}

/// Tier 3 S6a, review 2 (the receiver MAJOR) — a checkpoint from a sender that did not wash its keep (a
/// round-one sender: its `world.dat` hand-packed here, signed with correct member hashes, not packed by this
/// sender) carries an author's npub in a kept body's derivation link while the body's title is canonical. The
/// receiver washes before it writes: the checkpoint still lands, its `received` and `working` `world.dat`
/// hold no byte of the npub, the authored plaque is unbound and reads not kept, the award still copies, and
/// the receipt (which binds the washed `world.dat`) verifies again on resume.
#[test]
fn an_older_senders_checkpoint_with_an_author_in_its_keep_lands_washed() {
    use crate::plan_keep_save::fixtures::{author_in_a_link, has};
    use crate::plan_keep_save::{SavedKeptPlan, SavedPlanKeep, SavedPlaquePlan};
    let npub = crate::world_export::tests::key_npub();
    let (_, am, ablob) = author_in_a_link(&npub);
    let award = crate::plan_wash::award_shipped(&crate::satoshi::starter_hut_plan());
    let (bad, good) = ((3, 65, 0), (5, 65, 0));
    let mut save = neutral_save(42);
    save.plan_keep = Some(SavedPlanKeep {
        bodies: vec![
            SavedKeptPlan { marker: am, body: ablob.clone() },
            SavedKeptPlan { marker: crate::plan::marker(&award), body: crate::plan_keep::deflate(&crate::plan_keep::encode(&award)).into_vec() },
        ],
        plaques: vec![
            SavedPlaquePlan { x: bad.0, y: bad.1, z: bad.2, marker: am, generated: false },
            SavedPlaquePlan { x: good.0, y: good.1, z: good.2, marker: crate::plan::marker(&award), generated: false },
        ],
    });
    let dat = world_dat_bytes(&save);
    assert!(has(&dat, npub.as_bytes()), "the sender's world.dat holds the npub");
    let (t, f) = (Temp::new(), Fixture::new());
    let packed = simple_pack(&f, &t.0);
    let (file, manifest) = altered_archive(
        &packed,
        |rows| {
            let at = rows.iter().position(|r| r.path == "world.dat").unwrap();
            rows[at].bytes = dat.clone();
        },
        true,
    );
    let mut import = Import::new(f.admitted(&manifest), &t.0, 0).unwrap();
    feed(&mut import, &file);
    let receipt = import.complete(0, &mut import::NoFault).expect("the checkpoint lands");
    for dir in [receipt.received_world(), receipt.working_world()] {
        let bytes = fs::read(dir.join("world.dat")).unwrap();
        assert!(!has(&bytes, npub.as_bytes()), "{dir:?}: no byte of the npub");
        let back = crate::save::read_world_save(&bytes).expect("world.dat reads");
        let keep = back.plan_keep.as_ref().expect("Some");
        assert!(keep.bodies.iter().all(|b| b.marker != am), "{dir:?}: the authored body is gone");
        let mut w = World::new();
        crate::plan_keep_save::restore(&mut w, &back);
        assert_eq!(w.plan_keep.binding(bad), None, "{dir:?}: its plaque is unbound");
        assert_eq!(crate::plan_copy::body_for(&mut w, bad), Err(crate::plan_copy::CopyRefusal::NotKept), "{dir:?}: and reads not kept");
        assert_eq!(crate::plan_copy::body_for(&mut w, good), Ok(award.clone()), "{dir:?}: the award still copies");
    }
    assert!(Import::resume(f.admitted(&manifest), &t.0).is_ok(), "the receipt binds the washed world.dat");
    drop(import);
    let offline = OfflineRecovery {
        expected_context: f.root.digest(),
        recipient_runtime: f.core.successor_runtime,
        recipient_persona: f.core.successor_persona,
        source_authority: None,
    };
    let recovered = RecoveredCheckpoint::recover(&t.0, [2; 16], [4; 16], offline).expect("offline recovery verifies the washed world.dat");
    assert_eq!(recovered.manifest_hash(), receipt.manifest_hash());
}

/// Tier 3 S6a, review 3 (finding 3) — the receipt verifier derives the washed `world.dat` from the signed
/// archive member and does not take a washed world on trust. After an older sender's author-bearing
/// checkpoint lands washed, both copies of `world.dat` are replaced by a washed, neutral world with another
/// seed (no longer than the member), and `receipt.dat` is rewritten to bind it with the receipt's own
/// encoding: a local receipt as consistent as can be made. Resume and offline recovery both refuse it; the
/// genuine washed import verified before the swap.
#[test]
fn a_substituted_washed_world_with_a_consistent_local_receipt_is_refused() {
    use crate::plan_keep_save::fixtures::author_in_a_link;
    use crate::plan_keep_save::{SavedKeptPlan, SavedPlanKeep, SavedPlaquePlan};
    let npub = crate::world_export::tests::key_npub();
    let (_, am, ablob) = author_in_a_link(&npub);
    let mut save = neutral_save(42);
    save.plan_keep = Some(SavedPlanKeep {
        bodies: vec![SavedKeptPlan { marker: am, body: ablob }],
        plaques: vec![SavedPlaquePlan { x: 3, y: 65, z: 0, marker: am, generated: false }],
    });
    let dat = world_dat_bytes(&save);
    let (t, f) = (Temp::new(), Fixture::new());
    let packed = simple_pack(&f, &t.0);
    let (file, manifest) = altered_archive(
        &packed,
        |rows| {
            let at = rows.iter().position(|r| r.path == "world.dat").unwrap();
            rows[at].bytes = dat.clone();
        },
        true,
    );
    let mut import = Import::new(f.admitted(&manifest), &t.0, 0).unwrap();
    feed(&mut import, &file);
    let receipt = import.complete(0, &mut import::NoFault).expect("the checkpoint lands");
    drop(import);
    assert!(Import::resume(f.admitted(&manifest), &t.0).is_ok(), "the genuine washed import verifies");
    let offline = || OfflineRecovery {
        expected_context: f.root.digest(),
        recipient_runtime: f.core.successor_runtime,
        recipient_persona: f.core.successor_persona,
        source_authority: None,
    };
    assert!(RecoveredCheckpoint::recover(&t.0, [2; 16], [4; 16], offline()).is_ok(), "and recovers offline");

    let other = world_dat_bytes(&neutral_save(43));
    let member = manifest.members.iter().find(|m| m.kind == MemberKind::WorldData).unwrap();
    assert!((other.len() as u64) < member.length, "the substitute is no longer than the member");
    assert!(crate::plan_keep_save::is_washed(&crate::save::read_world_save(&other).unwrap().plan_keep), "and is washed");
    for dir in [receipt.received_world(), receipt.working_world()] {
        fs::write(dir.join("world.dat"), &other).unwrap();
    }
    let directory = receipt.directory().to_path_buf();
    let a = f.admitted(&manifest);
    let meta = super::super::hash(&fs::read(directory.join("working/world_meta.json")).unwrap());
    let admission = super::super::hash(&fs::read(directory.join("admission.dat")).unwrap());
    let rewritten = super::receipt::receipt_bytes(&a, meta, admission, super::super::hash(&other)).unwrap();
    fs::write(directory.join("receipt.dat"), rewritten).unwrap();
    assert!(Import::resume(f.admitted(&manifest), &t.0).is_err(), "resume refuses the substituted world");
    assert!(RecoveredCheckpoint::recover(&t.0, [2; 16], [4; 16], offline()).is_err(), "and so does offline recovery");
}

/// Tier 3 S6a, review of F6 (finding 1) — the verifier accepts a local `world.dat` only when it is the washed
/// transform of the signed member, never the signed member's own bytes when the two differ. An older sender's
/// checkpoint carries an author's npub in its keep; after it lands washed, both copies of `world.dat` are put
/// back to the signed, unwashed member and `receipt.dat` is rewritten to bind it: a local receipt as consistent
/// as can be made. Resume and offline recovery both refuse it.
#[test]
fn the_unwashed_signed_world_with_a_consistent_local_receipt_is_refused() {
    use crate::plan_keep_save::fixtures::{author_in_a_link, has};
    use crate::plan_keep_save::{SavedKeptPlan, SavedPlanKeep, SavedPlaquePlan};
    let npub = crate::world_export::tests::key_npub();
    let (_, am, ablob) = author_in_a_link(&npub);
    let mut save = neutral_save(42);
    save.plan_keep = Some(SavedPlanKeep {
        bodies: vec![SavedKeptPlan { marker: am, body: ablob }],
        plaques: vec![SavedPlaquePlan { x: 3, y: 65, z: 0, marker: am, generated: false }],
    });
    let dat = world_dat_bytes(&save);
    assert!(has(&dat, npub.as_bytes()), "the signed member holds the npub");
    let (t, f) = (Temp::new(), Fixture::new());
    let packed = simple_pack(&f, &t.0);
    let (file, manifest) = altered_archive(
        &packed,
        |rows| {
            let at = rows.iter().position(|r| r.path == "world.dat").unwrap();
            rows[at].bytes = dat.clone();
        },
        true,
    );
    let mut import = Import::new(f.admitted(&manifest), &t.0, 0).unwrap();
    feed(&mut import, &file);
    let receipt = import.complete(0, &mut import::NoFault).expect("the checkpoint lands");
    drop(import);
    assert!(Import::resume(f.admitted(&manifest), &t.0).is_ok(), "the genuine washed import verifies");
    let offline = || OfflineRecovery {
        expected_context: f.root.digest(),
        recipient_runtime: f.core.successor_runtime,
        recipient_persona: f.core.successor_persona,
        source_authority: None,
    };
    assert!(RecoveredCheckpoint::recover(&t.0, [2; 16], [4; 16], offline()).is_ok(), "and recovers offline");

    let member = manifest.members.iter().find(|m| m.kind == MemberKind::WorldData).unwrap();
    assert_eq!((dat.len() as u64, super::super::hash(&dat)), (member.length, member.digest), "the stale copy is the signed member itself");
    for dir in [receipt.received_world(), receipt.working_world()] {
        fs::write(dir.join("world.dat"), &dat).unwrap();
    }
    let directory = receipt.directory().to_path_buf();
    let a = f.admitted(&manifest);
    let meta = super::super::hash(&fs::read(directory.join("working/world_meta.json")).unwrap());
    let admission = super::super::hash(&fs::read(directory.join("admission.dat")).unwrap());
    let rewritten = super::receipt::receipt_bytes(&a, meta, admission, super::super::hash(&dat)).unwrap();
    fs::write(directory.join("receipt.dat"), rewritten).unwrap();
    assert!(Import::resume(f.admitted(&manifest), &t.0).is_err(), "resume refuses the unwashed signed world");
    assert!(RecoveredCheckpoint::recover(&t.0, [2; 16], [4; 16], offline()).is_err(), "and so does offline recovery");
}

/// Tier 3 S9-2 fix round (review M3) — a signed `world.dat` member whose Works field is past the cap is refused,
/// measured before the blob is copied (`works::state::blob`): a source never sends one (its `neutralise` drops a
/// field it cannot read), so only a hand-made member holds one. A member within the cap keeps its field.
#[test]
fn a_checkpoint_member_with_a_works_field_past_the_cap_is_refused() {
    use crate::places::state::PlaceKey;
    use crate::works::state::{SavedWorksBlob, MAX_WORKS_BYTES};
    let over = Some(SavedWorksBlob { rows: vec![0u8; MAX_WORKS_BYTES as usize + 1] });
    let small = crate::works::save::encode(&crate::works::testing::field(vec![crate::works::testing::chosen(PlaceKey::new(0, 0), (8, 64, 8))]));
    for (what, works, kept) in [("past the cap", over, false), ("within the cap", small, true)] {
        let (t, f) = (Temp::new(), Fixture::new());
        let packed = simple_pack(&f, &t.0);
        let works2 = works.clone();
        let (file, manifest) = altered_archive(
            &packed,
            |rows| {
                let at = rows.iter().position(|r| r.path == "world.dat").unwrap();
                let mut save = neutral_save(42);
                save.works = works2.clone();
                rows[at].bytes = crate::save_format::encode_world_save(&save).unwrap();
            },
            true,
        );
        let mut importer = Import::new(f.admitted(&manifest), &t.0, 0).unwrap();
        feed(&mut importer, &file);
        crate::works::state::blob::take_largest_copy();
        let completed = importer.complete(0, &mut import::NoFault);
        assert!(crate::works::state::blob::take_largest_copy() as u64 <= MAX_WORKS_BYTES, "{what}: no blob past the cap copied");
        if !kept {
            assert!(completed.is_err(), "{what}: refused");
            continue;
        }
        let receipt = completed.unwrap_or_else(|e| panic!("{what}: admitted: {e:?}"));
        let got = crate::save::read_world_save(&fs::read(receipt.received_world().join("world.dat")).unwrap()).expect("world.dat reads");
        assert_eq!(got.works, works, "{what}");
    }
}

/// S11b G1, S11-11 (T9) — the checkpoint receiver holds the Plan tables to the same 2 MiB cap as an archive
/// import and a load: a signed `world.dat` member whose tables are past it together is admitted with both
/// tables dropped (never written to `received`), and a maker table past the cap is not decoded for the seat
/// check (it is dropped, so a seat named inside it refuses nothing). A member within the cap keeps its tables.
#[test]
fn a_checkpoint_member_with_plan_tables_past_the_cap_arrives_without_them() {
    use crate::plan_tables::{Drew, MakerRow, SavedTable, MAX_TABLE_BYTES};
    let over = SavedTable { rows: vec![0u8; MAX_TABLE_BYTES as usize + 1] };
    let seat_table_past = |limit| {
        let rows = crate::test_integration::plan_tables::makers_past(limit, Drew::Key(crate::authorship::AuthorKey::Local(0)));
        SavedTable { rows: bincode::serialize(&rows).unwrap() }
    };
    let seat_table = seat_table_past(MAX_TABLE_BYTES);
    assert!(seat_table.rows.len() as u64 > MAX_TABLE_BYTES);
    let small = SavedTable { rows: bincode::serialize(&std::collections::BTreeMap::<[u8; 32], MakerRow>::new()).unwrap() };
    // S11b G3b (S11-11) — a seat-naming maker table within the cap on its own, with a marks table that takes the
    // two past it together: dropped together, never decoded for the seat check.
    let half_seat_table = seat_table_past(MAX_TABLE_BYTES / 2);
    let half_marks = SavedTable { rows: vec![0u8; MAX_TABLE_BYTES as usize / 2] };
    assert!(half_seat_table.rows.len() as u64 <= MAX_TABLE_BYTES && half_marks.rows.len() as u64 <= MAX_TABLE_BYTES);
    assert!((half_seat_table.rows.len() + half_marks.rows.len()) as u64 > MAX_TABLE_BYTES);
    let cases: [(&str, Option<SavedTable>, Option<SavedTable>, bool); 4] = [
        ("marks past the cap", None, Some(over), false),
        ("a seat-naming maker table past the cap", Some(seat_table), None, false),
        ("a seat-naming maker table within the cap, past it with the marks", Some(half_seat_table), Some(half_marks), false),
        ("within the cap", Some(small.clone()), Some(small), true),
    ];
    for (what, makers, marks, kept) in cases {
        let (t, f) = (Temp::new(), Fixture::new());
        let packed = simple_pack(&f, &t.0);
        let (makers2, marks2) = (makers.clone(), marks.clone());
        let (file, manifest) = altered_archive(
            &packed,
            |rows| {
                let at = rows.iter().position(|r| r.path == "world.dat").unwrap();
                let mut save = neutral_save(42);
                save.plan_makers = makers2.clone();
                save.plan_marks = marks2.clone();
                rows[at].bytes = crate::save_format::encode_world_save(&save).unwrap();
            },
            true,
        );
        let mut importer = Import::new(f.admitted(&manifest), &t.0, 0).unwrap();
        feed(&mut importer, &file);
        let receipt = importer.complete(0, &mut import::NoFault).unwrap_or_else(|e| panic!("{what}: admitted: {e:?}"));
        let got = crate::save::read_world_save(&fs::read(receipt.received_world().join("world.dat")).unwrap()).expect("world.dat reads");
        if kept {
            // The 2026-12 security review, E1 section 3: within the cap, the receiver runs the import's scrub (no
            // maker row; marks checked), so an empty marks table reads back as none.
            let _ = (makers, marks);
            assert_eq!((got.plan_makers, got.plan_marks), (None, None), "{what}: scrubbed as an import scrubs");
        } else {
            assert_eq!((got.plan_makers, got.plan_marks), (None, None), "{what}: both tables dropped");
        }
    }
}

/// The 2026-12 security review, E1 sections 3 and 4 — the receiver runs the scrub an archive import runs: a
/// source host's maker table naming someone (who drew a design here, who holds its mark) arrives as no table,
/// and a mark that does not check out against its design hash is dropped; and a construction anchor whose
/// Plan the game could not have started (255 a side, 100,000 cells) is dropped while a sound one stays.
#[test]
fn a_checkpoint_member_arrives_with_its_tables_scrubbed_and_no_unsound_anchor() {
    use crate::authorship::AuthorKey;
    use crate::plan::{ConstructionAnchorData, PlanData};
    use crate::plan_mark::MarkKey;
    use crate::plan_tables::{Drew, MakerRow, MarkRow, SavedTable};
    use std::collections::BTreeMap;
    let victim = Keys::new(SecretKey::from_slice(&[0x55; 32]).unwrap()).public_key().to_bech32().unwrap();
    let design = [7u8; 32];
    let mark = MarkKey([9u8; 32]);
    let makers: BTreeMap<[u8; 32], MakerRow> = [(
        design,
        MakerRow {
            drew: Some(Drew::Key(AuthorKey::Npub(victim.clone()))),
            holds: [(mark, AuthorKey::Npub(victim))].into_iter().collect(),
        },
    )]
    .into_iter()
    .collect();
    let marks: BTreeMap<MarkKey, MarkRow> =
        [(mark, MarkRow { design_hash: design, sig: [1u8; 64], ancestors: vec![] })].into_iter().collect();
    let anchor = |at: (i32, i32, i32), plan: PlanData| crate::save::SavedConstructionAnchor {
        x: at.0,
        y: at.1,
        z: at.2,
        data: ConstructionAnchorData {
            plan,
            rotations: 0,
            anchor: at,
            placed_index: 0,
            locked_materials: vec![],
            is_creative_build: true,
            pace_divider: 1,
            pace_counter: 0,
            builder_credit: None,
        },
    };
    let sound = PlanData::debug_3x3_stone();
    let mut huge = sound.clone();
    (huge.width, huge.depth, huge.height) = (255, 255, 255);
    huge.cells = vec![sound.cells[0]; 100_000];

    let (t, f) = (Temp::new(), Fixture::new());
    let packed = simple_pack(&f, &t.0);
    let (file, manifest) = altered_archive(
        &packed,
        |rows| {
            let at = rows.iter().position(|r| r.path == "world.dat").unwrap();
            let mut save = neutral_save(42);
            save.plan_makers = Some(SavedTable { rows: bincode::serialize(&makers).unwrap() });
            save.plan_marks = Some(SavedTable { rows: bincode::serialize(&marks).unwrap() });
            save.construction_anchors = vec![anchor((0, 64, 0), sound.clone()), anchor((40, 64, 0), huge)];
            rows[at].bytes = crate::save_format::encode_world_save(&save).unwrap();
        },
        true,
    );
    let mut importer = Import::new(f.admitted(&manifest), &t.0, 0).unwrap();
    feed(&mut importer, &file);
    let receipt = importer.complete(0, &mut import::NoFault).expect("admitted");
    let got = crate::save::read_world_save(&fs::read(receipt.received_world().join("world.dat")).unwrap()).expect("world.dat reads");
    assert_eq!(got.plan_makers, None, "no maker row from the source");
    assert_eq!(got.plan_marks, None, "a mark that does not check out is dropped");
    // Read as the receiver wrote it (a load would drop the anchor again on its own).
    let raw = super::bounded_decode::world(&fs::read(receipt.received_world().join("world.dat")).unwrap()).unwrap();
    assert_eq!(raw.construction_anchors.len(), 1, "the unsound anchor is dropped by the receiver");
    assert_eq!((raw.construction_anchors[0].x, raw.construction_anchors[0].z), (0, 0), "the sound one stays");
}

// ── The Libraries' shelves (field 71) ──

/// Spec W §3.7a — a handover carries a shelf whole, the maker's key and mark with it, so the maker can still take
/// the drawing down on the new owner's computer. The packer refuses a shelf its wash has not been over, and a row
/// whose body is missing in a hand-made checkpoint arrives without it.
#[test]
fn a_checkpoint_carries_the_shelves_and_drops_a_row_with_no_body() {
    use crate::plan_keep_save::{SavedKeptPlan, SavedPlanKeep};
    use crate::plan_tables::SavedTable;
    use crate::works::library_shelf::{Drawing, ShelfAt};
    let body = crate::plan_wash::washed(&crate::satoshi::starter_hut_plan());
    let marker = crate::plan::marker(&body);
    let blob = crate::plan_keep::deflate(&crate::plan_keep::encode(&body)).to_vec();
    let at = ShelfAt { place: crate::places::state::PlaceKey::new(1, 2), incarnation: 3 };
    let good = Drawing {
        body: marker,
        design: crate::plan_wash::design_hash(&body),
        mark: Some(crate::plan_mark::MarkKey([4; 32])),
        maker: Some([5; 32]),
        parents: vec![[6; 32]],
    };
    let lost = Drawing { body: [7; 32], design: [8; 32], ..good.clone() };
    let field = |rows: &[Drawing]| Some(SavedTable { rows: bincode::serialize(&[(at, rows.to_vec())].to_vec()).unwrap() });
    let mut save = neutral_save(42);
    save.plan_keep = Some(SavedPlanKeep { bodies: vec![SavedKeptPlan { marker, body: blob }], plaques: Vec::new() });
    save.library_shelves = field(std::slice::from_ref(&good));
    let (t, f) = (Temp::new(), Fixture::new());
    let packed = pack_save(&f, &t, &save).expect("packs");
    assert_eq!(import_packed(&f, &t, &packed).library_shelves, save.library_shelves, "as it was");

    let whole = save.library_shelves.clone();
    save.library_shelves = field(&[good, lost]);
    let (t, f) = (Temp::new(), Fixture::new());
    assert!(pack_save(&f, &t, &save).is_err(), "a row with no body is never packed");
    save.library_shelves = whole.clone();
    let packed = pack_save(&f, &t, &save).unwrap();
    let (file, manifest) = altered_archive(
        &packed,
        |rows| {
            let at = rows.iter().position(|r| r.path == "world.dat").unwrap();
            save.library_shelves = {
                let mut r: Vec<(ShelfAt, Vec<Drawing>)> = bincode::deserialize(&whole.as_ref().unwrap().rows).unwrap();
                let lost = Drawing { body: [7; 32], design: [8; 32], ..r[0].1[0].clone() };
                r[0].1.push(lost);
                Some(SavedTable { rows: bincode::serialize(&r).unwrap() })
            };
            rows[at].bytes = crate::save_format::encode_world_save(&save).unwrap();
        },
        true,
    );
    let mut importer = Import::new(f.admitted(&manifest), &t.0, 0).unwrap();
    feed(&mut importer, &file);
    let receipt = importer.complete(0, &mut import::NoFault).expect("admitted");
    let got = crate::save::read_world_save(&fs::read(receipt.received_world().join("world.dat")).unwrap()).unwrap();
    assert_eq!(got.library_shelves, whole, "the drawing that stands up, alone");
}

/// The peak resident set of this process so far, in bytes (Linux `VmHWM`; 0 elsewhere).
fn peak_resident_bytes() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines().find_map(|l| l.strip_prefix("VmHWM:").and_then(|v| v.trim().trim_end_matches("kB").trim().parse::<u64>().ok()))
        })
        .map_or(0, |kb| kb * 1024)
}

/// A neutral world holding `n` full Satori chests (72 Block slots each, about 600 bytes of `world.dat`).
fn world_of_chests(n: i32) -> WorldSave {
    let mut w = neutral_save(1);
    let chest = |i: i32| crate::chest::ChestData {
        slots: vec![Some(crate::item::ItemStack { item: crate::item::Item::Block(1 + (i % 200) as u16), count: 64 }); 72],
        tier: crate::chest::ChestTier::Satori,
    };
    w.chests = (0..n).map(|i| crate::save::SavedChest { x: i % 4096, y: 40 + i / 4096, z: 0, data: chest(i) }).collect();
    w
}

/// A neutral world holding `n` rows of block state (13 bytes each in `world.dat`).
fn world_of_block_meta(n: i32) -> WorldSave {
    let mut w = neutral_save(1);
    w.block_meta = (0..n).map(|i| (i % 2048, 64 + i / (2048 * 64), (i / 2048) % 64, (i % 5) as u8)).collect();
    w
}

/// How the handover checkpoint's `world.dat` reader scales with world size (measurement, not a gate):
/// encode and decode time, the process's peak resident set, and the most a world of each shape can hold
/// before the reader refuses it. Run by hand: `cargo test --release --lib handover_checkpoint_ceiling --
/// --ignored --nocapture`. The figures are recorded in Spec 02 §8.4 "The handover checkpoint's ceiling".
#[test]
#[ignore = "a measurement; run by hand with --nocapture"]
fn handover_checkpoint_ceiling_measurement() {
    use std::time::Instant;
    let mb = 1024 * 1024;
    let profiles: [(&str, fn(i32) -> WorldSave, f64); 2] =
        [("full chests", world_of_chests, 600.0), ("block state rows", world_of_block_meta, 13.0)];
    for (name, make, bytes_each) in profiles {
        eprintln!("--- {name}");
        for target_mb in [1usize, 4, 16, 32, 48, 64] {
            let n = (target_mb as f64 * mb as f64 / bytes_each) as i32;
            let save = make(n);
            let t = Instant::now();
            let bytes = crate::save_format::encode_world_save(&save).unwrap();
            let encode = t.elapsed();
            drop(save);
            let t = Instant::now();
            let outcome = decode_world_for_tests(&bytes);
            let decode = t.elapsed();
            eprintln!(
                "{target_mb:>3} MB target: {n:>9} rows, world.dat {:>9} bytes, encode {:>7.0?}, decode {:>7.0?} -> {}, peak RSS so far {} MB",
                bytes.len(),
                encode,
                decode,
                outcome.as_ref().map_or_else(|e| e.clone(), |_| "ok".to_string()),
                peak_resident_bytes() / mb as u64,
            );
        }
        // The most rows that decode: bisect on the row count.
        let (mut lo, mut hi) = (1i32, (64.0 * mb as f64 / bytes_each) as i32);
        while lo + 1 < hi {
            let mid = lo + (hi - lo) / 2;
            let bytes = crate::save_format::encode_world_save(&make(mid)).unwrap();
            if bytes.len() <= WORLD_DATA_BYTES && decode_world_for_tests(&bytes).is_ok() { lo = mid } else { hi = mid }
        }
        let bytes = crate::save_format::encode_world_save(&make(lo)).unwrap();
        eprintln!("ceiling for {name}: {lo} rows, world.dat {} bytes ({:.1} MB)", bytes.len(), bytes.len() as f64 / mb as f64);
    }
}
