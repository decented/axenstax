//! Restart both ends from their own durable records. Check each branch
//! independently, with only its owner's Plan store accessible.
use super::*;

pub(super) fn resume(src: &Profile, dst: &Profile, original: &str) -> String {
    let sender = src.run(Ledger::install);
    let receiver = dst.run(Ledger::install);
    assert_ne!(sender, receiver);
    src.run(|| {
        let restart = Resumer::new(Backoff::PRODUCTION);
        assert_eq!(restart.resume_all(&save::worlds_root(), &receiver), 0);
        assert_eq!(restart.boot(&save::worlds_root(), &src.imports(), &sender), (1, 0));
        assert!(restart.finish_within(Duration::from_secs(60)));
        assert!(restart.attempts().iter().any(|a| a.proven && !a.import));
        assert_eq!(authority::open_guard(&save::world_dir(original)).unwrap_err().0, copy::RETIRED);
    });
    dst.run(|| {
        let restart = Resumer::new(Backoff::PRODUCTION);
        let promote = || promote::promote_activated_imports(&dst.imports(), &save::worlds_root());
        assert_eq!(restart.resume_imports(&dst.imports(), &sender), 0);
        assert!(promote().moved.is_empty());
        assert_eq!(restart.boot(&save::worlds_root(), &dst.imports(), &receiver), (0, 1));
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let moved = promote().moved;
            if !moved.is_empty() {
                assert_eq!(moved.len(), 1);
                assert!(restart.attempts().iter().any(|a| a.proven && a.import));
                assert!(promote().moved.is_empty());
                return moved.into_iter().next().unwrap();
            }
            assert!(Instant::now() < deadline, "the successor never activated");
            std::thread::sleep(Duration::from_millis(10));
        }
    })
}

fn check_window(saved: &JoinerSave, proof: &personal::Proof, who: u8, body: &PlanData, visitor: u8) {
    assert_eq!(saved.personal.as_ref().unwrap().binding.imported(), Some(&proof.binding(key(who))));
    assert!(saved.obligations_proven_zero());
    let window = saved.window().unwrap();
    let stacks: Vec<_> = window
        .inv
        .slots_iter()
        .flatten()
        .chain(&window.offhand)
        .chain(&window.cursor)
        .chain(window.grid.iter().flatten().flatten())
        .cloned()
        .collect();
    if who == SOURCE_PERSONA {
        assert_eq!(stacks, vec![stone(4), drawing(&PlanData::marker_placeholder(plan::marker(body), true))]);
    } else {
        assert_eq!(stacks, vec![stone(visitor)]);
    }
}

pub(super) fn check(
    name: &str,
    body: &PlanData,
    retained: bool,
    placed: u8,
) -> (World, PlayerSlot, Box<save::WorldSave>) {
    let dir = save::world_dir(name);
    let mut world = World::new();
    let OpenedWorld::Loaded { save: mut data, .. } = open_world(name, &mut world, AutosavePolicy::Prefer).unwrap()
    else {
        panic!("a transferred world opened empty")
    };
    let proof = personal::proof(&dir).unwrap().unwrap();
    assert_eq!(proof.is_retained(), retained);
    let owner = if retained { SOURCE_PERSONA } else { RECIPIENT_PERSONA };
    assert_eq!(proof.local_owner(), key(owner));
    let meta = save::try_load_world_meta(name).unwrap();
    assert!(meta.owner_pubkey == Some(hex::encode(key(owner))));
    assert!(meta.pop_secret.is_some() && meta.published_to.is_none() && !meta.cloud_save);
    proof.confirm_authority_durable(&dir).unwrap();
    assert!(personal::generic_copy_guard(&dir).is_err());
    assert!(personal::load_or_bootstrap(&dir, key(0x43), &proof).unwrap().is_none());

    let visitor = if placed == 2 { 5 } else { 4 };
    // Same order as native world entry. Bind an activated world's first
    // local snapshot, or check the selected snapshot and refresh its mirror.
    let selected = if let Some(snapshot) = &data.local_personal {
        let saved = JoinerSave::decode(&snapshot.0).unwrap();
        check_window(&saved, &proof, owner, body, visitor);
        personal::confirm_durable(&dir.join("world.dat")).unwrap();
        personal::write(&dir, key(owner), &saved).unwrap();
        saved
    } else {
        assert!(!retained && placed == 2);
        let saved = personal::load_or_bootstrap(&dir, key(owner), &proof).unwrap().unwrap();
        check_window(&saved, &proof, owner, body, visitor);
        data.local_personal = Some(crate::personal_value::LocalPersonalSave(saved.encode().unwrap()));
        personal::write_world_snapshot(&dir, &dir, &mut data).unwrap();
        saved
    };
    for who in [SOURCE_PERSONA, RECIPIENT_PERSONA] {
        let saved = personal::load_or_bootstrap(&dir, key(who), &proof).unwrap().unwrap();
        check_window(&saved, &proof, who, body, visitor);
    }
    let mut local = PlayerSlot::new(0, glam::Vec3::ZERO, 1.0);
    personal::install(&selected, &mut local).unwrap();
    if retained {
        assert_eq!(local.inventory.slot(7), Some(&drawing(body)));
    } else {
        assert_eq!(local.inventory.slot(3), Some(&stone(visitor)));
        assert!(local.inventory.slot(7).is_none());
        assert!(plan_store::resolve(plan::marker(body)).is_none());
        assert!(files(&dir).values().all(|bytes| !bytes.windows(body.name.len()).any(|w| w == body.name.as_bytes())));
    }
    assert!(body.is_master);
    let key = body.mark.unwrap();
    let row = &world.plan_tables.marks[&key];
    assert_eq!(row.design_hash, plan_wash::design_hash(body));
    assert!(plan_mark::verify_mark(&row.mark(key), &row.design_hash));

    // Nine paid stones are either in the site or still locked. Four
    // belong to the source. The other eight are split between the
    // returning player and the chest. Each branch must account for 21.
    let job = &world.construction_anchors[&SITE];
    assert_eq!(job.placed_index, usize::from(placed));
    assert!(!job.is_creative_build);
    assert_eq!(job.locked_materials, vec![stone(9 - placed)]);
    let author = AuthorKey::Npub(npub(&keys(SOURCE_PERSONA)));
    assert_eq!(world.authors.starter(SITE), Some(&author));
    // The 2026-12 security review: a checkpoint's maker table is scrubbed as an import's is, so a source
    // cannot name anyone as a design's maker. The received world and the source's retained copy are made by
    // the same transform, so the source's own credit goes from both.
    assert!(!world.plan_tables.makers.contains_key(&row.design_hash), "a checkpointed world kept a maker row");
    let mut count = 0;
    let y = SITE.1 + 1;
    for x in SITE.0..SITE.0 + 3 {
        for z in SITE.2..SITE.2 + 3 {
            if world.get_block(x, y, z) != block::AIR {
                assert_eq!(world.get_block(x, y, z), block::STONE);
                assert!(world.is_placed(x, y, z) && !world.is_free_cell(x, y, z));
                assert_eq!(world.author_at(x, y, z), Some(&author));
                count += 1;
            }
        }
    }
    assert_eq!(count, placed);
    let chest = world.chest_at(CHEST).unwrap();
    assert_eq!(chest.slots.iter().flatten().cloned().collect::<Vec<_>>(), vec![stone(8 - visitor)]);
    (world, local, data)
}
