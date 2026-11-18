//! Tier 3 S2 step B4b — the deeds Gave and Feasted (T §7.2) and the operator's `standing_deeds`
//! policy. The Shelf hook's rules (the day's net, closing an older day first, the actual delta) are
//! driven here on the authority's world; the three container paths that call it (Mirror, Strict,
//! the local window) are in `shared_containers/shelf_deeds.rs`, `hosted_server/c3d_shelf_tests.rs`
//! and the game harness. Feasted goes through a real joiner's feast.

use super::places_deeds::{build_walls, day_mark, deed_world, earned, guest, is_member, key_a, plant_crops, NAME};
use crate::authorship::AuthorKey;
use crate::block;
use crate::block_use::UseKind;
use crate::item::MaterialId;
use crate::places::standing::{note_feast, note_shelf_transfer, DEED_FEASTED, DEED_GAVE};
use crate::places::state::{Cell, Member};
use crate::world::World;

/// A cell inside place A (its footprint runs from x, z = -32 to 111).
const SHELF: Cell = (45, 64, 45);

fn give(w: &mut World, who: &AuthorKey, day: u32, delta: i32) {
    note_shelf_transfer(w, SHELF, who, NAME, day, delta);
}

fn feast(w: &mut World, who: &AuthorKey) {
    note_feast(w, (46, 64, 46), &[(who.clone(), NAME.into())]);
}

fn gave_of(w: &World, who: &AuthorKey) -> Option<(u32, i32)> {
    w.places.places[&key_a()].pending.get(who).map(|r| (r.gave_day, r.gave_net))
}

// ── Gave ──────────────────────────────────────────────────────────────────────────────────────

/// The hook's rules on the authority's world: the first transfer (a withdrawal too) makes the row;
/// a day's net is the sum of what really moved; a day's gift is judged for its own day, whether the
/// next transfer or the day mark closes it; three is short and four reaches.
#[test]
fn a_shelf_gift_counts_when_its_day_closes_and_three_is_short() {
    let mut h = deed_world();
    let w = &mut h.server.world;
    give(w, &guest(), 3, -2);
    assert_eq!(gave_of(w, &guest()), Some((3, -2)), "a withdrawal alone makes the row");
    give(w, &guest(), 3, 5);
    give(w, &guest(), 3, 0);
    assert_eq!(gave_of(w, &guest()), Some((3, 3)), "the net of the day; a move of nothing counts nothing");
    day_mark(&mut h, 4);
    assert_eq!(earned(&h.server.world, &guest()), Some(0), "three is short");
    // Day 4: two more, then the day mark closes it before anything else; four reaches.
    let w = &mut h.server.world;
    give(w, &guest(), 4, 4);
    day_mark(&mut h, 5);
    assert_eq!(earned(&h.server.world, &guest()), Some(DEED_GAVE), "four reaches, judged at the next day mark");
}

/// A gift is never merged with another day's: a transfer on a later day closes the earlier one
/// first, and a small gift on each of two days is two short days.
#[test]
fn two_small_gifts_on_two_days_are_not_one_gift() {
    let mut h = deed_world();
    let w = &mut h.server.world;
    give(w, &guest(), 1, 3);
    give(w, &guest(), 2, 3);
    assert_eq!(gave_of(w, &guest()), Some((2, 3)), "day 1 closed short, day 2 stands alone");
    day_mark(&mut h, 3);
    assert_eq!(earned(&h.server.world, &guest()), Some(0));
}

/// A founder and a member have no pending row, whatever they do at a Shelf.
#[test]
fn a_member_or_founder_at_a_shelf_makes_no_row() {
    let mut h = deed_world();
    let w = &mut h.server.world;
    let member = AuthorKey::Npub("npub1member".into());
    w.places.places.get_mut(&key_a()).unwrap().members.insert(member.clone(), Member { joined_seq: 1, joined_lived_day: 1, last_name: String::new() });
    for who in [crate::test_integration::places::FOUNDER, member] {
        give(w, &who, 1, 9);
    }
    assert!(w.places.places[&key_a()].pending.is_empty());
}

