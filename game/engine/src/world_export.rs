//! What a world archive handed to someone else leaves behind (Spec "Between
//! Worlds and Safeguarding" §1 items 1 and 2; Spec 02 §8.5, Spec 08 §privacy).
//!
//! [`crate::world_archive::pack_world_for_export`] is the one export funnel: every
//! share path (native Save-As, the transfer folder, replay snapshots, the web's
//! backup and profile downloads) goes through it, and it calls
//! [`scrub_for_export`] before it packs. The order is fixed: the Plan author
//! preflight first (a refusal writes nothing; it reads the keep, field 65, first),
//! then the scrub (which ends with the keep's rewrite), then `pack_world`.
//!
//! The scrub is row by row, from B §1's table. Where a type already has an
//! encoding for "the local seat" every owner becomes local seat 0, so the copy
//! belongs to whoever opens it; where a type has none, the claim is removed. No
//! save or wire number moves. It is NOT the handover neutralisation, which keeps
//! identities on purpose (`handover::live::eligibility::neutralise`); export gives
//! the copy away, so no key survives in the records.
//!
//! Free text a player typed (signs, waypoint names, exhibit labels) and pictures a
//! player drew travel as they are (B §10): this module removes keys and name
//! tables from the records and claims nothing more.
//!
//! The scrub destructures [`WorldSave`] with no `..`, as
//! `WorldSave::sort_unordered_rows` does, so a field added later must say here
//! whether it names anyone.

mod plan_authors;
pub(crate) mod book_writers;
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) mod tests;

use crate::auction::AuctionOwner;
use crate::horse_ai::SteedKeeper;
use crate::market_hub::HubOwner;
use crate::plot::PlotOwner;
use crate::save::{PlayerSaveData, SavedTamedPet, SavedTamedPetData, WorldMeta, WorldSave};
use crate::tameable::{local_owner_key, OwnershipData};
use crate::tip_jar::TipJarOwner;
use crate::vendor::VendorOwner;

/// The plain line every caller of the export funnel shows (or logs, where no
/// player is at the screen) when the preflight refuses.
pub const PLAN_AUTHOR_REFUSAL: &str = "This world can't be shared yet: a Plan in it names who drew it.";

/// The local seat every claim is handed to.
const SEAT: usize = 0;

/// Apply the export rules to a world about to be handed to someone else: refuse
/// if a Plan names an author, then clear every key and name table the records
/// hold. Returns the metadata to archive; `save` is rewritten in place. On `Err`
/// nothing has been changed that matters (the caller packs nothing).
pub fn scrub_for_export(meta: &WorldMeta, save: &mut WorldSave) -> Result<WorldMeta, String> {
    if plan_authors::save_holds_a_plan_author(save) {
        return Err(PLAN_AUTHOR_REFUSAL.to_string());
    }
    let mut shared = meta.clone();
    scrub_meta(&mut shared);
    scrub_save(save);
    // Tier 3 S9-1 fix round — an export writes no Work Plaque or Ribbon stack (`works::scrub`).
    crate::works::scrub::scrub_save(save);
    // Tier 3 books — and names no writer of a book or a sign (`book_writers`).
    book_writers::wash_writers(save);
    Ok(shared)
}

/// `WorldMeta`: the Proof-of-Play secret is host-only (Spec 06 §2.2); the owner is
/// claimed afresh by the importer's first signed-in save
/// (`WorldMeta::claim_owner`); a publish record names the exporter's endpoint; an
/// override set's designs carry an `author_npub` (nothing writes the field in
/// production today).
fn scrub_meta(meta: &mut WorldMeta) {
    meta.pop_secret = None;
    meta.owner_pubkey = None;
    meta.published_to = None;
    meta.world_override = None;
}

fn scrub_pet_owner(ownership: &mut OwnershipData) {
    if !ownership.owner_pubkey.is_empty() {
        ownership.owner_pubkey = local_owner_key(SEAT);
    }
}

fn scrub_kept_by(kept_by: &mut Option<u8>) {
    if kept_by.is_some() {
        *kept_by = Some(SEAT as u8);
    }
}

fn scrub_pet(pet: &mut SavedTamedPet) {
    match &mut pet.data {
        SavedTamedPetData::Wolf(data) => scrub_pet_owner(&mut data.ownership),
        SavedTamedPetData::Nostrich(data) => scrub_pet_owner(&mut data.ownership),
        SavedTamedPetData::Companion { data, .. } | SavedTamedPetData::Companion2 { data, .. } => {
            scrub_pet_owner(&mut data.ownership)
        }
        SavedTamedPetData::Steed { data, .. } | SavedTamedPetData::Steed2 { data, .. } => {
            scrub_kept_by(&mut data.kept_by)
        }
        SavedTamedPetData::Steed3 { data, keeper, .. } => {
            scrub_kept_by(&mut data.kept_by);
            *keeper = SteedKeeper::LegacyLocal(SEAT as u8);
        }
        // A placed wild mob has no owner; a blimp names nobody (Tier 3 S8b).
        SavedTamedPetData::Authored { .. } | SavedTamedPetData::Blimp { .. } => {}
    }
}

fn scrub_credit(credit: &mut Option<crate::builder::BuilderCredit>) {
    if let Some(credit) = credit {
        credit.commissioner_npub = local_owner_key(SEAT);
    }
}

