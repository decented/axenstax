//! Spec "Between Worlds and Safeguarding" §1 items 1 and 2, the joined half: what
//! an exported world gives, and takes, once someone imports it.
//!
//! The first test runs a real `HostedServer` with a verified joiner over the
//! channel transport (`TestHost` does not run `HostedServer::validate_block_edit`).
//! The joiner signs in as the very key the export used to name, so a scrub that
//! missed a row would let it through; a control run on an unscrubbed archive proves
//! the test would notice.

use super::joiner_authority::{block_changes_seen, cell_beside, join_guest, send_edits, start_open_server};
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
use crate::world_export::tests::{fixture, key_npub};

/// The key the export used to name: the old owner of every claim.
const OLD_OWNER: [u8; 32] = [0x42; 32];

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
    let npub = key_npub();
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

fn archive(s: &Scene, exported: bool) -> Vec<u8> {
    let (meta, save, world) = (WorldMeta::new("claims"), old_owners_save(s), World::new());
    if exported {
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
fn run(exported: bool, tag: &str) -> Outcome {
    let mut hs = start_open_server(tag);
    let (client, slot) = join_guest(&mut hs, "Visitor");
    hs.server.players[slot].verified_pubkey = Some(OLD_OWNER);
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
    // The import itself: unpack as an importer would, then restore the records.
    let (_, save, _) = unpack_world_for_import(&archive(&s, exported), &mut World::new()).expect("import");
    let imported_plots = save.plots.clone();
    let imported_vendor_owner = save.vendors[0].data.owner.clone();
    crate::save::apply_world_save_state(&mut hs.server.world, &save);
    let _ = block_changes_seen(&client);

    // The Plot: judged in a Survival world (Creative bypasses build protection).
    hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
    let plot = verdict(&hs, slot, s.inside_plot);
    let mut standing = Vec::new();
    send_edits(&hs, &client, slot, 1, &[(s.inside_plot, block::AIR)]);
    hs.tick();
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
        send_edits(&hs, &client, slot, 2 + i as u64, &[(cell, block::AIR)]);
        hs.tick();
        standing.push((name, hs.server.world.get_block(cell.0, cell.1, cell.2) == original));
    }
    Outcome { plot, economy, imported_plots, imported_vendor_owner, standing }
}

#[test]
fn an_imported_export_gives_no_joiner_the_old_owners_claims() {
    // Control: the owner's own, unscrubbed archive still lets its key through.
    // Without this the refusals below could be an accident of the scene.
    let control = run(false, "export-import-control");
    assert_eq!(control.plot, Ok(()), "control: the old owner may build in its own Plot");
    for (name, v) in &control.economy {
        assert_eq!(*v, Ok(()), "control: the old owner may break its own {name}");
    }
    assert!(control.standing.iter().all(|(_, up)| !up), "control: the wire edits went through: {:?}", control.standing);

    // The export: a verified joiner, signed in as the OLD OWNER's key, is refused.
    let out = run(true, "export-import-export");
    assert_eq!(out.plot, Err(EditRefusal::ForeignPlot), "a break inside the exported Plot");
    for (name, v) in &out.economy {
        assert_eq!(*v, Err(EditRefusal::EconomyOwner), "a break of the exported {name}");
    }
    assert_eq!(out.economy.len(), 5);
    assert!(out.standing.iter().all(|(_, up)| *up), "every refused break leaves its block standing: {:?}", out.standing);

    // Everything the table handed to local seat 0 belongs to seat 0 of whoever
    // imports it: the host's seat 0 breaks a block in the same Plot; another
    // seat and a joiner do not.
    assert_eq!(out.imported_plots.len(), 1);
    let plot = &out.imported_plots[0];
    assert_eq!(plot.owner, PlotOwner::LocalPlayer(0));
    let (x, z) = (plot.marker.0, plot.marker.2);
    assert!(!crate::plot::is_in_foreign_plot(&out.imported_plots, x, z, 0), "the host's seat 0 may build in the Plot");
    assert!(crate::plot::is_in_foreign_plot(&out.imported_plots, x, z, 1), "another seat may not");
    assert_eq!(out.imported_vendor_owner, Some(VendorOwner::LocalPlayer(0)));
    assert!(out.imported_vendor_owner.as_ref().is_some_and(|o| o.is_local(0)), "the host's seat 0 owns the Vendor");
}

/// The importer's first signed-in save claims the world (`WorldMeta::claim_owner`,
/// called by every `save_world` with the current persona). An export carries no
/// owner, so it is claimed; an unscrubbed archive would have kept the old one.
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

    // An unscrubbed archive keeps the old owner: nothing could claim it.
    let kept = crate::native_world_io::import_world_native(&old).expect("import the unscrubbed archive");
    assert_eq!(crate::save::load_world_meta(&kept).owner_pubkey, f.meta.owner_pubkey);

    // The export arrives with no owner, and the first signed-in save claims it.
    let name = crate::native_world_io::import_world_native(&shared).expect("import the export");
    let mut meta = crate::save::load_world_meta(&name);
    assert_eq!(meta.owner_pubkey, None, "an exported world arrives unowned");
    assert!(meta.published_to.is_none(), "and unpublished");
    meta.claim_owner(None);
    assert_eq!(meta.owner_pubkey, None, "a guest's save claims nothing");
    let importer = "ab".repeat(32);
    meta.claim_owner(Some(&importer));
    crate::save::save_world_meta(&name, &meta).expect("save");
    assert_eq!(crate::save::load_world_meta(&name).owner_pubkey.as_deref(), Some(importer.as_str()), "the importer owns it");

    // And a later, different persona does not take it from them.
    let mut again = crate::save::load_world_meta(&name);
    again.claim_owner(Some(&"cd".repeat(32)));
    assert_eq!(again.owner_pubkey.as_deref(), Some(importer.as_str()));
}
