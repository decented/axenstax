//! The export funnel's tests (Spec "Between Worlds and Safeguarding" §1 items 2
//! and 5). Every assertion reads DECODED records: `world_meta.json` through
//! serde, `world.dat` through the save decoder, and the chunk and exhibit
//! members' bytes. The compressed archive is never searched.

use super::*;
use crate::block;
use crate::chest::{ChestData, ChestTier};
use crate::grave::GraveData;
use crate::horse_ai::HorseData;
use crate::item::{Item, ItemStack};
use crate::plan::{
    ArchitectPlaqueData, ConstructionAnchorData, DerivationLink, PlanData, PlanLicense,
};
use crate::save::{
    PlayerSaveData, PublishRecord, SavedArchitectPlaque, SavedAuction, SavedChest,
    SavedConstructionAnchor, SavedFaceBlueprint, SavedGrave, SavedItemFrame, SavedLatentPrint,
    SavedPowerDevice, SavedSign, SavedSlot, SavedTipJar, SavedVendor, SavedComposter,
    SavedDispenser, SavedFurnace, SavedCart,
};
use crate::saved_item_slot::SavedItemSlot;
use crate::world::World;
use crate::world_archive::{
    pack_world, pack_world_for_export, strip_secret_from_archive, unpack_world, ExhibitImage,
};
use std::collections::BTreeMap;
use std::io::Read;

// ---------------------------------------------------------------------------
// The fixed test key, in the forms a record can hold
// ---------------------------------------------------------------------------

const KEY: [u8; 32] = [0x42; 32];

pub(crate) fn key_hex() -> String {
    hex::encode(KEY)
}

/// A well-formed 63-character `npub1...` (a Steed3 keeper that is not one is
/// refused on restore).
pub(crate) fn key_npub() -> String {
    let npub = crate::hosted_server::pubkey_to_npub(&KEY);
    assert!(npub.starts_with("npub1") && npub.len() == 63 && npub.is_ascii(), "{npub}");
    npub
}

// ---------------------------------------------------------------------------
// The fixture: one of every row of B §1's table, field 64 included
// ---------------------------------------------------------------------------

/// A Plan as production writes one: an empty author, an empty author on every
/// chain link.
fn plan() -> PlanData {
    PlanData::debug_3x3_stone()
}

fn plan_stack() -> Option<ItemStack> {
    Some(ItemStack { item: Item::Plan(Box::new(plan())), count: 1 })
}

fn signed_plan() -> PlanData {
    PlanData { author_npub: key_npub(), ..plan() }
}

fn signed_stack() -> Option<ItemStack> {
    Some(ItemStack { item: Item::Plan(Box::new(signed_plan())), count: 1 })
}

fn plan_in(stack: &mut Option<ItemStack>) -> &mut PlanData {
    match stack {
        Some(ItemStack { item: Item::Plan(p), .. }) => p,
        other => panic!("expected a Plan, got {other:?}"),
    }
}

fn chest_with(slots: &[(usize, Option<ItemStack>)]) -> ChestData {
    let mut chest = ChestData { slots: vec![None; crate::chest::CHEST_SLOTS], tier: ChestTier::Wood };
    for (i, s) in slots {
        chest.slots[*i] = s.clone();
    }
    chest
}

fn pet(data: crate::save::SavedTamedPetData) -> crate::save::SavedTamedPet {
    crate::save::SavedTamedPet { x: 1.0, y: 80.0, z: 1.0, data }
}

/// Every kind of pet and steed, each naming the test key.
fn pets() -> Vec<crate::save::SavedTamedPet> {
    use crate::save::SavedTamedPetData as D;
    let owned = || crate::tameable::OwnershipData { owner_pubkey: key_hex(), ..Default::default() };
    let mut wolf = crate::wolf::WolfData::untamed();
    wolf.ownership = owned();
    let mut nostrich = crate::nostrich::NostrichData::untamed();
    nostrich.ownership = owned();
    let mut companion = crate::companion::CompanionData::untamed();
    companion.ownership = owned();
    let mut steed = HorseData::new();
    steed.kept_by = Some(2);
    let mut steed2 = HorseData::new();
    steed2.kept_by = Some(1);
    let pack: Box<crate::steed_save::SavedPack> =
        Box::new(std::array::from_fn(|_| SavedItemSlot::Saved(SavedSlot::Empty)));
    vec![
        pet(D::Wolf(wolf)),
        pet(D::Nostrich(nostrich)),
        pet(D::Companion { kind: crate::mob::MobType::Cat, data: companion.clone() }),
        pet(D::Companion2 {
            kind: crate::mob::MobType::Cat,
            data: companion,
            state: crate::companion::CompanionState::Follow,
        }),
        pet(D::Steed { kind: crate::mob::MobType::Horse, data: steed }),
        pet(D::Steed2 { kind: crate::mob::MobType::Donkey, data: steed2, pack: Some(chest_with(&[])) }),
        pet(D::Steed3 {
            kind: crate::mob::MobType::Mule,
            data: HorseData::new(),
            keeper: crate::horse_ai::SteedKeeper::Npub(key_npub()),
            pack: Some(pack),
        }),
    ]
}

fn credit() -> Option<crate::builder::BuilderCredit> {
    Some(crate::builder::BuilderCredit {
        villager_name: "Tom".into(),
        village_name: Some("Oakham".into()),
        commissioner_npub: key_npub(),
    })
}

fn empty_link() -> DerivationLink {
    DerivationLink {
        author_npub: String::new(),
        plan_name: "Hut".into(),
        license: PlanLicense::Ccbysa,
        captured_at: 0,
        plan_hash: [0; 32],
    }
}

pub(crate) struct Fixture {
    pub meta: WorldMeta,
    pub save: WorldSave,
    pub world: World,
    pub images: Vec<ExhibitImage>,
}