/// Nothing happens where there is no turn or in Creative, or outside every Place.
#[test]
fn the_shelf_hook_does_nothing_in_creative_or_outside_a_place() {
    let mut h = deed_world();
    let w = &mut h.server.world;
    w.places.creative = true;
    give(w, &guest(), 1, 9);
    w.places.creative = false;
    note_shelf_transfer(w, (900, 64, 900), &guest(), NAME, 1, 9);
    assert!(w.places.places[&key_a()].pending.is_empty());
}

// ── Feasted ───────────────────────────────────────────────────────────────────────────────────

/// A joiner's feast through the real server: the holder and the guest who received a share get the
/// Feasted kind at once; a member of the place gets no row; a second feast adds nothing.
#[test]
fn a_feast_records_feasted_for_the_holder_and_a_guest_with_a_share_not_a_member() {
    use super::block_use::{accepted, mat, Rig};
    let mut rig = Rig::dedicated("feasted-deeds", 3);
    rig.hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
    rig.world().pace = 2;
    let keys: Vec<[u8; 32]> = (1..=3u8).map(|b| [0x70 + b; 32]).collect();
    let who = |n: usize| AuthorKey::Npub(crate::hosted_server::pubkey_to_npub(&keys[n]));
    for n in 0..3 {
        let slot = rig.cs[n].slot;
        rig.hs.server.players[slot].verified_pubkey = Some(keys[n]);
    }
    let (x, y, z) = (rig.at.x.floor() as i32, rig.at.y as i32, rig.at.z.floor() as i32);
    crate::test_integration::places::place_hearth(rig.world(), (x + 4, y, z + 4), &crate::test_integration::places::FOUNDER).expect("a Place");
    let pk = crate::places::state::PlaceKey::new(2, 2);
    rig.world().places.places.get_mut(&pk).unwrap().members.insert(who(2), Member { joined_seq: 9, joined_lived_day: 1, last_name: String::new() });
    let table = rig.place(2, block::FEAST_TABLE);
    rig.give(0, 0, mat(MaterialId::Bread), 8);
    accepted(&rig.use_block(0, table, UseKind::Feast, 0).clone(), 8);

    let place = &rig.world().places.places[&pk];
    assert_eq!(place.pending.get(&who(0)).map(|r| r.earned), Some(DEED_FEASTED), "the holder feasted");
    assert_eq!(place.pending.get(&who(1)).map(|r| r.earned), Some(DEED_FEASTED), "so did a guest who got a share");
    assert!(!place.pending.contains_key(&who(2)), "a member has no row");
    assert!(!place.members.contains_key(&who(0)), "admission waits for the day mark");
    let held = [place.pending[&who(0)].last_deed_lived_day, place.pending[&who(1)].last_deed_lived_day];

    // The next night and the next lived day, a second feast: a kind counts once, so nothing changes,
    // and neither guest's `last_deed_lived_day` (what the expiry of unearned progress reads) moves.
    let day_before = rig.world().use_record.lived_day();
    let next = 1000 + day_before + 1;
    rig.world().use_record.begin_day(next);
    assert!(rig.world().use_record.lived_day() > day_before, "the lived-day counter moved");
    rig.hs.server.night_calendar = crate::item_actions::NightCalendar::from_saved(1, Some(false));
    let table2 = rig.place(3, block::FEAST_TABLE);
    rig.give(0, 1, mat(MaterialId::Bread), 8);
    accepted(&rig.use_block(0, table2, UseKind::Feast, 1).clone(), 8);
    let place = &rig.world().places.places[&pk];
    assert_eq!(place.pending[&who(0)].earned, DEED_FEASTED, "doing it twice counts once");
    assert_eq!(place.pending[&who(1)].earned, DEED_FEASTED);
    assert_eq!([place.pending[&who(0)].last_deed_lived_day, place.pending[&who(1)].last_deed_lived_day], held, "neither guest's original day was refreshed");
}

// ── Two deeds and standing_deeds ──────────────────────────────────────────────────────────────

