//! Spec "Between Worlds and Safeguarding" §1 items 1 and 2, the joined half: what
//! an exported world gives, and takes, once someone imports it.
//!
//! The first test runs a real `HostedServer` and a real `RemoteClient` over the
//! channel transport (`TestHost` does not run `HostedServer::validate_block_edit`).
//! The client signs its join request with the very key the export used to name,
//! so the server verifies the identity through the production handshake; a scrub
//! that missed a row would let its breaks through. A control run on an unscrubbed
//! archive proves the test would notice. The host's own break of a block in the
//! imported Plot needs the client game's break arm, so it is driven in
//! `test_game_harness/tests/export_import.rs` (needs a GPU adapter).

use super::joiner_authority::{cell_beside, start_open_server};
use super::push_joiner::Joiner;
use crate::auction::{AuctionData, AuctionOwner};
use crate::block;
use crate::hosted_server::{EditRefusal, HostedServer};
use crate::market_hub::{HubOwner, MarketHubData};
use crate::plot::{PlotData, PlotOwner};
use crate::protocol;
use crate::save::{SavedAuction, SavedTipJar, SavedVendor, WorldMeta, WorldSave, WorldsRootGuard};
use crate::tip_jar::{TipJarData, TipJarOwner};
use crate::vendor::{VendorData, VendorOwner};
use crate::world::World;
use crate::world_archive::{pack_world, pack_world_for_export, unpack_world_for_import};
use crate::world_export::tests::fixture;

/// The secret of the key the export used to name: the old owner of every claim.
/// The joiner signs its join request with it.
const OLD_OWNER_SECRET: [u8; 32] = [0x42; 32];

/// The old owner's public key (what the server verifies the joiner as).
fn old_owner() -> [u8; 32] {
    nostr::Keys::new(nostr::SecretKey::from_slice(&OLD_OWNER_SECRET).expect("a valid secret"))
        .public_key()
        .to_bytes()
}

fn old_owner_npub() -> String {
    crate::hosted_server::pubkey_to_npub(&old_owner())
}

/// The cells of one scene, all within a few blocks of the joiner.
#[derive(Clone, Copy)]
struct Scene {
    inside_plot: (i32, i32, i32),
    marker: (i32, i32, i32),
    vendor: (i32, i32, i32),
    jar: (i32, i32, i32),
    auction: (i32, i32, i32),
    bell: (i32, i32, i32),
}

fn scene(hs: &HostedServer, slot: usize) -> Scene {
    Scene {
        inside_plot: cell_beside(hs, slot, 1, 0, -1),
        marker: cell_beside(hs, slot, 1, 0, 1),
        vendor: cell_beside(hs, slot, 2, 0, 0),
        jar: cell_beside(hs, slot, 3, 0, 0),
        auction: cell_beside(hs, slot, 2, 0, 1),
        bell: cell_beside(hs, slot, 3, 0, 1),
    }
}

/// A save whose every claim names the old owner by npub, at the scene's cells.
fn old_owners_save(s: &Scene) -> WorldSave {
    let npub = old_owner_npub();
    let mut save = crate::world_archive::tests::minimal_world_save(1);
    save.plots = vec![PlotData::from_marker(PlotOwner::Npub(npub.clone()), s.marker.0, s.marker.1, s.marker.2)];
    save.vendors = vec![SavedVendor {
        x: s.vendor.0, y: s.vendor.1, z: s.vendor.2,
        data: VendorData { owner: Some(VendorOwner::Npub(npub.clone())), ..Default::default() },
    }];
    save.tip_jars = vec![SavedTipJar {
        x: s.jar.0, y: s.jar.1, z: s.jar.2,
        data: TipJarData { owner: Some(TipJarOwner::Npub(npub.clone())), ..Default::default() },
    }];
    save.auctions = vec![SavedAuction {
        x: s.auction.0, y: s.auction.1, z: s.auction.2,
        data: AuctionData::new(AuctionOwner::Npub(npub.clone())),
    }];
    save.market_hubs = vec![MarketHubData::from_bell(HubOwner::Npub(npub), s.bell.0, s.bell.1, s.bell.2)];
    save
}