/// The exhibit image's bytes: they hold no key and must travel untouched.
pub(crate) const IMAGE_BYTES: &[u8] = b"\x89PNG not a real picture, but the artist's own";

pub(crate) fn fixture() -> Fixture {
    use crate::auction::{AuctionData, AuctionOwner};
    use crate::market_hub::{HubOwner, MarketHubData};
    use crate::plot::{PlotData, PlotOwner};
    use crate::tip_jar::{TipJarData, TipJarOwner};
    use crate::vendor::{VendorData, VendorOwner};

    let npub = key_npub();
    let mut save = crate::world_archive::tests::minimal_world_save(7);
    let mut meta = WorldMeta::new("export-fixture");
    meta.pop_secret = Some([9u8; 32]);
    meta.owner_pubkey = Some(key_hex());
    meta.published_to = Some(PublishRecord {
        server_npub: npub.clone(),
        server_addr: "wss://example.invalid".into(),
        world_id: "w1".into(),
        last_published_hash: "ab".repeat(32),
        last_published_version: 3,
        last_published_unix: 1_800_000_000,
    });
    meta.world_override = Some(key_hex().into_bytes());

    // Plot, Vendor, Tip Jar, Auction, Market Hub.
    save.plots = vec![
        PlotData::from_marker(PlotOwner::Npub(npub.clone()), 10, 80, 10),
        PlotData::from_marker(PlotOwner::LocalPlayer(3), 200, 80, 200),
    ];
    save.vendors = vec![SavedVendor {
        x: 20, y: 80, z: 20,
        data: VendorData {
            owner: Some(VendorOwner::Npub(npub.clone())),
            slot: plan_stack(),
            barter_request: None,
            ..Default::default()
        },
    }];
    save.tip_jars = vec![SavedTipJar {
        x: 21, y: 80, z: 20,
        data: TipJarData { owner: Some(TipJarOwner::Npub(npub.clone())), ..Default::default() },
    }];
    let mut auction = AuctionData::new(AuctionOwner::Npub(npub.clone()));
    auction.lot = plan_stack();
    auction.started = true;
    auction.deadline_tick = 5_000;
    auction.high_bidder = Some(1);
    auction.high_bid = 50;
    auction.held_sats = 50;
    save.auctions = vec![SavedAuction { x: 22, y: 80, z: 20, data: auction }];
    save.market_hubs = vec![MarketHubData::from_bell(HubOwner::Npub(npub.clone()), 30, 80, 30)];

    // Pets and kept steeds, on the world and in a player row.
    save.saved_mobs = pets();
    save.players = vec![PlayerSaveData {
        x: 0.0, y: 80.0, z: 0.0, yaw: 0.0, pitch: 0.0, health: 20.0, hotbar_slot: 0,
        inventory: vec![SavedSlot::Plan { data: plan() }],
        spawn_pos: None,
        hunger: 20,
        reputation: Vec::new(),
        tamed_pets: pets(),
        armour_slots: [None, None, None, None],
        kill_counter: Vec::new(),
        bounties_claimed: Vec::new(),
    }];

    // Construction anchor and Architect Plaque credits; their Plans are empty-authored.
    save.construction_anchors = vec![SavedConstructionAnchor {
        x: 40, y: 80, z: 40,
        data: ConstructionAnchorData {
            plan: plan(),
            rotations: 0,
            anchor: (40, 80, 40),
            placed_index: 0,
            locked_materials: vec![ItemStack::new_block(block::STONE, 4)],
            is_creative_build: false,
            pace_divider: 2,
            pace_counter: 0,
            builder_credit: credit(),
        },
    }];
    save.architect_plaques = vec![SavedArchitectPlaque {
        x: 41, y: 80, z: 40,
        chain: ArchitectPlaqueData {
            mark: None,
            chain: vec![empty_link()],
            authored_in: "survival".into(),
            builder_credit: credit(),
        },
    }];

    // Plan holders with an EMPTY author, as production writes them.
    save.chests = vec![SavedChest { x: 50, y: 80, z: 50, data: chest_with(&[(0, plan_stack())]) }];
    save.face_blueprints =
        vec![SavedFaceBlueprint { x: 51, y: 80, z: 50, face: 0, plan: plan() }];
    save.latent_prints = vec![SavedLatentPrint {
        x: 52, y: 80, z: 50,
        data: crate::latent_print::LatentPrintData { plan_data: plan() },
    }];
    // A grave of today (37 slots, the off-hand at index 36) and an old one (36).
    let mut slots37 = vec![None; crate::grave::GRAVE_SLOTS];
    slots37[crate::grave::GRAVE_OFFHAND_SLOT] = plan_stack();
    let mut slots36 = vec![None; crate::grave::GRAVE_BAG_SLOTS];
    slots36[35] = plan_stack();
    save.graves = vec![
        SavedGrave { x: 53, y: 80, z: 50, data: GraveData { slots: slots37, created_tick: 1 } },
        SavedGrave { x: 54, y: 80, z: 50, data: GraveData { slots: slots36, created_tick: 1 } },
    ];

    // Empty containers a later test fills one at a time.
    save.item_frames = vec![SavedItemFrame { x: 55, y: 80, z: 50, data: Default::default() }];
    save.furnaces = vec![SavedFurnace { x: 56, y: 80, z: 50, data: Default::default() }];
    save.composters = vec![SavedComposter { x: 57, y: 80, z: 50, data: Default::default() }];
    save.dispensers = vec![SavedDispenser { x: 58, y: 80, z: 50, data: Default::default() }];
    save.carts = vec![SavedCart { data: Default::default() }];
    save.power_devices = vec![SavedPowerDevice {
        x: 59, y: 80, z: 50,
        data: crate::power::PowerDeviceData::new(
            crate::power::PowerDeviceKind::SteamGenerator,
            crate::meta::Facing::North,
        ),
    }];

    // Rows an export keeps, or drops by its own rule.
    save.raid_kills = vec![((0, 0), 0, 3)];
    save.signs = vec![SavedSign {
        x: 60, y: 80, z: 50,
        data: crate::sign::SignData { text: "Keep out, said the goose".into(), writer: None },
    }];
    let mut authors = crate::authorship::Authorship::new();
    authors.set((0, 0, 0), 1, Some(&crate::authorship::AuthorKey::Npub(npub.clone())));
    save.block_authors = authors.to_saved();
    save.plot_succession = Some(crate::succession::SavedSuccession {
        last_seen: vec![(npub.clone(), 1_800_000_000)],
        passed_on: Vec::new(),
        last_running: 1_800_000_100,
    });

    // Tier 3 field 64: a turn at Steady, one Hearth with a founder, a member and a pending row,
    // a keg's lighter, a machine record and a crew.
    save.places = Some(places_with_names(&npub));

    // A chunk member, and an exhibit with its image.
    let mut world = World::new();
    world.set_block(3, 80, 3, block::SANDSTONE);
    save.exhibits = vec![crate::exhibit::Exhibit {
        x: 70, y: 80, z: 70,
        presentation: crate::exhibit::Presentation::Wall,
        image_ref: "art.png".into(),
        width: 2.0, height: 2.0, yaw: 0.0,
        label: "A goose, by the artist".into(),
        link: None, sku: None, price: None,
    }];
    let images = vec![ExhibitImage { image_ref: "art.png".into(), bytes: IMAGE_BYTES.to_vec() }];
    Fixture { meta, save, world, images }
}