/// Two deeds make a guest of the place, at the next day mark and not before. (Gave and Feasted
/// here; the Welcome half, a real Welcome plus one deed, is
/// `places_welcome::a_welcomed_guest_earning_built_alone_is_admitted_at_the_next_day_mark`.)
#[test]
fn two_deeds_make_a_guest_of_the_place_and_a_welcome_makes_it_one() {
    let mut h = deed_world();
    let w = &mut h.server.world;
    give(w, &guest(), 3, 4);
    day_mark(&mut h, 3);
    assert!(!is_member(&h.server.world, &guest()), "a gift of the day is not judged until the day is over");
    day_mark(&mut h, 4);
    assert_eq!(earned(&h.server.world, &guest()), Some(DEED_GAVE), "Gave is earned, one kind");
    assert!(!is_member(&h.server.world, &guest()), "one deed is not enough");
    feast(&mut h.server.world, &guest());
    assert_eq!(earned(&h.server.world, &guest()), Some(DEED_GAVE | DEED_FEASTED), "Feasted is recorded at once");
    assert!(!is_member(&h.server.world, &guest()), "but admission waits for the day mark");
    day_mark(&mut h, 5);
    assert!(is_member(&h.server.world, &guest()), "two kinds, admitted at the next day mark");
    // The Welcome half (one welcome plus one deed) is the sibling named above, driven by a real Welcome.
}

/// With `standing_deeds` 1 a single deed admits, at the day mark.
#[test]
fn with_one_deed_needed_a_single_deed_admits() {
    let mut h = deed_world();
    h.server.world.places.standing_deeds = 1;
    feast(&mut h.server.world, &guest());
    assert!(!is_member(&h.server.world, &guest()));
    day_mark(&mut h, 1);
    assert!(is_member(&h.server.world, &guest()), "one kind is enough when one is asked");
}

/// With 4, three kinds do not admit; the fourth does.
#[test]
fn with_four_deeds_needed_three_kinds_do_not_admit() {
    let mut h = deed_world();
    h.server.world.places.standing_deeds = 4;
    let w = &mut h.server.world;
    build_walls(w, &guest(), 16);
    plant_crops(w, &guest(), 8);
    feast(w, &guest());
    day_mark(&mut h, 1);
    assert_eq!(earned(&h.server.world, &guest()), Some(1 | 2 | DEED_FEASTED), "three kinds");
    assert!(!is_member(&h.server.world, &guest()), "three of four is not standing");
    give(&mut h.server.world, &guest(), 1, 4);
    day_mark(&mut h, 2);
    assert!(is_member(&h.server.world, &guest()), "the fourth kind admits");
}

/// The default is 2 and a nonsense value reads as the default.
#[test]
fn the_default_is_two_deeds_and_the_policy_is_not_saved() {
    let mut h = deed_world();
    assert_eq!(crate::places_phase::standing_deeds(&h.server.world), 2);
    h.server.world.places.standing_deeds = 0;
    assert_eq!(crate::places_phase::standing_deeds(&h.server.world), 2, "0 reads as the default");
    h.server.world.places.standing_deeds = 4;
    assert_eq!(crate::places_phase::standing_deeds(&h.server.world), 4);
    // Saved and loaded: the table comes back at the default, because the policy is no world state.
    let (back, _) = crate::places::state::Places::from_saved(h.server.world.places.to_saved(2));
    assert_eq!(back.standing_deeds, 2, "never written into the save");
}

/// An owning server writes its own policy into its world each tick; a lent world's belongs to its
/// host client, which the server leaves alone.
#[test]
fn an_owning_server_hands_its_policy_to_its_world_and_a_lent_one_leaves_it_alone() {
    let mut h = deed_world();
    h.server.standing_deeds = 3;
    h.server.sync_places_creative();
    assert_eq!(h.server.world.places.standing_deeds, 3);
    h.server.lent = true;
    h.server.standing_deeds = 1;
    h.server.world.places.standing_deeds = 4; // the host client's choice
    h.server.sync_places_creative();
    assert_eq!(h.server.world.places.standing_deeds, 4, "a lent world's is its host client's");
}