/// How the world reaches the host.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    /// The owner's own copy, opened as their own persistence opens it (`unpack_world`, no import): the control.
    OwnCopy,
    /// A hand-made, unscrubbed archive (`pack_world`), imported.
    HandMade,
    /// An export (`pack_world_for_export`), imported.
    Export,
}

fn archive(s: &Scene, source: Source) -> Vec<u8> {
    let (meta, save, world) = (WorldMeta::new("claims"), old_owners_save(s), World::new());
    if source == Source::Export {
        pack_world_for_export(&meta, save, &world, &[]).expect("export")
    } else {
        pack_world(&meta, &save, &world, &[]).expect("pack")
    }
}

fn breaking(cell: (i32, i32, i32)) -> protocol::BlockChange {
    protocol::BlockChange { x: cell.0, y: cell.1, z: cell.2, new_block: block::AIR, meta: 0 }
}

/// What the host's validator says to the signed-in old owner's break of `cell`.
fn verdict(hs: &HostedServer, slot: usize, cell: (i32, i32, i32)) -> Result<(), EditRefusal> {
    hs.validate_block_edit(slot, &breaking(cell), protocol::ItemRef::Empty.to_wire(), 0)
}

/// The client breaks `cell`: its own input, with the edit, over the wire; one
/// server tick; then the client takes in what came back.
fn wire_break(j: &mut Joiner, hs: &mut HostedServer, cell: (i32, i32, i32)) {
    let mut input = j.input();
    let at = hs.server.players[j.slot].player.pos;
    (input.x, input.y, input.z) = (at.x, at.y, at.z);
    input.block_changes.push(breaking(cell));
    j.rc.send_input(&input).expect("connected");
    hs.tick();
    j.take_in();
}

/// Let the join's chunk push finish, acknowledging as the game loop does.
fn settle(j: &mut Joiner, hs: &mut HostedServer) {
    for _ in 0..60 {
        j.ack();
        hs.tick();
        if j.take_in() == 0 && j.rc.personal_ready() {
            return;
        }
    }
    panic!("the join never settled");
}