/// Field 64 as an owner's world holds it: everything in it that names a player names `npub`.
pub(crate) fn places_with_names(npub: &str) -> crate::places::saved::SavedPlaces {
    use crate::authorship::AuthorKey;
    use crate::places::state::{Machine, Member, Pending, Place, PlaceKey, PlaceKind, Places};
    let who = AuthorKey::Npub(npub.to_string());
    let mut place = Place::new(PlaceKey::new(2, 3), PlaceKind::Hearth, 4);
    place.founder = Some(who.clone());
    place.hearth = Some((40, 64, 56));
    place.life = 640;
    place.members.insert(who.clone(), Member { joined_seq: 0, joined_lived_day: 2, last_name: "Goose".into() });
    place.next_seq = 1;
    place.pending.insert(
        AuthorKey::Local(0),
        Pending { earned: 1, welcomed: false, gave_day: 3, gave_net: 4, last_deed_lived_day: 3, last_name: "Gander".into(), seen: Default::default() },
    );
    let mut places = Places { lived_ticks: 4_321, next_incarnation: 5, ..Places::default() };
    places.scan_after = Some(PlaceKey::new(2, 3));
    places.places.insert(PlaceKey::new(2, 3), place);
    places.machines.insert((9, 64, 9), Machine { kind: 1, last_output_tick: Some(77), timer: 3, grove: 0 });
    places.crews.insert((11, 64, 11));
    places.lighters.insert((12, 64, 12), who);
    places.to_saved(2)
}

// ---------------------------------------------------------------------------
// Reading an archive back: every member, decompressed
// ---------------------------------------------------------------------------

fn members(archive: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let tar = crate::save::read_bounded(
        flate2::read::GzDecoder::new(archive),
        crate::save::MAX_IMPORT_DECOMPRESSED_BYTES,
    )
    .expect("gunzip");
    let mut out = BTreeMap::new();
    for entry in tar::Archive::new(&tar[..]).entries().expect("tar") {
        let mut entry = entry.expect("entry");
        let name = entry.path().expect("path").to_string_lossy().to_string();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).expect("read");
        out.insert(name, bytes);
    }
    out
}

struct Decoded {
    meta: WorldMeta,
    save: WorldSave,
    members: BTreeMap<String, Vec<u8>>,
}

fn decode(archive: &[u8]) -> Decoded {
    let members = members(archive);
    let meta: WorldMeta = serde_json::from_slice(&members["world_meta.json"]).expect("meta via serde");
    let save = crate::save::read_world_save(&members["world.dat"]).expect("world.dat via the decoder");
    Decoded { meta, save, members }
}

fn contains(haystack: &[u8], needle: &str) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle.as_bytes())
}

// ---------------------------------------------------------------------------
// an_exported_world_names_nobody
// ---------------------------------------------------------------------------

/// The pets and steeds' marker check, shared by the world list and a player row.
fn assert_pets_name_the_key(pets: &[crate::save::SavedTamedPet], where_: &str) {
    use crate::save::SavedTamedPetData as D;
    let (hex, npub) = (key_hex(), key_npub());
    for p in pets {
        match &p.data {
            D::Wolf(d) => assert_eq!(d.ownership.owner_pubkey, hex, "{where_}: wolf owner"),
            D::Nostrich(d) => assert_eq!(d.ownership.owner_pubkey, hex, "{where_}: nostrich owner"),
            D::Companion { data, .. } | D::Companion2 { data, .. } => {
                assert_eq!(data.ownership.owner_pubkey, hex, "{where_}: companion owner")
            }
            D::Steed { data, .. } => assert_eq!(data.kept_by, Some(2), "{where_}: steed kept_by"),
            D::Steed2 { data, .. } => assert_eq!(data.kept_by, Some(1), "{where_}: steed2 kept_by"),
            D::Steed3 { keeper, .. } => assert_eq!(
                keeper,
                &crate::horse_ai::SteedKeeper::Npub(npub.clone()),
                "{where_}: steed3 keeper"
            ),
            D::Authored { .. } | D::Blimp { .. } => {}
        }
    }
}