/// `--standing-deeds` reads before `AXENSTAX_STANDING_DEEDS`, 1 to 4 pass, and 0, 5 and words
/// refuse to start naming the flag.
#[test]
fn the_standing_deeds_flag_is_read_over_the_environment_and_a_bad_one_refuses_to_start() {
    use crate::server_main::standing_deeds_from as parse;
    let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(parse(&args(&[]), None), Ok(2), "the default");
    assert_eq!(parse(&args(&[]), Some("3")), Ok(3), "the environment");
    assert_eq!(parse(&args(&[]), Some("")), Ok(2), "an empty environment value is unset, as AXENSTAX_PACE's is");
    assert_eq!(parse(&args(&["--standing-deeds", "1"]), Some("3")), Ok(1), "the command line wins");
    assert_eq!(parse(&args(&["--standing-deeds", "4"]), Some("nonsense")), Ok(4), "even over a bad environment value");
    for n in 1..=4u8 {
        assert_eq!(parse(&args(&["--standing-deeds", &n.to_string()]), None), Ok(n));
    }
    for bad in ["0", "5", "255", "many", "-1", "2.5", ""] {
        let why = parse(&args(&["--standing-deeds", bad]), None).expect_err(bad);
        assert!(why.contains("refusing to start") && why.contains("--standing-deeds"), "{bad}: {why}");
    }
    let why = parse(&args(&[]), Some("9")).expect_err("a bad environment value");
    assert!(why.contains("--standing-deeds") && why.contains("AXENSTAX_STANDING_DEEDS"), "{why}");
    let why = parse(&args(&["--world", "w", "--standing-deeds"]), None).expect_err("a bare flag");
    assert!(why.contains("--standing-deeds"), "{why}");
}

/// The joiners a local Feast may feed are the server's living bodies in the world now: one that
/// disconnected, was released or died since the host's last render snapshot is not among them.
#[test]
fn a_local_feast_asks_the_server_for_its_joiners_and_a_departed_one_is_not_among_them() {
    use super::block_use::Rig;
    let mut rig = Rig::dedicated("feast-joiners", 3);
    let slots: Vec<usize> = rig.cs.iter().map(|c| c.slot).collect();
    let listed = |rig: &Rig| rig.hs.feast_joiners().into_iter().map(|(slot, _)| slot).collect::<Vec<_>>();
    assert_eq!(listed(&rig), slots, "every joiner in the world is listed, by server slot");
    rig.hs.server.players[slots[1]].connected = false;
    rig.hs.server.players[slots[2]].combat.dead = true;
    assert_eq!(listed(&rig), vec![slots[0]], "one that left and one that died are not");
    rig.hs.server.players[slots[0]].awaiting_join = true;
    assert!(listed(&rig).is_empty(), "nor one still joining");
}

/// What `use_feast_table` reads (review of the B4 fix steps, item 6c): the same list, as guests whose id is the local
/// seat count plus the server slot (never a seat's id), with a departed or dead joiner absent and no authority giving
/// none. The call is the free function the Feast arm uses, so this runs with no GPU.
#[test]
fn a_local_feasts_guest_list_is_the_servers_living_joiners_offset_past_the_seats() {
    use super::block_use::Rig;
    let mut rig = Rig::dedicated("feast-guest-ids", 3);
    let slots: Vec<usize> = rig.cs.iter().map(|c| c.slot).collect();
    let ids = |rig: &Rig, base: usize| crate::feast_client::feast_joiner_guests(Some(&rig.hs), base).into_iter().map(|(id, _)| id).collect::<Vec<_>>();
    assert_eq!(ids(&rig, 2), slots.iter().map(|s| 2 + s).collect::<Vec<_>>(), "guest id is the seat count plus the server slot");
    rig.hs.server.players[slots[1]].connected = false;
    rig.hs.server.players[slots[2]].combat.dead = true;
    assert_eq!(ids(&rig, 1), vec![1 + slots[0]], "a joiner who left or died is not a guest");
    assert!(crate::feast_client::feast_joiner_guests(None, 1).is_empty(), "no authority, no joiners");
}