struct Outcome {
    plot: Result<(), EditRefusal>,
    economy: Vec<(&'static str, Result<(), EditRefusal>)>,
    imported_plots: Vec<PlotData>,
    imported_vendor_owner: Option<VendorOwner>,
    /// After a wire edit each: the blocks still standing (true) or broken (false).
    standing: Vec<(&'static str, bool)>,
}

/// Import `archive`-made worlds into a real server, as a verified joiner holding
/// the old owner's key, and try every break.
fn run(source: Source, tag: &str) -> Outcome {
    let mut hs = start_open_server(tag);
    let mut j = Joiner::join_signed(&mut hs, 2, OLD_OWNER_SECRET);
    let slot = j.slot;
    assert_eq!(hs.server.players[slot].verified_pubkey, Some(old_owner()), "verified by the signed handshake");
    settle(&mut j, &mut hs);
    let s = scene(&hs, slot);
    let blocks = [
        (s.inside_plot, block::STONE),
        (s.marker, block::PLOT_MARKER),
        (s.vendor, block::VENDOR_BLOCK),
        (s.jar, block::TIP_JAR),
        (s.auction, block::AUCTION_BLOCK),
        (s.bell, block::MARKET_BELL),
    ];
    for (c, b) in blocks {
        hs.server.world.set_block(c.0, c.1, c.2, b);
    }
    // The import itself: unpack as an importer would (or, for the control, as the owner's own copy is
    // opened), then restore the records.
    let blob = archive(&s, source);
    let (_, save, _) = if source == Source::OwnCopy {
        crate::world_archive::unpack_world(&blob, &mut World::new()).expect("unpack")
    } else {
        unpack_world_for_import(&blob, &mut World::new()).expect("import")
    };
    let imported_plots = save.plots.clone();
    let imported_vendor_owner = save.vendors[0].data.owner.clone();
    crate::save::apply_world_save_state(&mut hs.server.world, &save);
    j.changes_seen.clear();

    // The Plot: judged in a Survival world (Creative bypasses build protection).
    hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
    let plot = verdict(&hs, slot, s.inside_plot);
    let mut standing = Vec::new();
    wire_break(&mut j, &mut hs, s.inside_plot);
    standing.push(("plot cell", hs.server.world.get_block(s.inside_plot.0, s.inside_plot.1, s.inside_plot.2) == block::STONE));

    // The five economy blocks: judged where the Plot gate is out of the way, so
    // it is the owner rule that answers.
    hs.server.set_play_mode(crate::play_mode::PlayMode::Creative);
    let economy: Vec<(&'static str, Result<(), EditRefusal>)> = [
        ("Vendor", s.vendor),
        ("Tip Jar", s.jar),
        ("Auction block", s.auction),
        ("Plot Marker", s.marker),
        ("Market Bell", s.bell),
    ]
    .into_iter()
    .map(|(name, cell)| (name, verdict(&hs, slot, cell)))
    .collect();
    for (i, (name, cell, original)) in [
        ("Vendor", s.vendor, block::VENDOR_BLOCK),
        ("Tip Jar", s.jar, block::TIP_JAR),
        ("Auction block", s.auction, block::AUCTION_BLOCK),
        ("Plot Marker", s.marker, block::PLOT_MARKER),
        ("Market Bell", s.bell, block::MARKET_BELL),
    ]
    .into_iter()
    .enumerate()
    {
        wire_break(&mut j, &mut hs, cell);
        standing.push((name, hs.server.world.get_block(cell.0, cell.1, cell.2) == original));
    }
    Outcome { plot, economy, imported_plots, imported_vendor_owner, standing }
}

#[test]
fn an_imported_export_gives_no_joiner_the_old_owners_claims() {
    // Control: the owner's own copy, opened as their own, still lets its key through.
    // Without this the refusals below could be an accident of the scene.
    let control = run(Source::OwnCopy, "export-import-control");
    assert_eq!(control.plot, Ok(()), "control: the old owner may build in its own Plot");
    for (name, v) in &control.economy {
        assert_eq!(*v, Ok(()), "control: the old owner may break its own {name}");
    }
    assert!(control.standing.iter().all(|(_, up)| !up), "control: the wire edits went through: {:?}", control.standing);

    // The export: a verified joiner, signed in as the OLD OWNER's key, is refused.
    let out = run(Source::Export, "export-import-export");
    assert_eq!(out.plot, Err(EditRefusal::ForeignPlot), "a break inside the exported Plot");
    for (name, v) in &out.economy {
        assert_eq!(*v, Err(EditRefusal::EconomyOwner), "a break of the exported {name}");
    }
    assert_eq!(out.economy.len(), 5);
    assert!(out.standing.iter().all(|(_, up)| *up), "every refused break leaves its block standing: {:?}", out.standing);

    // Everything the table handed to local seat 0 belongs to seat 0 of whoever
    // imports it. (The host's own BREAK in that Plot, through the client game's
    // break arm, is `game_harness_an_imported_exports_plot_is_the_hosts_to_break`.)
    assert_eq!(out.imported_plots.len(), 1);
    assert_eq!(out.imported_plots[0].owner, PlotOwner::LocalPlayer(0));
    assert_eq!(out.imported_vendor_owner, Some(VendorOwner::LocalPlayer(0)));
    assert!(out.imported_vendor_owner.as_ref().is_some_and(|o| o.is_local(0)), "the host's seat 0 owns the Vendor");
}

/// The 2026-12 security review, B7: a hand-made archive that still names the old owner (no export scrubbed
/// it) gives a joiner holding that key nothing once imported, and the world names no owner; the import
/// hands every claim to local seat 0, as an export does.
#[test]
fn an_imported_hand_made_archive_gives_no_joiner_the_old_owners_claims() {
    let out = run(Source::HandMade, "export-import-hand-made");
    assert_eq!(out.plot, Err(EditRefusal::ForeignPlot), "a break inside the hand-made archive's Plot");
    for (name, v) in &out.economy {
        assert_eq!(*v, Err(EditRefusal::EconomyOwner), "a break of the hand-made archive's {name}");
    }
    assert_eq!(out.economy.len(), 5);
    assert_eq!(out.imported_plots[0].owner, PlotOwner::LocalPlayer(0));
    assert_eq!(out.imported_vendor_owner, Some(VendorOwner::LocalPlayer(0)));

    let mut meta = WorldMeta::new("claims");
    meta.owner_pubkey = Some(hex::encode(old_owner()));
    meta.published_to = Some(crate::save::PublishRecord {
        server_npub: old_owner_npub(),
        server_addr: "wss://example.invalid".into(),
        world_id: "w".into(),
        last_published_hash: String::new(),
        last_published_version: 0,
        last_published_unix: 0,
    });
    let blob = pack_world(&meta, &crate::world_archive::tests::minimal_world_save(1), &World::new(), &[]).expect("pack");
    let (imported, _, _) = unpack_world_for_import(&blob, &mut World::new()).expect("import");
    assert_eq!(imported.owner_pubkey, None, "the file's owner is not kept");
    assert!(imported.published_to.is_none(), "nor its publish record");
}

/// The importer's first signed-in save claims the world (`WorldMeta::claim_owner`,
/// called by every `save_world` with the current persona). An export carries no
/// owner, so it is claimed; an unscrubbed archive would have kept the old one.
/// This drives the ordinary save (`save::save_world`) with a persona set, so
/// it fails if `claim_owner` leaves the save path.
/// Export never runs on a handover path: the handover checkpoint tests (run with
/// this slice) are untouched.
#[test]
fn an_imported_export_is_claimed_by_its_first_signed_in_save() {
    let _guard = WorldsRootGuard::new("export-import-claim");
    let f = fixture();
    assert!(f.meta.owner_pubkey.is_some(), "the fixture names an owner");
    let old = pack_world(&f.meta, &f.save, &f.world, &f.images).expect("owner persistence");
    let shared = {
        let f = fixture();
        pack_world_for_export(&f.meta, f.save, &f.world, &f.images).expect("export")
    };

    // An unscrubbed archive arrives unowned too (the 2026-12 security review, B7): its owner is not kept.
    let kept = crate::native_world_io::import_world_native(&old).expect("import the unscrubbed archive");
    assert_eq!(crate::save::load_world_meta(&kept).owner_pubkey, None, "a hand-made archive's owner is not kept");

    // The export arrives with no owner.
    let name = crate::native_world_io::import_world_native(&shared).expect("import the export");
    assert_eq!(crate::save::load_world_meta(&name).owner_pubkey, None, "an exported world arrives unowned");
    assert!(crate::save::load_world_meta(&name).published_to.is_none(), "and unpublished");

    // The importer opens it and saves, as the game does: `save::save_world`, the
    // ordinary save (the autosave shares its body, `save_world_at`), which stamps
    // `claim_owner(current persona)` on the world's meta.
    let save_as = |persona: Option<&str>| {
        let mut world = World::new();
        let (loaded, _) = crate::save::load_world(&name, &mut world).expect("load the imported world");
        let seat = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(0.5, 80.0, 0.5), 1.0);
        crate::save::with_signed_in_persona(persona, || {
            crate::save::save_world(&name, &world, std::slice::from_ref(&seat), loaded.seed, &[], &[], None, None)
        })
        .expect("save");
    };
    // A guest's save claims nothing.
    save_as(None);
    assert_eq!(crate::save::load_world_meta(&name).owner_pubkey, None, "a guest's save claims nothing");
    // The first signed-in save claims it.
    let importer = "ab".repeat(32);
    save_as(Some(&importer));
    assert_eq!(
        crate::save::load_world_meta(&name).owner_pubkey.as_deref(),
        Some(importer.as_str()),
        "the importer owns it"
    );
    // And a later, different persona does not take it from them.
    save_as(Some(&"cd".repeat(32)));
    assert_eq!(crate::save::load_world_meta(&name).owner_pubkey.as_deref(), Some(importer.as_str()));
}