fn assert_pets_are_seat_zero(pets: &[crate::save::SavedTamedPet], where_: &str) {
    use crate::save::SavedTamedPetData as D;
    let seat0 = crate::tameable::local_owner_key(0);
    for p in pets {
        match &p.data {
            D::Wolf(d) => assert_eq!(d.ownership.owner_pubkey, seat0, "{where_}: wolf owner"),
            D::Nostrich(d) => assert_eq!(d.ownership.owner_pubkey, seat0, "{where_}: nostrich owner"),
            D::Companion { data, .. } | D::Companion2 { data, .. } => {
                assert_eq!(data.ownership.owner_pubkey, seat0, "{where_}: companion owner")
            }
            D::Steed { data, .. } | D::Steed2 { data, .. } => {
                assert_eq!(data.kept_by, Some(0), "{where_}: steed kept_by")
            }
            D::Steed3 { data, keeper, .. } => {
                assert_eq!(data.kept_by, None, "{where_}: steed3 kept_by was never set, and stays unset");
                assert_eq!(keeper, &crate::horse_ai::SteedKeeper::LegacyLocal(0), "{where_}: steed3 keeper");
            }
            D::Authored { .. } | D::Blimp { .. } => {}
        }
    }
}

#[test]
fn an_exported_world_names_nobody() {
    use crate::auction::AuctionOwner;
    use crate::market_hub::HubOwner;
    use crate::plot::PlotOwner;
    use crate::tip_jar::TipJarOwner;
    use crate::vendor::VendorOwner;
    let (hex, npub) = (key_hex(), key_npub());
    let f = fixture();
    let own_blob = pack_world(&f.meta, &f.save, &f.world, &f.images).expect("pack_world");

    // ── First: plain `pack_world` shows every marker, one assertion per row. ──
    let kept = decode(&own_blob);
    assert_eq!(kept.meta.owner_pubkey.as_deref(), Some(hex.as_str()), "row owner_pubkey");
    assert!(kept.meta.published_to.is_some(), "row published_to");
    assert_eq!(kept.meta.published_to.as_ref().unwrap().server_npub, npub, "row published_to names the key");
    assert!(kept.meta.pop_secret.is_some(), "row pop_secret");
    assert!(kept.meta.world_override.is_some(), "row world_override");
    assert_eq!(kept.save.plots[0].owner, PlotOwner::Npub(npub.clone()), "row Plot");
    assert_eq!(kept.save.vendors[0].data.owner, Some(VendorOwner::Npub(npub.clone())), "row Vendor");
    assert_eq!(kept.save.tip_jars[0].data.owner, Some(TipJarOwner::Npub(npub.clone())), "row Tip Jar");
    let auction = &kept.save.auctions[0].data;
    assert_eq!(auction.owner, AuctionOwner::Npub(npub.clone()), "row Auction owner");
    assert_eq!((auction.high_bidder, auction.high_bid, auction.held_sats), (Some(1), 50, 50), "row Auction bid");
    assert_eq!(kept.save.market_hubs[0].owner, HubOwner::Npub(npub.clone()), "row Market Hub");
    assert_pets_name_the_key(&kept.save.saved_mobs, "row pets and kept steeds");
    assert_pets_name_the_key(&kept.save.players[0].tamed_pets, "row legacy pets in player rows");
    assert_eq!(
        kept.save.construction_anchors[0].data.builder_credit.as_ref().unwrap().commissioner_npub,
        npub,
        "row construction anchor credit"
    );
    assert_eq!(
        kept.save.architect_plaques[0].chain.builder_credit.as_ref().unwrap().commissioner_npub,
        npub,
        "row Architect Plaque credit"
    );
    assert!(kept.save.block_authors.is_some(), "row block authors");
    assert!(kept.save.plot_succession.is_some(), "row Plot last-seen times");
    let places = kept.save.places.as_ref().expect("row Places");
    assert_eq!(places.places[0].founder, Some(crate::authorship::AuthorKey::Npub(npub.clone())), "row Places founder");
    // The records really do hold the key in both forms, so the backstop below means something.
    assert!(contains(&kept.members["world.dat"], &npub), "world.dat holds the npub");
    assert!(contains(&kept.members["world_meta.json"], &hex), "world_meta.json holds the hex");

    // ── Then: the funnel shows none, and each row in its export form. ──
    let f = fixture();
    let exported = pack_world_for_export(&f.meta, f.save, &f.world, &f.images).expect("export");
    let shared = decode(&exported);
    assert_eq!(shared.meta.owner_pubkey, None, "row owner_pubkey");
    assert!(shared.meta.published_to.is_none(), "row published_to");
    assert!(shared.meta.pop_secret.is_none(), "row pop_secret");
    assert!(shared.meta.world_override.is_none(), "row world_override");
    assert_eq!(shared.save.plots.len(), 2, "no Plot is lost");
    assert!(shared.save.plots.iter().all(|p| p.owner == PlotOwner::LocalPlayer(0)), "row Plot: every owner is seat 0");
    assert_eq!(shared.save.vendors[0].data.owner, Some(VendorOwner::LocalPlayer(0)), "row Vendor");
    assert_eq!(shared.save.tip_jars[0].data.owner, Some(TipJarOwner::LocalPlayer(0)), "row Tip Jar");
    let auction = &shared.save.auctions[0].data;
    assert_eq!(auction.owner, AuctionOwner::LocalPlayer(0), "row Auction owner");
    assert_eq!((auction.high_bidder, auction.high_bid, auction.held_sats), (None, 0, 0), "row Auction: the standing bid is gone");
    assert!(auction.lot.is_some() && auction.started && auction.deadline_tick == 5_000, "row Auction: the lot stays");
    assert_eq!(shared.save.market_hubs[0].owner, HubOwner::LocalPlayer(0), "row Market Hub");
    assert_eq!(shared.save.saved_mobs.len(), 7, "no pet is lost");
    assert_pets_are_seat_zero(&shared.save.saved_mobs, "row pets and kept steeds");
    assert_pets_are_seat_zero(&shared.save.players[0].tamed_pets, "row legacy pets in player rows");
    assert_eq!(
        shared.save.construction_anchors[0].data.builder_credit.as_ref().unwrap().commissioner_npub,
        "local-player-0",
        "row construction anchor credit"
    );
    assert_eq!(
        shared.save.architect_plaques[0].chain.builder_credit.as_ref().unwrap().commissioner_npub,
        "local-player-0",
        "row Architect Plaque credit"
    );
    assert!(shared.save.block_authors.is_none(), "row block authors");
    assert!(shared.save.plot_succession.is_none(), "row Plot last-seen times");
    let places = shared.save.places.as_ref().expect("row Places: the turn is kept");
    assert!(places.places[0].founder.is_none() && places.places[0].members.is_empty() && places.places[0].pending.is_empty(), "row Places: founder, members and pending rows");
    assert!(places.lighters.is_empty(), "row Places: keg lighters");

    // Plan bodies and plaque chains are not rewritten (a Plan's hash covers its author).
    assert_eq!(shared.save.chests[0].data.slots[0], plan_stack(), "row Plan body: untouched");
    assert_eq!(shared.save.architect_plaques[0].chain.chain, vec![empty_link()], "row plaque chain: untouched");
    // What an export keeps: seat-number tallies, a player's own words and pictures.
    assert_eq!(shared.save.raid_kills, vec![((0, 0), 0, 3)], "raid-kill tallies are kept");
    assert_eq!(shared.save.signs[0].data.text, "Keep out, said the goose", "a sign's words travel as typed");
    assert_eq!(shared.save.exhibits[0].label, "A goose, by the artist", "an exhibit label travels as typed");

    // Every member, byte for byte: no key in either form anywhere, and the
    // exhibit image and the chunk arrive as they were.
    for (name, bytes) in &shared.members {
        assert!(!contains(bytes, &hex), "{name} holds the key in hex");
        assert!(!contains(bytes, &npub), "{name} holds the key as an npub");
    }
    assert_eq!(shared.members["exhibits/art.png"], IMAGE_BYTES, "an exhibit image travels untouched");
    let chunk_name = shared.members.keys().find(|n| n.starts_with("chunks/")).expect("a chunk member");
    assert_eq!(shared.members[chunk_name], kept.members[chunk_name], "chunk bytes are the world's own");

    // The web's re-pack of an owner blob goes through the same funnel.
    let repacked = decode(&strip_secret_from_archive(&own_blob).expect("strip"));
    assert_eq!(repacked.meta.owner_pubkey, None);
    assert!(repacked.save.plots.iter().all(|p| p.owner == PlotOwner::LocalPlayer(0)));
    for (name, bytes) in &repacked.members {
        assert!(!contains(bytes, &hex) && !contains(bytes, &npub), "{name} names the key after strip_secret_from_archive");
    }

    // And an export imports as it is: `unpack_world_for_import` has nothing left to strip.
    let imported = crate::world_archive::unpack_world_for_import(&exported, &mut World::new()).expect("import");
    assert_eq!(imported.0.owner_pubkey, None);
}

