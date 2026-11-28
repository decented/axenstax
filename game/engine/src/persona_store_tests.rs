//! Tier 3 S10a G2a: per-persona stores, the first-run copy, the carried Signet
//! blocks, Kenspeckle scoping and the dedicated server's install book. Every
//! test runs on its own data root, through the real readers and writers.

use super::*;
use crate::comms::Tier;
use crate::contacts::{AddedVia, Contact, Scope, SignetBlocks};
use crate::signet_contacts::test_support::write_signet;

const NOW: u64 = 1_000;
const LATER: u64 = 100_000;

fn root(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("axenstax-persona-store-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("profile")).unwrap();
    dir
}

fn friend(n: u8) -> Contact {
    Contact {
        pubkey: [n; 32],
        display_name: Some(format!("friend {n}")),
        tier: Tier::Kith,
        scope: Scope::Own,
        runtime_pubkey: None,
        added_via: AddedVia::Paste,
        added_at: 5,
        last_joined: None,
    }
}

fn kenspeckle_row(n: u8, scope: Scope) -> Contact {
    Contact { added_via: AddedVia::Kenspeckle, scope, ..friend(n) }
}

fn pubkeys(book: &[Contact]) -> Vec<[u8; 32]> {
    let mut v: Vec<_> = book.iter().map(|c| c.pubkey).collect();
    v.sort();
    v
}

const ADA: [u8; 32] = [0xa1; 32];
const BEN: [u8; 32] = [0xb2; 32];

#[test]
fn contacts_are_per_persona_and_a_sibling_sees_none_of_them() {
    let root = root("siblings");
    let ada = Stores::persona_at(root.clone(), ADA);
    let ben = Stores::persona_at(root.clone(), BEN);

    // Ada pastes a friend (the real mirror writer) and syncs Signet in her own folder.
    crate::contacts::record_in_mirror(&ada.contacts_mirror().unwrap(), friend(1)).unwrap();
    write_signet(&ada.signet().unwrap(), &[([2; 32], false), ([3; 32], true)], LATER);
    // Ben has a friend of his own.
    crate::contacts::record_in_mirror(&ben.contacts_mirror().unwrap(), friend(4)).unwrap();

    let (ada_book, ada_blocks) = crate::contacts::book_for(&ada, Vec::new(), NOW);
    assert_eq!(pubkeys(&ada_book), vec![[1; 32], [2; 32]]);
    assert_eq!(ada_blocks, SignetBlocks::Known(vec![[3; 32]]));
    let (ben_book, ben_blocks) = crate::contacts::book_for(&ben, Vec::new(), NOW);
    assert_eq!(pubkeys(&ben_book), vec![[4; 32]], "Ben sees none of Ada's mirror or Signet rows");
    assert_eq!(ben_blocks, SignetBlocks::Known(Vec::new()), "nor her Signet blocks");

    // Every store is in the persona's own folder.
    let ada_dir = persona_dir(&root, &ADA);
    assert_eq!(ada.contacts_mirror().unwrap().parent().unwrap(), ada_dir);
    assert_eq!(ada.keeps().unwrap().parent().unwrap(), ada_dir);
    assert_eq!(ada.my_servers().unwrap().parent().unwrap(), ada_dir);
    assert_eq!(ada.signet().unwrap().grant.parent().unwrap(), ada_dir);
    assert_ne!(ada.keeps(), ben.keeps());

    // Signed out: an empty book, and nowhere to write.
    let out = Stores::signed_out_at(root.clone());
    assert!(crate::contacts::book_for(&out, vec![kenspeckle_row(9, Scope::Unscoped)], NOW).0.is_empty());
    assert_eq!((out.contacts_mirror(), out.keeps(), out.my_servers(), out.signet()), (None, None, None, None));

    // The client's own reads follow whoever is signed in on it.
    let ada_hex = hex::encode(ADA);
    crate::save::with_signed_in_persona(Some(&ada_hex), || {
        assert_eq!(Stores::current().owner, Owner::Persona(ADA));
        assert_eq!(crate::contacts::current_mirror_path(), Some(persona_dir(&crate::data_dir::data_root(), &ADA).join("contacts.json")));
    });
    crate::save::with_signed_in_persona(None, || {
        assert_eq!(Stores::current().owner, Owner::SignedOut);
        assert_eq!(crate::contacts::current_mirror_path(), None);
        assert_eq!(crate::keeps::current_path(), None);
    });
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_signet_grant_is_never_migrated() {
    let root = root("grant");
    let install = Stores::install_at(root.clone());
    write_signet(&install.signet().unwrap(), &[([2; 32], false), ([3; 32], true)], LATER);
    crate::contacts::save_mirror(&install.contacts_mirror().unwrap(), &[friend(1)]).unwrap();
    let grant_before = std::fs::read(install.signet().unwrap().grant).unwrap();

    boot(&root, NOW);
    assert!(migrate_for(&root, &ADA, NOW).unwrap(), "the first sign-in runs the copy");
    let ada = Stores::persona_at(root.clone(), ADA);

    let paths = ada.signet().unwrap();
    assert!(!paths.grant.exists() && !paths.snapshot.exists(), "no grant or snapshot is copied");
    assert!(ada.contacts_mirror().unwrap().exists(), "the mirror is");
    let (book, _) = crate::contacts::book_for(&ada, Vec::new(), NOW);
    assert_eq!(pubkeys(&book), vec![[1; 32]], "the install grant's contact is not in her book");
    assert_eq!(
        std::fs::read(install.signet().unwrap().grant).unwrap(),
        grant_before,
        "the install grant stays where it is, unchanged"
    );
    assert!(install.signet().unwrap().snapshot.exists());

    // Only the first persona gets the copy, and only once.
    assert!(!migrate_for(&root, &BEN, NOW).unwrap());
    assert!(!Stores::persona_at(root.clone(), BEN).contacts_mirror().unwrap().exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_carried_signet_block_still_refuses_a_mirrored_contact() {
    let root = root("carried");
    let install = Stores::install_at(root.clone());
    // The old install-level grant blocked 3 (and named 2 as a contact).
    write_signet(&install.signet().unwrap(), &[([2; 32], false), ([3; 32], true)], LATER);
    boot(&root, NOW);
    assert_eq!(carried_blocks(&root), Carried::Known(vec![[3; 32]]));

    // Ada, and her brother, each paste 3 into their own mirror afterwards.
    for persona in [ADA, BEN] {
        let stores = Stores::persona_at(root.clone(), persona);
        crate::contacts::record_in_mirror(&stores.contacts_mirror().unwrap(), friend(3)).unwrap();
        crate::contacts::record_in_mirror(&stores.contacts_mirror().unwrap(), friend(1)).unwrap();
        let (book, blocks) = crate::contacts::load_book_with_blocks(&stores);
        assert_eq!(pubkeys(&book), vec![[1; 32]], "the carried block beats the mirror");
        assert_eq!(blocks, SignetBlocks::Known(vec![[3; 32]]), "and a hosted world refuses them");
    }

    // A persona's own Signet sync (and its Disconnect) cannot lift it.
    let ada = Stores::persona_at(root.clone(), ADA);
    write_signet(&ada.signet().unwrap(), &[([3; 32], false)], LATER);
    assert_eq!(pubkeys(&crate::contacts::book_for(&ada, Vec::new(), NOW).0), vec![[1; 32]]);
    crate::signet_contacts::store::delete_all(&ada.signet().unwrap()).unwrap();
    assert_eq!(crate::contacts::book_for(&ada, Vec::new(), NOW).1, SignetBlocks::Known(vec![[3; 32]]));
    // Signed out the block still holds.
    assert_eq!(
        crate::contacts::book_for(&Stores::signed_out_at(root.clone()), Vec::new(), NOW).1,
        SignetBlocks::Known(vec![[3; 32]])
    );
    // A second boot never re-carries over the list.
    boot(&root, NOW);
    assert_eq!(carried_blocks(&root), Carried::Known(vec![[3; 32]]));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn only_an_admin_or_a_persona_that_re_paired_clears_the_carried_blocks() {
    // No admin: nobody clears it by hand; the next re-pair of the sync clears it.
    let root = root("clear");
    write_signet(&Stores::install_at(root.clone()).signet().unwrap(), &[([3; 32], true)], LATER);
    boot(&root, NOW);
    let mut no_admin = crate::admin::HouseholdStore::open(crate::admin::AdminPaths::in_profile(&root.join("admin"), None));
    assert!(!no_admin.household().has_admin());
    assert_eq!(clear_carried_blocks(&root, &ADA, no_admin.household()), Err(ClearRefused::NoAdmin));
    assert_eq!(carried_blocks(&root), Carried::Known(vec![[3; 32]]));
    note_signet_repaired(&root, &BEN, no_admin.household());
    assert_eq!(carried_blocks(&root), Carried::Known(Vec::new()));
    // Cleared stays cleared: the next boot does not carry it again.
    boot(&root, NOW);
    assert_eq!(carried_blocks(&root), Carried::Known(Vec::new()));
    let _ = std::fs::remove_dir_all(&root);

    // With an admin: a re-pair does not clear it, nor may the re-pairer; the admin can.
    // A re-pair made while an admin is here never counts later either.
    let root2 = self::root("clear-admin");
    write_signet(&Stores::install_at(root2.clone()).signet().unwrap(), &[([3; 32], true)], LATER);
    boot(&root2, NOW);
    let mut rig = crate::admin::test_rig::Rig::new("persona-store-clear");
    let admin = nostr::Keys::generate();
    rig.claim(&admin).unwrap();
    note_signet_repaired(&root2, &ADA, rig.store.household());
    assert_eq!(carried_blocks(&root2), Carried::Known(vec![[3; 32]]));
    assert_eq!(clear_carried_blocks(&root2, &ADA, rig.store.household()), Err(ClearRefused::NotAnAdmin));
    assert_eq!(carried_blocks(&root2), Carried::Known(vec![[3; 32]]));
    clear_carried_blocks(&root2, &admin.public_key().to_bytes(), rig.store.household()).unwrap();
    assert_eq!(carried_blocks(&root2), Carried::Known(Vec::new()));
    let _ = std::fs::remove_dir_all(&root2);
}

/// G1-fix (F2/F3): a household whose admin record cannot be read is locked, not "no admin", so a
/// re-pair of the Signet sync there clears nothing.
#[test]
fn a_re_pair_on_a_locked_household_leaves_the_carried_blocks() {
    let root = root("clear-locked");
    write_signet(&Stores::install_at(root.clone()).signet().unwrap(), &[([3; 32], true)], LATER);
    boot(&root, NOW);
    let profile = root.join("admin");
    std::fs::create_dir_all(&profile).unwrap();
    std::fs::write(profile.join("admin.json"), b"{ not json").unwrap();
    let mut locked = crate::admin::HouseholdStore::open(crate::admin::AdminPaths::in_profile(&profile, None));
    assert!(locked.household().locked() && locked.household().has_admin());
    note_signet_repaired(&root, &BEN, locked.household());
    assert_eq!(carried_blocks(&root), Carried::Known(vec![[3; 32]]), "the carried blocks stay");
    assert_eq!(clear_carried_blocks(&root, &BEN, locked.household()), Err(ClearRefused::NotAnAdmin));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_dedicated_server_still_reads_the_install_book() {
    // A server with no local seat reads the install files; a host client's
    // world reads its signed-in persona's.
    let world = format!("test-persona-store-dedicated-{}", std::process::id());
    let hs = crate::hosted_server::HostedServer::start(
        0,
        world,
        77,
        0,
        crate::hosted_server::RemoteTransport::WebSocket { port: 0 },
    )
    .expect("the dedicated server starts");
    let BookSource::Install(server_root) = &hs.book_source else {
        panic!("the dedicated server must read the install book, not {:?}", hs.book_source);
    };
    assert_eq!(server_root, &crate::data_dir::data_root());
    assert_eq!(BookSource::for_local_seats(1), BookSource::SignedInPlayer);

    // Its book is the install mirror and Signet snapshot, whoever is signed in
    // on this machine.
    let root = root("dedicated");
    let install = Stores::install_at(root.clone());
    crate::contacts::save_mirror(&install.contacts_mirror().unwrap(), &[friend(1)]).unwrap();
    // Real time is read here (`load_book_with_blocks`): a snapshot good until 2096.
    write_signet(&install.signet().unwrap(), &[([2; 32], false), ([3; 32], true)], 4_000_000_000);
    crate::contacts::record_in_mirror(&Stores::persona_at(root.clone(), ADA).contacts_mirror().unwrap(), friend(5))
        .unwrap();
    let source = BookSource::Install(root.clone());
    let ada_hex = hex::encode(ADA);
    let (book, blocks) =
        crate::save::with_signed_in_persona(Some(&ada_hex), || crate::contacts::load_book_with_blocks(&source.stores()));
    assert_eq!(pubkeys(&book), vec![[1; 32], [2; 32]]);
    assert_eq!(blocks, SignetBlocks::Known(vec![[3; 32]]));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_dedicated_server_reads_its_book_after_a_client_migration_on_the_same_root() {
    let root = root("same-root");
    let install = Stores::install_at(root.clone());
    crate::contacts::save_mirror(&install.contacts_mirror().unwrap(), &[friend(1)]).unwrap();
    write_signet(&install.signet().unwrap(), &[([2; 32], false), ([3; 32], true)], LATER);
    std::fs::write(install.keeps().unwrap(), b"{\"v\":1,\"keeps\":[]}").unwrap();
    std::fs::write(install.my_servers().unwrap(), b"{\"entries\":[]}").unwrap();
    let before = crate::contacts::book_for(&install, Vec::new(), NOW);

    // A client on the same data root signs in for the first time.
    boot(&root, NOW);
    assert!(migrate_for(&root, &ADA, NOW).unwrap());
    let ada = Stores::persona_at(root.clone(), ADA);
    for (from, to) in [
        (install.contacts_mirror(), ada.contacts_mirror()),
        (install.keeps(), ada.keeps()),
        (install.my_servers(), ada.my_servers()),
    ] {
        let (from, to) = (from.unwrap(), to.unwrap());
        assert!(from.exists(), "{} was copied, not moved", from.display());
        assert_eq!(std::fs::read(&from).unwrap(), std::fs::read(&to).unwrap(), "{} is a copy", to.display());
    }
    // Ada's own copy changes; the install file does not.
    crate::contacts::record_in_mirror(&ada.contacts_mirror().unwrap(), friend(6)).unwrap();

    assert_eq!(crate::contacts::book_for(&install, Vec::new(), NOW), before, "the server's book is as it was");
    assert_eq!(pubkeys(&before.0), vec![[1; 32], [2; 32]]);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_first_run_copy_never_overwrites_a_persona_file() {
    let root = root("no-overwrite");
    let install = Stores::install_at(root.clone());
    crate::contacts::save_mirror(&install.contacts_mirror().unwrap(), &[friend(1)]).unwrap();
    let ada = Stores::persona_at(root.clone(), ADA);
    crate::contacts::record_in_mirror(&ada.contacts_mirror().unwrap(), friend(7)).unwrap();
    assert!(migrate_for(&root, &ADA, NOW).unwrap());
    assert_eq!(pubkeys(&crate::contacts::load_mirror(&ada.contacts_mirror().unwrap())), vec![[7; 32]]);
    assert!(migrated(&root));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn two_siblings_with_approval_off_see_only_their_own_kenspeckle_rows() {
    // One Kenspeckle export on the computer, with rows for each sibling and one
    // that names nobody. (G2a has no approval switch yet: "off" is the default.)
    let root = root("kenspeckle");
    let export = vec![
        kenspeckle_row(1, Scope::Owner(ADA)),
        kenspeckle_row(2, Scope::Owner(BEN)),
        kenspeckle_row(3, Scope::Unscoped),
    ];
    let ada_book = crate::contacts::book_for(&Stores::persona_at(root.clone(), ADA), export.clone(), NOW).0;
    let ben_book = crate::contacts::book_for(&Stores::persona_at(root.clone(), BEN), export.clone(), NOW).0;
    assert_eq!(pubkeys(&ada_book), vec![[1; 32], [3; 32]]);
    assert_eq!(pubkeys(&ben_book), vec![[2; 32], [3; 32]]);
    for book in [&ada_book, &ben_book] {
        for c in book {
            let unscoped = c.pubkey == [3; 32];
            assert_eq!(c.needs_approval_whatever_the_switch(), unscoped, "{c:?}");
            assert_eq!(c.scope, if unscoped { Scope::Unscoped } else { Scope::Own });
        }
    }

    // A row that names nobody keeps needing approval when it meets the
    // persona's own row for the same person, whichever arrives first.
    let ada = Stores::persona_at(root.clone(), ADA);
    crate::contacts::record_in_mirror(&ada.contacts_mirror().unwrap(), friend(3)).unwrap();
    let merged = crate::contacts::book_for(&ada, export.clone(), NOW).0;
    assert!(crate::contacts::find(&merged, &[3; 32]).unwrap().needs_approval_whatever_the_switch());
    let mut other_way = vec![friend(3)];
    crate::contacts::upsert(&mut other_way, kenspeckle_row(3, Scope::Unscoped));
    assert!(other_way[0].needs_approval_whatever_the_switch());

    // The dedicated server's install book has no persona to scope to: every row.
    let install = crate::contacts::book_for(&Stores::install_at(root.clone()), export, NOW).0;
    assert_eq!(pubkeys(&install), vec![[1; 32], [2; 32], [3; 32]]);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn contacts_dirty_is_set_on_every_sign_in_and_sign_out() {
    let root = root("watch");
    let mut watch = PersonaWatch::default();
    let ada_hex = hex::encode(ADA);
    let ben_hex = hex::encode(BEN);
    let mut step = |persona: Option<&str>| {
        let mut dirty = false;
        let changed = crate::save::with_signed_in_persona(persona, || watch.tick(&root, &mut dirty, NOW));
        let reload = watch.take_menu_reload();
        assert_eq!(changed, dirty, "{persona:?}");
        assert_eq!(reload, dirty, "{persona:?}: the lobby lists reload with the book");
        dirty
    };
    assert!(step(None), "the first look (signed out at start)");
    assert!(!step(None), "nothing changed");
    assert!(step(Some(&ada_hex)), "sign-in");
    assert!(persona_dir(&root, &ADA).is_dir(), "the new persona's folder is ready");
    assert!(!step(Some(&ada_hex)));
    assert!(step(None), "sign-out");
    assert!(step(Some(&ben_hex)), "a sibling signs in");
    assert!(step(Some(&ada_hex)), "a straight switch of persona");
    let _ = std::fs::remove_dir_all(&root);
}

/// S10a review fix D-R12 and its no-op: a clear replayed on a list already cleared changes nothing,
/// not the list (blocks written into it since) and not who cleared it. Without the no-op the second
/// call empties the list again and puts its own signer in as the one who cleared.
#[test]
fn a_replayed_clear_leaves_a_cleared_list_as_it_was() {
    let root = root("clear-replay");
    write_signet(&Stores::install_at(root.clone()).signet().unwrap(), &[([3; 32], true)], LATER);
    boot(&root, NOW);
    let mut rig = crate::admin::test_rig::Rig::new("persona-store-clear-replay");
    let (first, second) = (nostr::Keys::generate(), nostr::Keys::generate());
    rig.claim(&first).unwrap();
    rig.add(&first, crate::admin::Body::AdminAdd { subject: second.public_key(), ask_each_time: false }).unwrap();
    clear_carried_blocks(&root, &first.public_key().to_bytes(), rig.store.household()).unwrap();
    let cleared = std::fs::read_to_string(carried_path(&root)).unwrap();
    assert!(cleared.contains(&hex::encode(first.public_key().to_bytes())), "the first admin cleared it");

    // Blocks carried onto the cleared file since (a hand edit stands in for a later carry).
    let mut file = load_carried(&root).unwrap().unwrap();
    file.blocked = vec![hex::encode([9u8; 32])];
    save_carried(&root, &file).unwrap();
    let before = std::fs::read_to_string(carried_path(&root)).unwrap();

    clear_carried_blocks(&root, &second.public_key().to_bytes(), rig.store.household()).unwrap();
    assert_eq!(std::fs::read_to_string(carried_path(&root)).unwrap(), before, "a replay changes nothing");
    let _ = std::fs::remove_dir_all(&root);
}
