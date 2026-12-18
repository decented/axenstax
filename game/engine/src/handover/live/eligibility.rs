//! Eligibility: concrete refusals, before the source freezes and again at the
//! frozen capture, for state this build cannot carry faithfully. Nothing is
//! omitted, reset, settled or re-attributed to make a transfer pass; the
//! original world stays as it is and the reason names what blocked it.
use crate::save::{SavedTamedPetData, WorldSave};
use crate::server::GameServer;
use crate::tameable::OwnershipData;

/// A user-facing reason (UK English, npub-free).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal(pub &'static str);

/// The recipient's exact authenticated seat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seat {
    pub slot: usize,
    pub generation: u32,
    pub key: [u8; 32],
}

/// Split-screen seats share one sign-in: none of them but the first has a
/// proven identity, so their records cannot be attributed.
pub fn local_seats(count: usize) -> Result<(), Refusal> {
    if count != 1 {
        return Err(Refusal("Split-screen players can't be handed over yet. Play with one local player."));
    }
    Ok(())
}

/// Legacy entity-bound state and Vows remain outside the common carrier.
fn legacy_progress(slot: &crate::player_slot::PlayerSlot, tick: u64) -> Result<(), Refusal> {
    if !slot.gameplay_carry_complete()
        || crate::nostrich_vow::is_vow_active(slot.nostrich_vow.as_ref())
        || !slot.active_quests.is_empty()
        || !slot.kill_quest_baseline.is_empty()
        || slot.villager_decline_until.values().any(|until| *until > tick)
        || slot.last_villager_kill_rep_tick.is_some_and(|last| tick.saturating_sub(last) < 600)
    {
        return Err(Refusal(
            "Finish unsupported local quests or curses before handing this world over. Nothing was changed.",
        ));
    }
    Ok(())
}
pub(crate) fn local_progress(slot: &crate::player_slot::PlayerSlot, tick: u64) -> Result<(), Refusal> {
    legacy_progress(slot, tick)?;
    match &slot.personal_binding {
        Some(binding)
            if binding.validate().is_err()
                || crate::progression::GameplayRecord::from_slot(binding.context(), slot).is_err() =>
        {
            Err(Refusal("Your current common progress couldn't be retained without loss."))
        }
        None if common_quest_pending(&slot.quest_progress) => {
            Err(Refusal("Your active local progress has no proven common authority. Nothing was changed."))
        }
        _ => Ok(()),
    }
}
/// The caller separately proves the actual joined Inbox/current transport
/// namespace. A joined slot legitimately has no native proof binding.
pub(crate) fn joined_progress(slot: &crate::player_slot::PlayerSlot, tick: u64) -> Result<(), Refusal> {
    legacy_progress(slot, tick)
}

/// The signed-in identity now must be the one the host action captured.
pub fn source_identity(captured: [u8; 32], now: Option<[u8; 32]>) -> Result<(), Refusal> {
    match now {
        Some(k) if k == captured => Ok(()),
        Some(_) => Err(Refusal("You signed in as someone else since you started. Start the handover again.")),
        None => Err(Refusal("Sign in before handing this world over.")),
    }
}