// ---------------------------------------------------------------------------
// an_export_with_a_plan_author_is_refused
// ---------------------------------------------------------------------------

fn sign_chain_link(plan: &mut PlanData) {
    plan.derivation_chain[0].author_npub = key_npub();
}

#[test]
fn an_export_with_a_plan_author_is_refused() {
    let holders: Vec<(&str, fn(&mut WorldSave))> = vec![
        ("a Plan in a chest", |s| s.chests[0].data.slots[0] = signed_stack()),
        ("a Plan in a player row", |s| s.players[0].inventory[0] = SavedSlot::Plan { data: signed_plan() }),
        ("a Plan in the legacy inventory", |s| s.inventory = vec![SavedSlot::Plan { data: signed_plan() }]),
        ("a Plan in an off-hand list", |s| s.player_offhands = Some(vec![SavedSlot::Plan { data: signed_plan() }])),
        ("a Plan in a grave's off-hand slot (index 36)", |s| {
            assert_eq!(s.graves[0].data.slots.len(), crate::grave::GRAVE_SLOTS);
            s.graves[0].data.slots[crate::grave::GRAVE_OFFHAND_SLOT] = signed_stack()
        }),
        ("a Plan in an old 36-entry grave", |s| {
            assert_eq!(s.graves[1].data.slots.len(), crate::grave::GRAVE_BAG_SLOTS);
            s.graves[1].data.slots[35] = signed_stack()
        }),
        ("a laid blueprint", |s| s.face_blueprints[0].plan.author_npub = key_npub()),
        ("a latent print", |s| s.latent_prints[0].data.plan_data.author_npub = key_npub()),
        ("a construction anchor's Plan", |s| s.construction_anchors[0].data.plan.author_npub = key_npub()),
        ("a construction anchor's locked materials", |s| {
            s.construction_anchors[0].data.locked_materials.push(signed_stack().unwrap())
        }),
        ("a plaque chain link", |s| s.architect_plaques[0].chain.chain[0].author_npub = key_npub()),
        ("a chain link inside a Plan in a chest", |s| sign_chain_link(plan_in(&mut s.chests[0].data.slots[0]))),
        ("a Plan on a Vendor's shelf", |s| s.vendors[0].data.slot = signed_stack()),
        ("a Plan in a Vendor's barter request", |s| s.vendors[0].data.barter_request = signed_stack()),
        ("a Plan as an Auction lot", |s| s.auctions[0].data.lot = signed_stack()),
        ("a Plan in an item frame", |s| s.item_frames[0].data.item = signed_stack()),
        ("a Plan in a furnace", |s| s.furnaces[0].data.output = signed_stack()),
        ("a Plan in a composter", |s| s.composters[0].data.input = signed_stack()),
        ("a Plan in a dispenser", |s| s.dispensers[0].data.chest.slots[0] = signed_stack()),
        ("a Plan in a cart's cargo", |s| s.carts[0].data.cargo.slots[0] = signed_stack()),
        ("a Plan in a power device's fuel", |s| {
            s.power_devices[0].data.fuel =
                Some(crate::furnace::FurnaceData { input: signed_stack(), ..Default::default() })
        }),
        ("a Plan in a steed's pack (Steed2)", |s| {
            for p in &mut s.saved_mobs {
                if let crate::save::SavedTamedPetData::Steed2 { pack, .. } = &mut p.data {
                    *pack = Some(chest_with(&[(3, signed_stack())]));
                }
            }
        }),
        ("a Plan in a steed's pack (Steed3)", |s| {
            for p in &mut s.saved_mobs {
                if let crate::save::SavedTamedPetData::Steed3 { pack: Some(pack), .. } = &mut p.data {
                    pack[0] = SavedItemSlot::Saved(SavedSlot::Plan { data: signed_plan() });
                }
            }
        }),
        ("a Plan in a pet's pack held in a player row", |s| {
            for p in &mut s.players[0].tamed_pets {
                if let crate::save::SavedTamedPetData::Steed2 { pack, .. } = &mut p.data {
                    *pack = Some(chest_with(&[(0, signed_stack())]));
                }
            }
        }),
    ];
    for (holder, sign) in holders {
        let mut f = fixture();
        sign(&mut f.save);
        let result = pack_world_for_export(&f.meta, f.save, &f.world, &f.images);
        assert_eq!(
            result,
            Err(PLAN_AUTHOR_REFUSAL.to_string()),
            "{holder}: the export must be refused with the plain line, and pack nothing"
        );
    }
    assert_eq!(PLAN_AUTHOR_REFUSAL, "This world can't be shared yet: a Plan in it names who drew it.");

    // The same fixture with every Plan empty-authored is not refused (the holders
    // above are the only difference), and a refusal leaves the caller's inputs
    // alone: the metadata still names its owner.
    let f = fixture();
    assert!(pack_world_for_export(&f.meta, f.save, &f.world, &f.images).is_ok());
    let mut f = fixture();
    f.save.chests[0].data.slots[0] = signed_stack();
    let meta_before = f.meta.owner_pubkey.clone();
    assert!(scrub_for_export(&f.meta, &mut f.save).is_err());
    assert_eq!(f.meta.owner_pubkey, meta_before);
    assert_eq!(
        f.save.plots[0].owner,
        crate::plot::PlotOwner::Npub(key_npub()),
        "a refusal scrubs nothing: the preflight runs first"
    );
}