/// The owners a world file names, handed to local seat 0: every Plot, Vendor, Tip Jar, Auction and Market
/// Hub, every pet and steed, every builder credit. The export runs it before it packs; the import runs it on
/// every file that arrives (the 2026-12 security review, B7), because every share path already handed its
/// owners to seat 0, so a file that still names one is hand-made, and its keys would become claims in the
/// importer's world. The owner's own copies (the web record, the encrypted Stash blob, a world folder) are
/// never imported, so nothing of theirs is lost.
pub(crate) fn scrub_owners(save: &mut WorldSave) {
    let WorldSave {
        plots, vendors, tip_jars, auctions, market_hubs, saved_mobs, players, construction_anchors,
        architect_plaques, ..
    } = save;
    for plot in plots {
        plot.owner = PlotOwner::LocalPlayer(SEAT);
    }
    for vendor in vendors {
        if vendor.data.owner.is_some() {
            vendor.data.owner = Some(VendorOwner::LocalPlayer(SEAT));
        }
    }
    for jar in tip_jars {
        if jar.data.owner.is_some() {
            jar.data.owner = Some(TipJarOwner::LocalPlayer(SEAT));
        }
    }
    for auction in auctions {
        let data = &mut auction.data;
        data.owner = AuctionOwner::LocalPlayer(SEAT);
        // A standing bid is held by seat number, which means nothing in another
        // world: it is removed. The lot stays, and a started auction ends with no
        // bid, which returns the lot to the owner.
        data.high_bidder = None;
        data.high_bid = 0;
        data.held_sats = 0;
    }
    for hub in market_hubs {
        hub.owner = HubOwner::LocalPlayer(SEAT);
    }
    for pet in saved_mobs {
        scrub_pet(pet);
    }
    for player in players {
        let PlayerSaveData {
            tamed_pets,
            x: _, y: _, z: _, yaw: _, pitch: _, health: _, hotbar_slot: _, inventory: _,
            spawn_pos: _, hunger: _, reputation: _, armour_slots: _, kill_counter: _,
            bounties_claimed: _,
        } = player;
        for pet in tamed_pets {
            scrub_pet(pet);
        }
    }
    for anchor in construction_anchors {
        scrub_credit(&mut anchor.data.builder_credit);
    }
    for plaque in architect_plaques {
        scrub_credit(&mut plaque.chain.builder_credit);
    }
}

/// The world's metadata as it arrives from a file: no owner and no publish record of the sender's (B7, as
/// [`scrub_meta`] gives them none on the way out). The caller draws a fresh Proof-of-Play secret.
pub(crate) fn scrub_meta_for_import(meta: &mut WorldMeta) {
    meta.owner_pubkey = None;
    meta.published_to = None;
    meta.world_override = None;
}

fn scrub_save(save: &mut WorldSave) {
    scrub_owners(save);
    let WorldSave {
        // The owner rows: handed to seat 0 by `scrub_owners`, above.
        plots: _, vendors: _, tip_jars: _, auctions: _, market_hubs: _, saved_mobs: _, players: _,
        construction_anchors: _, architect_plaques: _, block_authors, plot_succession,
        // Tier 3 field 64: founders, members, pending rows and keg lighters name players
        // and are dropped below; the turn state, machine records and crews name nobody.
        places,
        // Nothing below names a player. Raid-kill tallies and raid contribution
        // rows hold seat numbers, not identities, and are kept (B §1). Plans and
        // plaque chains are not rewritten (a Plan's hash covers its author): the
        // preflight has already refused any that name one. A bound personal
        // snapshot cannot be archived at all (`pack_world` refuses it).
        seed: _, player_x: _, player_y: _, player_z: _, player_health: _, hotbar_slot: _,
        inventory: _, campfires: _, furnaces: _, drying_racks: _, hives: _, chests: _,
        latent_prints: _, village_anchors: _, populated_villages: _, village_bells: _,
        village_treasuries: _, active_raids: _, raid_scheduler: _, raid_kills: _,
        brigand_hideouts: _, bounties: _, bounty_next_id: _, bounty_last_refresh_tick: _,
        face_overlays: _, face_blueprints: _, face_blueprint_blanks: _, workshop: _, carts: _,
        graves: _, waypoints: _, block_meta: _, power_devices: _, signs: _, item_frames: _,
        locked_slots: _, hostile_acts: _, rigs: _, exhibits: _, composters: _, satoshi: _,
        dispensers: _, rig_clips: _, local_personal: _, quest_world: _, worldgen_version: _,
        authority_clock: _, region_use: _, plan_builds: _, site_boards: _, weather_clear_until: _,
        player_offhands: _,
        // Tier 3 S6a field 65 (the keep): names no player once the preflight has passed; every kept body
        // is checked as at use and written again, and one that fails goes with its bindings (decision 2).
        plan_keep,
        // Tier 3 S11 field 66 names who drew each design here: dropped. Field 67 names nobody: kept, every
        // mark checked against its design hash and a bad one dropped (decisions 2 and 3).
        plan_makers, plan_marks,
        // Tier 3 S12a field 68 names a person (each line's destination): dropped (D14).
        gates,
        // Tier 3 S9-2 field 69: the Works stay, washed of every person (owner call 4).
        works,
        // Field 71, the Libraries' shelves: the drawings stay, and every key that names a maker goes (Spec W §3.7a).
        library_shelves,
        // Field 72 records only a plant's position, duration and progress.
        crop_clocks: _,
        // Tier 3 books field 70: washed with the books by `book_writers::wash_writers` (the caller's next step).
        sign_writers: _,
    } = save;

    // The per-block author table and each Plot owner's last-seen time hold keys
    // and times: they never leave the machine in a shared file.
    *block_authors = None;
    *plot_succession = None;
    crate::places_save::scrub_for_export(places);
    crate::plan_keep_save::rewrite_for_export(plan_keep);
    crate::works::library_shelf::save::scrub(library_shelves, plan_keep);
    crate::plan_tables::scrub_for_export(plan_makers, plan_marks);
    crate::gates::scrub(gates);
    crate::works::save::wash(works, crate::works::save::Boundary::Export);
}