/// Live seats and server-wide deliveries.
pub fn seats(server: &GameServer, recipient: Seat) -> Result<(), Refusal> {
    if server.departures.pending() {
        return Err(Refusal("Save this world with the players who left before handing it over."));
    }
    if server.gameplay_preparation.is_some() {
        return Err(Refusal("Resolve the current selected scope preparation before handing over."));
    }
    if !server.pending_item_grants.is_empty()
        || !server.pending_kill_events.is_empty()
        || !server.pending_bred_events.is_empty()
    {
        return Err(Refusal("Items or events are still on their way to players. Try again in a moment."));
    }
    for (i, sp) in server.players.iter().enumerate() {
        if !sp.server_simulated || !sp.is_in_world() {
            continue;
        }
        let Some(key) = sp.verified_pubkey else {
            continue; // guests persist nothing and carry no record
        };
        if server.failed_joiner_reads.contains(&key) {
            return Err(Refusal(
                "A player's saved record here couldn't be read. It is kept untouched; the world can't be handed over until it is repaired.",
            ));
        }
        if i != recipient.slot {
            return Err(Refusal(
                "Another signed-in player is here. Moving their saved record needs their agreement, which this version can't ask for yet.",
            ));
        }
    }
    let sp = server
        .players
        .get(recipient.slot)
        .filter(|sp| sp.server_simulated && sp.is_in_world())
        .ok_or(Refusal("That player is no longer in this world."))?;
    if sp.attach_gen != recipient.generation || sp.verified_pubkey != Some(recipient.key) {
        return Err(Refusal("That player reconnected. Choose them again."));
    }
    if !sp.progression_tracked || sp.personal_read_failed {
        return Err(Refusal("That player's current progress is incomplete and can't be moved without loss."));
    }
    if let Some(personal) = &sp.personal {
        let header =
            sp.action_frontier.as_ref().ok_or(Refusal("That player's action namespace is unavailable."))?.header(0, 0);
        if personal.record().is_err()
            || personal.binding.context().participant() != Some(recipient.key)
            || !sp.personal_delivery.current(personal, header, &sp.window_events)
        {
            return Err(Refusal("That player's current personal state is still settling."));
        }
    } else if sp.progression_credits != 0 {
        return Err(Refusal("That player's hunting progress has no common holder and can't be moved."));
    }
    if sp.combat.dead {
        return Err(Refusal("That player is dead. Wait until they respawn."));
    }
    if !sp.window_events.is_quiescent()
        || sp.pack_flight.is_some()
        || sp.action_queue.as_ref().is_some_and(|q| !q.is_empty())
        || sp.action_results.as_ref().is_some_and(|r| !r.is_quiescent())
    {
        return Err(Refusal("That player's inventory is still settling with yours. Try again in a moment."));
    }
    // OC: every connected joiner the checkpoint includes must provably owe
    // nothing (a `Complete` session history and an empty effective debt).
    // A session that began from an older or unreadable record, or whose
    // debt overflowed, is not proven, however its live window looks now.
    if !sp.obligations_proven_zero() {
        return Err(OWED);
    }
    Ok(())
}

/// The refusal for a participant whose correction debt isn't proven zero.
pub const OWED: Refusal = Refusal(
    "That player's inventory may still owe items from an earlier correction, which this version can't move. Nothing was changed.",
);

/// OC: the recipient's own record, which becomes host seat 0 in the handed-on
/// world, must prove it owes nothing: a trusted local seat has no debt to
/// carry, so a record with owed units (or an incomplete history) would erase
/// them. No record at all is proven (a fresh player owes nothing).
pub(crate) fn recipient_record(record: Option<&crate::joiner_save::JoinerSave>) -> Result<(), Refusal> {
    match record {
        Some(r) if !r.obligations_proven_zero() => Err(OWED),
        Some(r) if r.personal.as_ref().is_some_and(|personal| personal.record().is_err()) => {
            Err(Refusal("The current personal record could not be read without loss."))
        }
        _ => Ok(()),
    }
}

fn common_quest_pending(progress: &crate::progression::QuestProgress) -> bool {
    !progress.accepted.is_empty() || !progress.declines.is_empty() || progress.penalty_left != 0
}

/// Saved participant records on disk (`joiners/<npub>.dat`) other than the
/// source's and the recipient's own: each needs that player's agreement.
pub fn saved_records(saved: &[[u8; 32]], source: [u8; 32], recipient: [u8; 32]) -> Result<(), Refusal> {
    if saved.iter().any(|k| *k != source && *k != recipient) {
        return Err(Refusal(
            "Other players have saved records in this world. Moving them needs their agreement, which this version can't ask for yet.",
        ));
    }
    Ok(())
}

/// Most saved records a world may hold for a handover check (the manifest's
/// participant bound).
pub const SAVED_RECORDS_LIMIT: usize = 4096;

/// The participant records actually on disk in the world's own folder
/// (`joiners/<npub>.dat`). Read by the session itself at every boundary, so
/// a record written after the host action (a player who joined and left
/// during the consent window) refuses instead of being silently left out.
/// A half-written or unrecognised file refuses too: it is never guessed at, and
/// so do records still staged for a save (`joiner_stage`), which `joiners/` is
/// not yet true of.
pub fn saved_record_keys(world_dir: &std::path::Path) -> Result<Vec<[u8; 32]>, Refusal> {
    use nostr::FromBech32;
    let unreadable = Refusal("This world's saved player records couldn't be read. Nothing was changed.");
    match std::fs::symlink_metadata(world_dir.join(crate::joiner_stage::STAGED_JOINERS)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(unreadable),
        Ok(_) => return Err(Refusal("A saved player record here is unfinished or unrecognised. Nothing was changed.")),
    }
    let entries = match std::fs::read_dir(world_dir.join("joiners")) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => return Err(unreadable),
    };
    let mut keys = Vec::new();
    for entry in entries {
        let name = entry.map_err(|_| unreadable.clone())?.file_name();
        let key = name
            .to_str()
            .and_then(|n| n.strip_suffix(".dat"))
            .and_then(|n| nostr::PublicKey::from_bech32(n).ok())
            .ok_or(Refusal("A saved player record here is unfinished or unrecognised. Nothing was changed."))?;
        if keys.len() >= SAVED_RECORDS_LIMIT {
            return Err(Refusal("This world holds too many saved player records to hand over."));
        }
        keys.push(key.to_bytes());
    }
    Ok(keys)
}