// ---------------------------------------------------------------------------
// B §1 item 5: no production Plan has an author; the Tip button predicate
// ---------------------------------------------------------------------------

#[test]
fn no_production_plan_has_an_author() {
    use crate::plan::{self, PlanKind};
    fn clean(label: &str, p: &PlanData) {
        assert!(p.author_npub.is_empty(), "{label}: Plan author_npub must be empty");
        for link in &p.derivation_chain {
            assert!(link.author_npub.is_empty(), "{label}: a chain link must have an empty author");
        }
    }
    // Every constructor that is not a test fixture.
    clean("render_stub(true)", &PlanData::render_stub(true));
    clean("render_stub(false)", &PlanData::render_stub(false));
    clean("marker_placeholder", &PlanData::marker_placeholder([1; 32], true));
    clean("placeholder", &PlanData::placeholder());
    clean("debug_3x3_stone", &PlanData::debug_3x3_stone());
    clean("small_hut", &PlanData::small_hut());
    clean(
        "from_imported",
        &PlanData::from_imported("Imported".into(), 1, 1, 1, vec![plan::CapturedCell { rx: 0, ry: 0, rz: 0, block_id: block::STONE, meta: 0 }]),
    );
    clean("the Satoshi starter hut", &crate::satoshi::starter_hut_plan());
    // The bundled registry (village generation's plans, with their synthetic self-links).
    let registry = crate::plan_registry::PlanRegistry::load_bundled();
    assert!(!registry.entries().is_empty());
    for entry in registry.entries() {
        clean(&format!("bundled plan {}", entry.plan.name), &entry.plan);
    }
    // The Workshop reshape capture.
    let mut world = World::new();
    world.set_block(2, 80, 3, block::STONE);
    let reshape = crate::workshop::capture_box_as_plan(&world, [0, 80, 0], crate::workshop::RESHAPE_BOX)
        .expect("a reshape capture");
    clean("workshop reshape", &reshape);
    // The two capture paths, then the commit that builds the chain.
    let mut world = World::new();
    world.set_block(0, 70, 0, block::STONE);
    world.set_face_attachment((0, 70, 0), crate::mesh::Face::Top.index(), crate::world::FaceAttachment::BlueprintBlank);
    world.set_block(0, 71, 0, block::STONE);
    let candidate = plan::capture(&world, (0, 70, 0), "survival").expect("a building capture");
    assert_eq!(candidate.data.kind, PlanKind::Building);
    clean("capture", &candidate.data);
    let pending = plan::PendingCapture { candidate, parent_match: None, mark_as_derivative: false };
    let mut inv = crate::inventory::Inventory::new();
    let _ = plan::commit_capture_with_paper(&mut world, &mut inv, &pending, None, true);
    let mut committed = 0;
    for i in 0..36 {
        if let Some(ItemStack { item: Item::Plan(p), .. }) = inv.slot(i) {
            clean("commit_capture", p);
            assert!(!p.derivation_chain.is_empty(), "the commit builds a chain");
            committed += 1;
        }
    }
    assert_eq!(committed, 1, "the commit put one Plan in the inventory");
    let mut art_world = World::new();
    art_world.set_block(5, 70, 0, block::STONE);
    let art = plan::capture_art(&art_world, (5, 70, 0), [1, 0, 0], "survival").expect("an art capture");
    assert_eq!(art.data.kind, PlanKind::Art);
    clean("capture_art", &art.data);
}

#[test]
fn the_tip_button_is_not_drawn_for_a_link_with_no_author() {
    let unsigned = empty_link();
    let signed = DerivationLink { author_npub: key_npub(), ..empty_link() };
    // Tips visible, no author: not drawn at all (a mark can never reach it).
    assert!(!crate::plan_ui::tip_button_drawn(true, &unsigned));
    // Tips hidden: never drawn.
    assert!(!crate::plan_ui::tip_button_drawn(false, &signed));
    assert!(!crate::plan_ui::tip_button_drawn(false, &unsigned));
    // Tips visible and an author: drawn.
    assert!(crate::plan_ui::tip_button_drawn(true, &signed));
}

// ---------------------------------------------------------------------------
// an_exported_world_keeps_the_turn_and_drops_the_founder
// ---------------------------------------------------------------------------

/// T §11.2, "Identity": an export sets every founder to `None` and empties the members, the pending
/// rows and the keg lighters; the pace, the Place table (its Life, incarnation and hearth), the
/// machine records and the crews name nobody and stay. The owner's own copy keeps all of it. The
/// pace rides in `world_meta.json` and in the carrier alike. An import brings nothing back, and a
/// hand-made archive's keys are dropped the same way.
#[test]
fn an_exported_world_keeps_the_turn_and_drops_the_founder() {
    let (hex, npub) = (key_hex(), key_npub());
    let mut f = fixture();
    f.meta.pace = 2;
    let own_blob = pack_world(&f.meta, &f.save, &f.world, &f.images).expect("owner persistence");
    let kept = decode(&own_blob);
    let own = kept.save.places.as_ref().expect("the owner's copy");
    assert!(contains(&kept.members["world.dat"], &npub), "the owner's world.dat names the founder");
    assert!(own.places[0].founder.is_some() && !own.places[0].members.is_empty() && !own.lighters.is_empty());

    let exported = pack_world_for_export(&f.meta, f.save, &f.world, &f.images).expect("export");
    let shared = decode(&exported);
    assert_eq!(shared.meta.pace, 2, "the pace travels in the meta");
    let places = shared.save.places.as_ref().expect("the turn stays in the archive");
    assert_eq!(places.pace, 2, "and in the carrier");
    assert_eq!(places.places.len(), 1);
    let place = &places.places[0];
    assert_eq!(place.founder, None, "the founder is dropped");
    assert!(place.members.is_empty() && place.pending.is_empty(), "no member and no pending row");
    assert!(places.lighters.is_empty(), "a keg still burning goes off with no lighter");
    let own = own.clone();
    assert_eq!((place.key, place.kind, place.incarnation, place.hearth, place.life), (own.places[0].key, own.places[0].kind, own.places[0].incarnation, own.places[0].hearth, own.places[0].life), "the Place itself is kept");
    assert_eq!((places.lived_ticks, places.next_incarnation, places.scan_after), (own.lived_ticks, own.next_incarnation, own.scan_after));
    assert_eq!(places.machines, own.machines, "the machine records are kept");
    assert_eq!(places.crews, own.crews, "and the crews");
    for (name, bytes) in &shared.members {
        assert!(!contains(bytes, &hex) && !contains(bytes, &npub), "{name} names the founder");
    }

    // An import takes it as it is, and a hand-made file's keys are dropped too.
    let (_, imported, _) = crate::world_archive::unpack_world_for_import(&exported, &mut World::new()).expect("import");
    assert_eq!(imported.places, shared.save.places);
    let (_, hand_made, _) = crate::world_archive::unpack_world_for_import(&own_blob, &mut World::new()).expect("import");
    let places = hand_made.places.expect("the turn stays");
    assert!(places.places[0].founder.is_none() && places.places[0].members.is_empty() && places.lighters.is_empty());
    assert_eq!(places.machines.len(), 1);
}

// ---------------------------------------------------------------------------
// an_exported_world_keeps_the_turn_and_drops_the_members
// ---------------------------------------------------------------------------