fn local_owner_index(s: &str) -> Option<&str> {
    s.strip_prefix("local-player-")
}

fn map_pet_owner(o: &mut OwnershipData, source_npub: &str) -> Result<(), Refusal> {
    match local_owner_index(&o.owner_pubkey) {
        None => Ok(()),
        Some("0") => {
            o.owner_pubkey = source_npub.to_string();
            Ok(())
        }
        Some(_) => Err(Refusal("A pet belongs to a split-screen player, who has no proven identity to carry it.")),
    }
}

/// On the TRANSFER COPY only: proven source local seat 0 ownership becomes
/// the source's npub (already-npub owners stay); anything slot-numbered that
/// cannot be attributed refuses. Then the copy is stripped of positional
/// player rows (their state travels in the source's own records).
pub fn neutralise(save: &mut WorldSave, source_npub: &str) -> Result<(), Refusal> {
    macro_rules! owner {
        ($o:expr, $ty:path) => {{
            use $ty as O;
            match $o {
                O::LocalPlayer(0) => *$o = O::Npub(source_npub.to_string()),
                O::LocalPlayer(_) => {
                    return Err(Refusal(
                        "Something here belongs to a split-screen player, who has no proven identity to carry it.",
                    ));
                }
                O::Npub(_) => {}
            }
        }};
    }
    for v in &mut save.vendors {
        if let Some(o) = &mut v.data.owner {
            owner!(o, crate::vendor::VendorOwner);
        }
    }
    for t in &mut save.tip_jars {
        if let Some(o) = &mut t.data.owner {
            owner!(o, crate::tip_jar::TipJarOwner);
        }
    }
    for a in &mut save.auctions {
        if a.data.high_bidder.is_some() {
            return Err(Refusal(
                "An auction has a bid this version can't attribute to a person. Finish or cancel it first.",
            ));
        }
        owner!(&mut a.data.owner, crate::auction::AuctionOwner);
    }
    for p in &mut save.plots {
        owner!(&mut p.owner, crate::plot::PlotOwner);
    }
    for h in &mut save.market_hubs {
        owner!(&mut h.owner, crate::market_hub::HubOwner);
    }
    // Living world Tier 2 S2: the source's seat 0 authored blocks are its
    // npub's now; a split-screen seat's become anonymous (no proven identity).
    let emptied = save.block_authors.as_mut().is_some_and(|authors| {
        authors.neutralise(source_npub);
        *authors == crate::authorship::SavedAuthorship::default()
    });
    if emptied {
        // Every entry was a split-screen seat's: the canonical "no record".
        save.block_authors = None;
    }
    if !save.raid_kills.is_empty()
        || save.active_raids.iter().any(|r| !r.contribution_table.is_empty() || r.killing_blow.is_some())
    {
        return Err(Refusal("Raid records here are kept by seat, not by person, so they can't move yet."));
    }
    for m in &mut save.saved_mobs {
        match &mut m.data {
            SavedTamedPetData::Wolf(d) => map_pet_owner(&mut d.ownership, source_npub)?,
            SavedTamedPetData::Nostrich(d) => map_pet_owner(&mut d.ownership, source_npub)?,
            SavedTamedPetData::Companion { data, .. } | SavedTamedPetData::Companion2 { data, .. } => {
                map_pet_owner(&mut data.ownership, source_npub)?
            }
            SavedTamedPetData::Steed { data, .. } | SavedTamedPetData::Steed2 { data, .. } => {
                if data.kept_by.is_some() {
                    return Err(Refusal("A kept horse is held by seat number, which this version can't move yet."));
                }
            }
            SavedTamedPetData::Steed3 { data, keeper, .. } => {
                // Explicit legacy keeping is never silently claimed by npub.
                if data.kept_by.is_some() || matches!(keeper, crate::horse_ai::SteedKeeper::LegacyLocal(_)) {
                    return Err(Refusal("A kept horse is held by seat number, which this version can't move yet."));
                }
            }
            // Tier 3 S8b — a blimp names nobody: carried as is.
            SavedTamedPetData::Authored { .. } | SavedTamedPetData::Blimp { .. } => {}
        }
    }
    if save.players.iter().any(|p| !p.tamed_pets.is_empty()) {
        return Err(Refusal("This world has old-style pet records this version can't move yet."));
    }
    // Tier 3 §11.2: a Place's founder, members, pending rows and a keg's lighter name
    // players by seat key. The source's seat 0 becomes its npub, as its blocks'
    // authorship does above; another seat has no proven identity and refuses.
    if crate::places_save::neutralise(&mut save.places, source_npub).is_err() {
        return Err(Refusal(
            "Something here belongs to a split-screen player, who has no proven identity to carry it.",
        ));
    }
    // Tier 3 S11 field 66 (`plan_makers`, T7): credit, not ownership. A persona key stays as it is; a seat
    // is never mapped to the source's npub (it proves nobody): a seat's first capture becomes anonymous and
    // a seat's claim goes. Field 67 (`plan_marks`) names nobody.
    crate::plan_tables::neutralise(&mut save.plan_makers);
    // Tier 3 S12a field 68 (`gates`, D14): each line names the source host's contact. The transfer copy
    // carries none (the receiver's checkpoint refuses a copy that still does). O-5: a moved world drops its
    // lines.
    crate::gates::scrub(&mut save.gates);
    // Tier 3 S9-2 field 69 (the Works): an npub travels with the world; the home credit is this machine's and
    // becomes `Someone`; `home_as` and the working figures stay behind (the receiver refuses a copy that
    // still holds one).
    crate::works::save::neutralise(&mut save.works);
    // Tier 3 books (review finding 5): who wrote each book and each sign is a persona key; the transfer copy
    // names none, as an export names none (`book_writers::wash_writers`; the receiver refuses a copy that
    // still does). The game's own signs keep their mark.
    crate::world_export::book_writers::wash_writers(save);
    // Tier 3 S6a field 65 (`plan_keep`, the keep): Plan bodies by marker and plaque bindings by cell. It
    // names no seat, so there is nothing to map here; but a load keeps its blobs unread, so a body may name
    // an author: the pack washes it before anything is written (`checkpoint::pack_snapshot`, review
    // finding 6), and the packer refuses a keep that was not washed.
    // The host's own map pins and guide progress are its local UI state:
    // they stay in its own world, never on the copy the recipient hosts.
    save.waypoints.clear();
    save.satoshi = Default::default();
    save.local_personal = None;
    save.players.clear();
    // Field 63 is a column of the seat rows: each participant's off-hand
    // travels in its own seed (off-hand review B2), never here.
    save.player_offhands = None;
    save.inventory.clear();
    save.locked_slots.clear();
    save.player_x = 0.0;
    save.player_y = 0.0;
    save.player_z = 0.0;
    save.player_health = 20.0;
    save.hotbar_slot = 0;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auction::{AuctionData, AuctionOwner};
    use crate::save::{SavedAuction, SavedTipJar, SavedVendor};
    use crate::tip_jar::{TipJarData, TipJarOwner};
    use crate::vendor::{VendorData, VendorOwner};

    const SOURCE: &str = "npub1source";

    fn live_copy() -> WorldSave {
        let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(4.0, 70.0, 4.0), 1.0);
        crate::save::build_world_save(&crate::world::World::new(), &[slot], 42, &[], &[], None, None).unwrap()
    }
    fn vendor(owner: VendorOwner) -> SavedVendor {
        SavedVendor { x: 1, y: 2, z: 3, data: VendorData { owner: Some(owner), ..Default::default() } }
    }

    #[test]
    fn handover_neutralise_leaves_no_record_when_only_split_screen_seats_built() {
        use crate::authorship::{AuthorKey, Authorship};
        let mut s = live_copy();
        let mut a = Authorship::new();
        a.set((0, 0, 0), 1, Some(&AuthorKey::Local(1)));
        a.set((0, 0, 0), 2, Some(&AuthorKey::Local(2)));
        s.block_authors = a.to_saved();
        assert!(s.block_authors.is_some());
        neutralise(&mut s, SOURCE).unwrap();
        assert_eq!(s.block_authors, None, "the canonical 'no record', not an empty one");
    }

    #[test]
    fn handover_neutralise_maps_proven_seat0_keeps_npub_and_strips_rows() {
        let mut s = live_copy();
        assert_eq!(s.players.len(), 1, "the builder wrote the seat row");
        s.vendors.push(vendor(VendorOwner::LocalPlayer(0)));
        s.vendors.push(vendor(VendorOwner::Npub("npub1other".into())));
        s.tip_jars.push(SavedTipJar {
            x: 0,
            y: 0,
            z: 0,
            data: TipJarData { owner: Some(TipJarOwner::LocalPlayer(0)), ..Default::default() },
        });
        s.auctions.push(SavedAuction { x: 0, y: 0, z: 0, data: AuctionData::new(AuctionOwner::LocalPlayer(0)) });
        s.waypoints.push(crate::waypoint::Waypoint {
            id: 0,
            name: "Died here".into(),
            pos: [1, 2, 3],
            colour: crate::waypoint::DEATH_COLOUR,
            kind: crate::waypoint::WaypointKind::Death,
        });
        s.satoshi.has_gifted = true;
        neutralise(&mut s, SOURCE).unwrap();
        assert!(matches!(&s.vendors[0].data.owner, Some(VendorOwner::Npub(n)) if n == SOURCE));
        assert!(matches!(&s.vendors[1].data.owner, Some(VendorOwner::Npub(n)) if n == "npub1other"));
        assert!(matches!(&s.tip_jars[0].data.owner, Some(TipJarOwner::Npub(n)) if n == SOURCE));
        assert!(matches!(&s.auctions[0].data.owner, AuctionOwner::Npub(n) if n == SOURCE));
        assert!(s.players.is_empty() && s.inventory.is_empty() && s.locked_slots.is_empty());
        assert!(s.waypoints.is_empty() && s.satoshi == Default::default(), "the host's pins and guide stay home");
        assert_eq!((s.player_x, s.player_health, s.hotbar_slot), (0.0, 20.0, 0));
    }

    #[test]
    fn handover_neutralise_maps_block_authors_seat0_to_the_source_and_anonymises_other_seats() {
        use crate::authorship::{AuthorKey, Authorship};
        let mut s = live_copy();
        let mut a = Authorship::new();
        a.set((0, 4, 0), 1, Some(&AuthorKey::Local(0)));
        a.set((0, 4, 0), 2, Some(&AuthorKey::Local(1)));
        a.set((0, 4, 0), 3, Some(&AuthorKey::Npub("npub1friend".into())));
        s.block_authors = a.to_saved();
        neutralise(&mut s, SOURCE).unwrap();
        let saved = s.block_authors.as_ref().expect("still recorded");
        assert!(!saved.has_seat_keys(), "no seat number is left to land on the recipient's seat 0");
        let back = Authorship::from_saved(saved);
        assert_eq!(back.get((0, 4, 0), 1), Some(&AuthorKey::Npub(SOURCE.into())));
        assert_eq!(back.get((0, 4, 0), 2), None, "a split-screen seat's block is anonymous");
        assert_eq!(back.get((0, 4, 0), 3), Some(&AuthorKey::Npub("npub1friend".into())));
    }

    #[test]
    fn handover_neutralise_keeps_the_use_record_it_holds_no_identity() {
        let mut r = crate::use_record::UseRecord::default();
        r.note_present_at(3, 40, 40);
        r.note_slept_at(1, 40, 40);
        let mut s = live_copy();
        s.region_use = r.to_saved();
        let before = s.region_use.clone();
        assert!(before.is_some());
        neutralise(&mut s, SOURCE).unwrap();
        assert_eq!(s.region_use, before, "days and nights per region carry over untouched");
    }

    #[test]
    fn handover_neutralise_keeps_the_plan_build_counts_they_hold_no_identity() {
        let mut t = crate::plan_builds::PlanBuilds::default();
        t.note_completed([5; 32], &[[1; 32]]);
        let mut s = live_copy();
        s.plan_builds = t.to_saved();
        let before = s.plan_builds.clone();
        assert!(before.is_some());
        neutralise(&mut s, SOURCE).unwrap();
        assert_eq!(s.plan_builds, before, "builds per design carry over untouched");
    }

    #[test]
    fn handover_neutralise_keeps_when_each_plot_owner_was_last_seen() {
        let mut t = crate::succession::Succession::default();
        t.note_present(
            &[crate::plot::PlotData::from_marker(crate::plot::PlotOwner::Npub("npub1owner".into()), 0, 64, 0)],
            &["npub1owner".to_string()],
            1_800_000_000,
        );
        let mut s = live_copy();
        s.plot_succession = t.to_saved();
        let before = s.plot_succession.clone();
        assert!(before.is_some());
        neutralise(&mut s, SOURCE).unwrap();
        assert_eq!(s.plot_succession, before, "the table travels with the world, unchanged");
    }

    #[test]
    fn handover_neutralise_keeps_the_site_boards_they_hold_no_identity() {
        let mut boards = std::collections::BTreeMap::new();
        let mut b = crate::site_board::SiteBoard::default();
        crate::site_board::apply(&mut b, crate::site_board::Op::add(crate::site_board::Job::DigWell)).unwrap();
        boards.insert((3, 64, 3), b);
        let mut s = live_copy();
        s.site_boards = crate::site_board::to_saved(&boards);
        let before = s.site_boards.clone();
        assert!(before.is_some());
        neutralise(&mut s, SOURCE).unwrap();
        assert_eq!(s.site_boards, before, "a crew's job lists travel with the world, unchanged");
    }

    /// Tier 3 §11.2: a Place's founder, member, pending and lighter keys are the source's seat keys,
    /// and a transfer copy carries them as the source's npub, as block authorship does. The turn
    /// itself and the machine records travel unchanged. A key of another seat has no proven
    /// identity: the copy is refused.
    #[test]
    fn handover_neutralise_maps_place_seat_keys_to_the_source_npub_and_refuses_another_seat() {
        use crate::authorship::AuthorKey;
        use crate::places::state::{Machine, Member, Pending, Place, PlaceKey, PlaceKind};
        let me = AuthorKey::Npub(SOURCE.to_string());
        let other = AuthorKey::Npub("npub1other".to_string());
        let member = |day| Member { joined_seq: 0, joined_lived_day: day, last_name: String::new() };
        let pending = |earned| Pending { earned, welcomed: false, gave_day: 0, gave_net: 0, last_deed_lived_day: 0, last_name: String::new(), seen: Default::default() };
        let world_with = |founder: AuthorKey| {
            let mut w = crate::world::World::new();
            w.pace = 2;
            let mut place = Place::new(PlaceKey::new(0, 0), PlaceKind::Hearth, 1);
            place.founder = Some(founder);
            place.members.insert(AuthorKey::Local(0), member(3));
            place.members.insert(me.clone(), member(1));
            place.members.insert(other.clone(), member(2));
            place.pending.insert(AuthorKey::Local(0), pending(1));
            place.pending.insert(other.clone(), pending(2));
            w.places.places.insert(PlaceKey::new(0, 0), place);
            w.places.lighters.insert((2, 64, 2), AuthorKey::Local(0));
            w.places.machines.insert((3, 64, 3), Machine { kind: 0, last_output_tick: None, timer: 1, grove: 0 });
            w.places.crews.insert((4, 64, 4));
            w
        };
        let save_of = |w: &crate::world::World| {
            let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(4.0, 70.0, 4.0), 1.0);
            crate::save::build_world_save(w, &[slot], 42, &[], &[], None, None).unwrap()
        };

        let mut s = save_of(&world_with(AuthorKey::Local(0)));
        neutralise(&mut s, SOURCE).unwrap();
        let places = s.places.expect("the turn travels");
        assert_eq!(places.pace, 2);
        let place = &places.places[0];
        assert_eq!(place.founder, Some(me.clone()), "the founder is the source's npub");
        let members: Vec<_> = place.members.iter().map(|m| (m.key.clone(), m.joined_lived_day)).collect();
        assert_eq!(members, vec![(other.clone(), 2), (me.clone(), 1)], "seat 0 and the npub it became are one member, the earlier row kept, in key order");
        let pending: Vec<_> = place.pending.iter().map(|q| (q.key.clone(), q.earned)).collect();
        assert_eq!(pending, vec![(other.clone(), 2), (me.clone(), 1)]);
        assert_eq!(places.lighters.iter().map(|l| (l.cell, l.key.clone())).collect::<Vec<_>>(), vec![((2, 64, 2), me.clone())], "the lighter's seat key");
        assert_eq!((places.machines.len(), places.crews.len()), (1, 1), "the machines and crews travel unchanged");
        assert!(!crate::places_save::names_a_seat(&Some(places.clone())), "no seat number is left for the recipient's import to refuse");

        // Another seat's key refuses the copy, wherever it sits.
        for case in 0..4 {
            let mut s = save_of(&world_with(me.clone()));
            let saved = s.places.as_mut().unwrap();
            let split = AuthorKey::Local(1);
            match case {
                0 => saved.places[0].founder = Some(split),
                1 => saved.places[0].members[0].key = split,
                2 => saved.places[0].pending[0].key = split,
                _ => saved.lighters.push(crate::places::saved::SavedLighter { cell: (9, 64, 9), key: split }),
            }
            let refusal = neutralise(&mut s, SOURCE).expect_err("a split-screen seat has no proven identity");
            assert!(refusal.0.contains("split-screen"), "case {case}: {}", refusal.0);
        }
    }

    /// Tier 3 S2 §11.2: every row S2 fills carries over a handover as the source's npub with its
    /// fields intact: members (name and `joined_lived_day`), pending rows (earned kinds, Welcome, gave
    /// day and net, last deed day, name) and the keg lighters. Where seat 0 and the source's own npub
    /// both hold a row, `places_save::neutralise` keeps ONE row per key: for members the earlier
    /// joiner's (lower `joined_lived_day`), for pending rows the first in key order, which is the seat's
    /// (a `Local` key sorts before an `Npub`), so the npub's own pending row is the one dropped, never
    /// merged (its deeds are not added in). A row for another npub is untouched.
    #[test]
    fn handover_neutralise_carries_the_standing_rows_and_keeps_one_row_when_two_keys_become_one() {
        use crate::authorship::AuthorKey;
        use crate::places::state::{Member, Pending, Place, PlaceKey, PlaceKind};
        let me = AuthorKey::Npub(SOURCE.to_string());
        let other = AuthorKey::Npub("npub1other".to_string());
        let member = |day, name: &str| Member { joined_seq: 1, joined_lived_day: day, last_name: name.into() };
        let pending = |earned, welcomed, gave_day, gave_net, last, name: &str| Pending {
            earned,
            welcomed,
            gave_day,
            gave_net,
            last_deed_lived_day: last,
            last_name: name.into(),
            seen: Default::default(),
        };
        let mut w = crate::world::World::new();
        w.pace = 2;
        let mut place = Place::new(PlaceKey::new(0, 0), PlaceKind::Hearth, 1);
        place.members.insert(AuthorKey::Local(0), member(3, "Seat Goose"));
        place.members.insert(me.clone(), member(1, "Own Gosling"));
        place.members.insert(other.clone(), member(2, "Heron"));
        // The seat only (so it simply becomes the npub), the other npub, and a seat + npub pair.
        place.pending.insert(AuthorKey::Local(0), pending(0b01, true, 9, -4, 8, "Wren"));
        place.pending.insert(other.clone(), pending(0b10, false, 5, 6, 7, "Stoat"));
        w.places.places.insert(PlaceKey::new(0, 0), place);
        let mut solo = Place::new(PlaceKey::new(40, 40), PlaceKind::Hearth, 2);
        solo.pending.insert(AuthorKey::Local(0), pending(0b11, true, 2, 3, 4, "Otter"));
        solo.pending.insert(me.clone(), pending(0b10, false, 8, 1, 6, "Own Otter"));
        w.places.places.insert(PlaceKey::new(40, 40), solo);
        w.places.lighters.insert((2, 64, 2), AuthorKey::Local(0));
        w.places.lighters.insert((3, 64, 3), other.clone());
        w.places.lighters.insert((4, 64, 4), me.clone());
        let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(4.0, 70.0, 4.0), 1.0);
        let mut s = crate::save::build_world_save(&w, &[slot], 42, &[], &[], None, None).unwrap();
        neutralise(&mut s, SOURCE).unwrap();
        let places = s.places.expect("the turn travels");
        assert!(!crate::places_save::names_a_seat(&Some(places.clone())), "no seat key is left");

        let a = &places.places[0];
        let members: Vec<_> = a.members.iter().map(|m| (m.key.clone(), m.joined_lived_day, m.last_name.clone())).collect();
        assert_eq!(
            members,
            vec![(other.clone(), 2, "Heron".to_string()), (me.clone(), 1, "Own Gosling".to_string())],
            "seat 0 and the npub it became are one member: the earlier joiner's row, name and day kept"
        );
        let wren: Vec<_> = a.pending.iter().map(|q| (q.key.clone(), q.earned, q.welcomed, q.gave_day, q.gave_net, q.last_deed_lived_day, q.last_name.clone())).collect();
        assert_eq!(
            wren,
            vec![
                (other.clone(), 0b10, false, 5, 6, 7, "Stoat".to_string()),
                (me.clone(), 0b01, true, 9, -4, 8, "Wren".to_string()),
            ],
            "the seat's pending row becomes the npub's with every field carried; another npub's row is untouched"
        );
        let b = &places.places[1];
        let both: Vec<_> = b.pending.iter().map(|q| (q.key.clone(), q.earned, q.welcomed, q.gave_day, q.gave_net, q.last_deed_lived_day, q.last_name.clone())).collect();
        assert_eq!(
            both,
            vec![(me.clone(), 0b11, true, 2, 3, 4, "Otter".to_string())],
            "seat 0's pending row and the npub's own are one key now: ONE row, the first in key order (the seat's), the npub's own dropped, not merged"
        );
        let lighters: Vec<_> = places.lighters.iter().map(|l| (l.cell, l.key.clone())).collect();
        assert_eq!(lighters, vec![((2, 64, 2), me.clone()), ((3, 64, 3), other), ((4, 64, 4), me)], "every lighter's key, the seat's now the npub");
    }

    #[test]
    fn handover_neutralise_refuses_unattributable_slot_state() {
        let cases: [fn(&mut WorldSave); 4] = [
            |s| s.vendors.push(vendor(VendorOwner::LocalPlayer(1))),
            |s| {
                let mut a = AuctionData::new(AuctionOwner::Npub("npub1x".into()));
                a.high_bidder = Some(0);
                s.auctions.push(SavedAuction { x: 0, y: 0, z: 0, data: a });
            },
            |s| s.raid_kills.push(((0, 0), 0, 0)),
            |s| {
                let pet = crate::save::SavedTamedPet {
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                    data: SavedTamedPetData::Authored { kind: crate::mob::MobType::Cow },
                };
                s.players[0].tamed_pets.push(pet);
            },
        ];
        for (i, case) in cases.iter().enumerate() {
            let mut s = live_copy();
            case(&mut s);
            assert!(neutralise(&mut s, SOURCE).is_err(), "case {i} must refuse");
            assert_eq!(s.players.len(), 1, "case {i}: a refusal leaves the rows to the original");
        }
    }

    #[test]
    fn handover_save_builder_refuses_no_seats_without_panicking() {
        assert!(crate::save::build_world_save(&crate::world::World::new(), &[], 42, &[], &[], None, None).is_none());
    }

    #[test]
    fn handover_identity_seat_count_and_saved_record_rules() {
        assert!(local_seats(1).is_ok());
        assert!(local_seats(2).is_err());
        assert!(source_identity([1; 32], Some([1; 32])).is_ok());
        assert!(source_identity([1; 32], Some([2; 32])).is_err());
        assert!(source_identity([1; 32], None).is_err());
        assert!(saved_records(&[[1; 32], [2; 32]], [1; 32], [2; 32]).is_ok());
        assert!(saved_records(&[[3; 32]], [1; 32], [2; 32]).is_err());
    }

    /// Review finding 5 — a live handover's copy names no writer, and the receiver's check (the one the
    /// packer runs too) refuses a copy that still does.
    #[test]
    fn a_handover_copy_names_no_writer() {
        let mut s = live_copy();
        let mut book = crate::book::BookData::blank();
        book.write_page(0, "a note", Some(&[6; 32])).unwrap();
        let mut chest = crate::chest::ChestData::new();
        chest.slots[0] = Some(crate::item::ItemStack { item: crate::item::Item::Book(Box::new(book)), count: 1 });
        s.chests = vec![crate::save::SavedChest { x: 0, y: 64, z: 0, data: chest }];
        s.sign_writers = vec![crate::save::SavedSignWriter { x: 1, y: 64, z: 1, writer: crate::writing::Writer::Persona([6; 32]) }];
        let mut before = crate::save::minimal_world_save_for_tests(1);
        before.sign_writers = s.sign_writers.clone();
        assert!(
            crate::handover::checkpoint::validate_neutral_for_tests(&before).is_err(),
            "the receiver refuses a copy that names a writer"
        );
        neutralise(&mut s, SOURCE).unwrap();
        assert!(s.sign_writers.is_empty());
        let Some(crate::item::ItemStack { item: crate::item::Item::Book(b), .. }) = &s.chests[0].data.slots[0] else {
            panic!("the book travels")
        };
        assert_eq!((b.writer, b.page(0)), (None, "a note"), "the words travel, the writer does not");
        assert!(!crate::world_export::book_writers::names_a_writer(&s));
    }
}