/// Tier 3 S2 (T §11.2): field 64 with every row S2 fills, the Place table in the shape a played
/// world has it. Everything that names a player carries a name that can be searched for.
fn standing_world_places(npub: &str) -> crate::places::state::Places {
    use crate::authorship::AuthorKey;
    use crate::places::standing::DeedKind;
    use crate::places::state::{Member, Pending, Place, PlaceKey, PlaceKind, Places, Rung, RungState};
    let who = AuthorKey::Npub(npub.to_string());
    let member = |day, name: &str| Member { joined_seq: 3, joined_lived_day: day, last_name: name.into() };
    let mut place = Place::new(PlaceKey::new(2, 3), PlaceKind::Hearth, 4);
    place.founder = Some(who.clone());
    place.hearth = Some((40, 64, 56));
    place.life = 910;
    place.life_known = true;
    place.was_alive = true;
    place.rungs[Rung::Food.index()] = RungState { progress: 1_000_000_000, plentiful: true };
    place.rungs[Rung::Wood.index()] = RungState { progress: 640_000_000, plentiful: false };
    place.capacity = [14, 5, 0, 0, 0];
    place.members.insert(who.clone(), member(2, "Goose"));
    place.members.insert(AuthorKey::Npub("npub1heronxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx".into()), member(7, "Heron"));
    place.members.insert(AuthorKey::Local(2), member(9, "Swan"));
    place.next_seq = 4;
    let seen = |p: &mut Pending| {
        p.seen.insert(DeedKind::Built, (50, 64, 50), &|_| Some(true));
        p.seen.insert(DeedKind::Tended, (50, 64, 60), &|_| Some(true));
    };
    let mut wren = Pending { earned: 0b11, welcomed: true, gave_day: 9, gave_net: -4, last_deed_lived_day: 8, last_name: "Wren".into(), seen: Default::default() };
    seen(&mut wren);
    let mut stoat = Pending { earned: 0, welcomed: false, gave_day: 0, gave_net: 0, last_deed_lived_day: 11, last_name: "Stoat".into(), seen: Default::default() };
    seen(&mut stoat);
    place.pending.insert(AuthorKey::Npub("npub1wrenxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx".into()), wren);
    place.pending.insert(AuthorKey::Local(1), stoat);
    let mut places = Places { lived_ticks: 99_000, next_incarnation: 6, ..Places::default() };
    places.places.insert(PlaceKey::new(2, 3), place);
    places.lighters.insert((12, 64, 12), who);
    places.lighters.insert((13, 64, 12), AuthorKey::Npub("npub1heronxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx".into()));
    places.lighters.insert((14, 64, 12), AuthorKey::Local(2));
    places
}

/// T §11.2, "Identity", for every row S2 fills: members (with their names and `joined_lived_day`),
/// pending rows (every field, a Welcome included), the runtime seen sets and the keg lighters. The
/// owner's copy has them all; the export holds none, and none of their names or keys is anywhere in
/// the decoded archive. The turn itself (Life, the food rung, the stage, capacity) is kept, and so is
/// a hand-made archive's scrub on import. The seen sets are runtime only: not even the owner's save
/// brings one back.
#[test]
fn an_exported_world_keeps_the_turn_and_drops_the_members() {
    use crate::places::state::{Places, Rung};
    let (hex, npub) = (key_hex(), key_npub());
    let names = ["Goose", "Heron", "Swan", "Wren", "Stoat"];
    let keys = [npub.as_str(), "npub1heron", "npub1wren"];
    let mut f = fixture();
    f.meta.pace = 2;
    let runtime = standing_world_places(&npub);
    let key = crate::places::state::PlaceKey::new(2, 3);
    assert!(runtime.places[&key].pending.values().all(|p| !p.seen.is_empty()), "the runtime seen sets are filled");
    f.save.places = Some(runtime.to_saved(2));

    let own_blob = pack_world(&f.meta, &f.save, &f.world, &f.images).expect("owner persistence");
    let kept = decode(&own_blob);
    let own = kept.save.places.as_ref().expect("the owner's copy");
    assert_eq!((own.places[0].members.len(), own.places[0].pending.len(), own.lighters.len()), (3, 2, 3), "the owner's copy holds every row");
    for n in names.iter().chain(keys.iter()) {
        assert!(contains(&kept.members["world.dat"], n), "the owner's world.dat names {n}");
    }
    let (own_places, _) = Places::from_saved(own.clone());
    assert!(own_places.places[&key].pending.values().all(|p| p.seen.is_empty()), "a seen set is never saved, not even for the owner");
    let own_stage = own_places.places[&key].stage();

    let exported = pack_world_for_export(&f.meta, f.save, &f.world, &f.images).expect("export");
    let shared = decode(&exported);
    let places = shared.save.places.as_ref().expect("the turn stays in the archive");
    let place = &places.places[0];
    assert_eq!(place.founder, None, "no founder");
    assert!(place.members.is_empty(), "no member row, with its name and its joined day");
    assert!(place.pending.is_empty(), "no pending row: earned kinds, Welcome, gave day and net, last deed day and name");
    assert!(places.lighters.is_empty(), "no lighter, whoever lit the keg");
    for (name, bytes) in &shared.members {
        for n in names.iter().chain(keys.iter()) {
            assert!(!contains(bytes, n), "{name} still has {n}");
        }
        assert!(!contains(bytes, &hex), "{name} still has the key's hex");
    }

    // The turn is the owner's, whole.
    let own = own.clone();
    let (back, _) = Places::from_saved(places.clone());
    let kept_place = &back.places[&key];
    assert_eq!((kept_place.life, kept_place.life_known, kept_place.was_alive), (910, true, true), "Life");
    assert!(kept_place.rungs[Rung::Food.index()].plentiful && kept_place.rungs[Rung::Food.index()].progress == 1_000_000_000, "the food rung is plentiful still");
    assert_eq!(kept_place.rungs[Rung::Wood.index()].progress, 640_000_000, "and wood's progress");
    assert_eq!(kept_place.capacity, [14, 5, 0, 0, 0], "capacity");
    assert_eq!(kept_place.stage(), own_stage, "the stage");
    assert_eq!((places.places[0].key, places.places[0].incarnation, places.places[0].hearth), (own.places[0].key, own.places[0].incarnation, own.places[0].hearth));
    assert_eq!((places.lived_ticks, places.next_incarnation), (99_000, 6));
    assert_eq!(places.pace, 2);

    // An import takes it as it is; a hand-made archive (the owner's blob) is scrubbed on import the same way.
    let (_, hand_made, _) = crate::world_archive::unpack_world_for_import(&own_blob, &mut World::new()).expect("import");
    let hm = hand_made.places.expect("the turn stays");
    assert!(hm.places[0].founder.is_none() && hm.places[0].members.is_empty() && hm.places[0].pending.is_empty() && hm.lighters.is_empty());
    assert_eq!((hm.places[0].life, hm.places[0].rungs.clone()), (own.places[0].life, own.places[0].rungs.clone()));
}
