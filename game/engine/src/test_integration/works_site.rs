//! Tier 3 S9-3 — keys and the participant rule, the site, the pick, the stone window's holder, the works phase and
//! its order, `--no-lend`, and the Site Board's derived row (plan §S9-3, §3; review round 2 B1, M7, New 1).

use crate::authorship::AuthorKey;
use crate::block::{self, BlockRegistry};
use crate::persona_bound::{self, Stamp};
use crate::places::state::{Cell, PlaceKey, RungState, Stage, FULL};
use crate::sim_lend::order::{self, Mark};
use crate::sim_lend::SimSystem;
use crate::works::holder::Holder;
use crate::works::keys::{self, acting, bind_home, participant};
use crate::works::pick::{self, Actor, PickRefusal, Request, DEED_CHOSE};
use crate::works::site::{self, SiteRefusal};
use crate::works::state::WorkKey;
use crate::works::{def, testing};
use crate::world::{World, WORLD_HEIGHT};

/// Seat 0's persona A, another persona B, the owner O.
const A: [u8; 32] = [0xA1; 32];
const B: [u8; 32] = [0xB2; 32];
const O: [u8; 32] = [0x0C; 32];
/// High ground: 12 above sea level is the least the Lighthouse takes.
const BASE: i32 = crate::biome::SEA_LEVEL + 12;
const PLACE: PlaceKey = PlaceKey::new(0, 0);

fn npub(k: [u8; 32]) -> String {
    crate::works::state::npub_of(&k)
}

fn lighthouse() -> &'static crate::works::def::WorkDef {
    def::work(def::LIGHTHOUSE).expect("the Lighthouse")
}

fn stone_at(y: i32) -> Cell {
    (8, y, 8)
}

/// A world with a flat site for a stone at `stone`: stone ground under every column of the footprint and the ring,
/// air above, the stone set, and a Town at `PLACE` whose Hearth stands and whose people include seat 0 and seat 1.
fn site_world(stone: Cell) -> World {
    let mut w = World::new();
    w.pace = 2;
    for x in stone.0 - 12..=stone.0 + 12 {
        for z in stone.2 - 12..=stone.2 + 12 {
            w.set_block(x, stone.1 - 1, z, block::STONE);
        }
    }
    w.set_block(stone.0, stone.1, stone.2, block::WORK_STONE);
    town(&mut w, PLACE, &[AuthorKey::Local(0), AuthorKey::Local(1)]);
    w
}

/// A Town at `key` (its Hearth set in a corner of its own column), with `members` among its people.
fn town(w: &mut World, key: PlaceKey, members: &[AuthorKey]) {
    let hearth = (key.cx * 16 + 1, 70, key.cz * 16 + 1);
    w.set_block(hearth.0, hearth.1, hearth.2, block::HEARTH);
    w.places.found_hearth(key, members.first().cloned(), hearth, 0).expect("founded");
    let p = w.places.places.get_mut(&key).unwrap();
    for k in members.iter().skip(1) {
        p.members.insert(k.clone(), crate::places::state::Member { joined_seq: 1, joined_lived_day: 0, last_name: String::new() });
    }
    for r in &mut p.rungs {
        *r = RungState { progress: FULL, plentiful: true };
    }
    assert_eq!(p.stage(), Stage::Town);
}

fn check(w: &World, stone: Cell) -> Result<site::Site, SiteRefusal> {
    site::check(w, &BlockRegistry::new(), lighthouse(), stone, &AuthorKey::Local(0))
}

/// The measured words come from each Work's own definition, fit a joined window whole, and leave every other refusal,
/// and a Work this game does not know, with the plain line.
#[test]
fn a_site_is_described_in_its_works_own_numbers() {
    for d in def::bundled() {
        let (x, z) = (d.footprint[0].to_string(), d.footprint[1].to_string());
        let (high, tall, ring) = (d.site.min_height_above_sea.to_string(), d.height.to_string(), d.site.clear_radius.to_string());
        let says = |line: &str, numbers: &[&String]| {
            let found: Vec<&str> = line.split(|c: char| !c.is_ascii_digit()).filter(|w| !w.is_empty()).collect();
            assert!(numbers.iter().all(|n| found.contains(&n.as_str())), "{}: {line}", d.name);
            assert!(line.len() <= crate::works_wire::LINE_LEN, "{}: {line}", d.name);
        };
        says(SiteRefusal::HighGround.line_for(d.id), &[&high]);
        says(SiteRefusal::RoomAbove.line_for(d.id), &[&tall]);
        says(SiteRefusal::ClearGround.line_for(d.id), &[&x, &z, &ring]);
        says(&site::needs_line(d), &[&high, &x, &z, &tall, &ring]);
        assert_eq!(SiteRefusal::NotTown.line_for(d.id), SiteRefusal::NotTown.line());
        assert_eq!(PickRefusal::Site(SiteRefusal::ClearGround).line_for(d.id), SiteRefusal::ClearGround.line_for(d.id));
    }
    assert_eq!(SiteRefusal::HighGround.line_for(99), SiteRefusal::HighGround.line());
    let lighthouse = SiteRefusal::ClearGround.line_for(def::LIGHTHOUSE);
    assert_eq!(lighthouse, "It needs clear ground: 13 by 13 blocks with nothing on them, and 6 more all round with nothing over 2 blocks high.");
}

/// A Hearth hints at a Great Work only where the Cornerstone's own place rule would allow one: in a Town, with none
/// under way and one left to raise there.
#[test]
fn a_hearth_hints_only_at_a_great_work_its_place_could_begin() {
    use crate::hearth_game::could_begin_a_work;
    use crate::works_wire::{WorkView, STATE_RAISED_FULL, STATE_RAISED_LESSER, STATE_RAISING, STATE_UNDER_WAY, WORKS_PER_PLACE};
    let town = Stage::Town as u8;
    let view = |state| Some(WorkView { stone: [0; 3], state, flags: 0 });
    let none = [None; WORKS_PER_PLACE];
    assert!(could_begin_a_work(town, &none, false));
    assert!((0..town).all(|stage| !could_begin_a_work(stage, &none, true)), "not a Town yet");
    for state in [STATE_UNDER_WAY, STATE_RAISING] {
        assert!(!could_begin_a_work(town, &[None, view(state), None, None], true), "one is under way");
    }
    let mut works = [view(STATE_RAISED_FULL), None, None, view(STATE_RAISED_LESSER)];
    assert!(could_begin_a_work(town, &works, false), "a Station is left");
    works[usize::from(def::STATION) - 1] = view(STATE_RAISED_FULL);
    assert!(!could_begin_a_work(town, &works, false), "only a Library is left, in a world that stops with its game");
    assert!(could_begin_a_work(town, &works, true), "a Library is left, in a world that stays on");
    works[usize::from(def::LIBRARY) - 1] = view(STATE_RAISED_FULL);
    assert!(!could_begin_a_work(town, &works, true), "every Work is raised");
}

fn req(stone: Cell, owner: Option<String>) -> Request {
    Request { id: def::LIGHTHOUSE, stone, owner, tick: 400, day: 3 }
}

fn actor(seat: u8, persona: Option<[u8; 32]>) -> Actor {
    Actor { key: keys::local(usize::from(seat), persona), standing: AuthorKey::Local(seat) }
}

fn pick_as(w: &mut World, seat: u8, persona: Option<[u8; 32]>, owner: Option<[u8; 32]>, stone: Cell) -> Result<usize, PickRefusal> {
    pick::pick(w, &BlockRegistry::new(), &actor(seat, persona), &req(stone, owner.map(npub)))
}

fn chose(w: &World, at: usize) -> Vec<WorkKey> {
    w.works.get(at).unwrap().deeds.iter().filter(|d| d.0 == DEED_CHOSE).map(|d| d.2.clone()).collect()
}

// ── The site (exact predicates, both sides of each boundary) ────────────────────────────────

#[test]
fn high_ground_refuses_11_and_accepts_12() {
    let low = stone_at(BASE - 1);
    assert_eq!(check(&site_world(low), low), Err(SiteRefusal::HighGround), "11 above sea level");
    let high = stone_at(BASE);
    assert_eq!(check(&site_world(high), high), Ok(site::Site { place: PLACE, incarnation: 1 }), "12 above sea level");
    assert_eq!(SiteRefusal::HighGround.line(), "It needs high ground.");
}

#[test]
fn room_above_refuses_one_short() {
    let top = WORLD_HEIGHT - 1 - 40;
    let fits = stone_at(top);
    assert!(check(&site_world(fits), fits).is_ok(), "b + 40 = WORLD_HEIGHT - 1 fits");
    let short = stone_at(top + 1);
    assert_eq!(check(&site_world(short), short), Err(SiteRefusal::RoomAbove), "one short");
    assert_eq!(SiteRefusal::RoomAbove.line(), "It needs room above.");
}

#[test]
fn clear_ground_refuses_a_ring_solid_at_b_plus_2_and_accepts_b_plus_1() {
    let s = stone_at(BASE);
    // The ring: Chebyshev 1 ..= 6 outside the 13 x 13 footprint, so x = 8 + 7 and x = 8 + 12 are ring columns.
    for x in [s.0 + 7, s.0 + 12] {
        let mut w = site_world(s);
        w.set_block(x, s.1 + 1, s.2, block::STONE);
        assert!(check(&w, s).is_ok(), "a ring column standing at b + 1 (x {x})");
        w.set_block(x, s.1 + 2, s.2, block::STONE);
        assert_eq!(check(&w, s), Err(SiteRefusal::ClearGround), "a ring column standing at b + 2 (x {x})");
    }
    // A solid far above the ring still counts: it is the topmost solid of the column.
    let mut w = site_world(s);
    w.set_block(s.0 - 9, s.1 + 60, s.2 + 3, block::OAK_LEAVES);
    assert_eq!(check(&w, s), Err(SiteRefusal::ClearGround), "the topmost solid, however high");
    // Outside the ring nothing is asked.
    let mut w = site_world(s);
    w.set_block(s.0 + 13, s.1 + 5, s.2, block::STONE);
    assert!(check(&w, s).is_ok(), "past the ring");
    assert_eq!(SiteRefusal::ClearGround.line(), "It needs clear ground round it.");
}

#[test]
fn clear_ground_refuses_one_footprint_cell_that_is_not_replaceable() {
    let s = stone_at(BASE);
    for (cell, b, ok) in [
        ((s.0 + 6, s.1 + 39, s.2 - 6), block::STONE, false),
        ((s.0 + 1, s.1, s.2), block::WATER, false),
        ((s.0 - 3, s.1 + 10, s.2 + 2), block::COBBLESTONE, false),
        ((s.0 + 1, s.1, s.2), block::TALL_GRASS, true),
        ((s.0 + 2, s.1, s.2), block::SNOW_LAYER, true),
        ((s.0 + 6, s.1 + 40, s.2 - 6), block::STONE, false),
    ] {
        let mut w = site_world(s);
        w.set_block(cell.0, cell.1, cell.2, b);
        // (s.0 + 6, b + 40) is above the footprint's 40 layers: the ring rule does not ask it, but it is a solid in
        // a footprint column, not a ring one, so the footprint's own range decides: it is outside it.
        let expect_ok = ok || cell.1 >= s.1 + 40;
        assert_eq!(check(&w, s).is_ok(), expect_ok, "{b} at {cell:?}");
    }
    assert!(site::replaceable(&BlockRegistry::new(), block::AIR));
    assert!(!site::replaceable(&BlockRegistry::new(), block::WATER), "never water");
}

#[test]
fn an_unloaded_ring_chunk_refuses() {
    let s = stone_at(BASE);
    let mut w = site_world(s);
    // Column (1, 1) holds the ring's far corner (x and z up to 8 + 12 = 20).
    for cy in 0..=crate::world::MAX_CHUNK_Y {
        w.remove_chunk(1, cy, 1);
    }
    assert!(!w.column_holds_blocks(1, 1));
    assert_eq!(check(&w, s), Err(SiteRefusal::Unloaded));
    assert_eq!(SiteRefusal::Unloaded.line(), "Walk closer so the whole site is in view.");
}

#[test]
fn a_footprint_across_a_place_edge_is_refused() {
    // The Place at (0, 0) covers chunk columns -4 ..= 4, blocks -64 ..= 79: a stone at x 73 has its footprint to 79.
    let inside = (73, BASE, 8);
    assert!(check(&site_world(inside), inside).is_ok(), "the footprint's edge on the Place's");
    let across = (74, BASE, 8);
    assert_eq!(check(&site_world(across), across), Err(SiteRefusal::AcrossEdge), "one column across");
}

#[test]
fn a_work_needs_a_town_place_and_a_member() {
    let s = stone_at(BASE);
    let mut w = site_world(s);
    assert_eq!(site::check(&w, &BlockRegistry::new(), lighthouse(), s, &AuthorKey::Local(2)), Err(SiteRefusal::NotMember), "a guest");
    w.places.places.get_mut(&PLACE).unwrap().rungs[4] = RungState::default();
    assert_eq!(w.places.places[&PLACE].stage(), Stage::Village);
    assert_eq!(check(&w, s), Err(SiteRefusal::NotTown), "a Village");
    let far = (300, BASE, 300);
    let mut w = site_world(far);
    w.places.places.clear();
    assert_eq!(check(&w, far), Err(SiteRefusal::NoPlace), "no Place");
    w.pace = 0;
    assert_eq!(check(&w, far), Err(SiteRefusal::NoPace), "and never one in a world with no turn");
    // A Removed Place is no Place.
    let mut w = site_world(s);
    w.places.remove_place(PLACE, 1);
    assert_eq!(check(&w, s), Err(SiteRefusal::NoPlace), "a Removed Place");
}

#[test]
fn one_work_under_way_per_place() {
    let s = stone_at(BASE);
    let mut w = site_world(s);
    // Another Work (a later id, not built) under way in the same Place incarnation.
    // A Lighthouse under way at another stone of the same Place: nothing else may be begun there.
    w.works.pick(testing::chosen(PLACE, (40, BASE, 40))).unwrap();
    assert_eq!(check(&w, s), Err(SiteRefusal::OneUnderWay));
    assert_eq!(SiteRefusal::OneUnderWay.line(), "This place is already raising a Great Work.");
    // A Work under way in another Place is not this one's.
    let mut w2 = site_world(s);
    w2.works.pick(testing::chosen(PlaceKey::new(30, 30), (480, BASE, 480))).unwrap();
    assert!(check(&w2, s).is_ok());
}

#[test]
fn each_work_is_raised_once_per_place() {
    let s = stone_at(BASE);
    let mut w = site_world(s);
    let raised = testing::raised(PLACE, (40, BASE, 40));
    w.works.pick(raised).expect("a raised Lighthouse");
    assert_eq!(check(&w, s), Err(SiteRefusal::AlreadyRaised), "the Lighthouse was raised in this Place");
    // A later Place at the same key (another incarnation) may raise it again.
    let mut w2 = site_world(s);
    let mut old = testing::raised(PLACE, (40, BASE, 40));
    old.incarnation = 99;
    w2.works.pick(old).unwrap();
    assert!(check(&w2, s).is_ok(), "a row of an earlier Place at the same key is not this Place's");
}

#[test]
fn a_pick_past_the_field_cap_refuses() {
    let s = stone_at(BASE);
    let mut w = site_world(s);
    let mut n = 0;
    while w.works.pick(testing::chosen(PlaceKey::new(1000 + n, 1000), (0, BASE, 0))).is_ok() {
        n += 1;
    }
    assert!(n > 10, "the table filled ({n} Works under way)");
    assert_eq!(pick_as(&mut w, 0, None, None, s), Err(PickRefusal::NoRoom));
    assert_eq!(PickRefusal::NoRoom.line(), "This world has no room to record another Work.");
    assert!(w.works.at_stone(s).is_none(), "nothing recorded");
}

// ── Persona capture and the window's holder (B1, F1) ────────────────────────────────────────

#[test]
fn the_stone_window_drops_when_b_signs_in_at_seat_0() {
    let s = stone_at(BASE);
    let w = site_world(s);
    let _g = persona_bound::bound_as(1, Some(A));
    let h = Holder::open(&w, 0, s, 1, 7);
    assert_eq!(h.key, WorkKey::Npub(npub(A)));
    assert!(h.holds(&w, 0, 7, false));
    persona_bound::rebind(2, Some(B));
    assert!(!h.holds(&w, 0, 7, false), "B signed in at seat 0");
    // Seat 1 has no persona: a sign-in at seat 0 is not its change.
    persona_bound::rebind(1, Some(A));
    let h1 = Holder::open(&w, 1, s, 2, 7);
    assert_eq!(h1.key, WorkKey::Seat(1));
    persona_bound::rebind(2, Some(B));
    assert!(h1.holds(&w, 1, 7, false), "seat 1's window is not seat 0's sign-in");
    // The other drops: a world visit, the seat dead, the stone gone.
    assert!(!h1.holds(&w, 1, 8, false), "another visit");
    assert!(!h1.holds(&w, 1, 7, true), "the seat died");
    let mut w = w;
    w.set_block(s.0, s.1, s.2, block::AIR);
    assert!(!h1.holds(&w, 1, 7, false), "the stone went");
}

#[test]
fn the_stone_window_drops_on_a_quick_sign_out_and_back_as_a() {
    let s = stone_at(BASE);
    let w = site_world(s);
    let _g = persona_bound::bound_as(4, Some(A));
    let h = Holder::open(&w, 0, s, 1, 0);
    persona_bound::rebind(5, None);
    persona_bound::rebind(6, Some(A));
    assert_eq!(Stamp::at(0).1, Some(A), "A again");
    assert!(!h.holds(&w, 0, 0, false), "A, signed out, A again is another sign-in");
}

#[test]
fn a_pick_racing_a_sign_in_change_is_refused() {
    let s = stone_at(BASE);
    let mut w = site_world(s);
    let _g = persona_bound::bound_as(1, Some(A));
    let h = Holder::open(&w, 0, s, 1, 0);
    assert!(h.holds(&w, 0, 0, false), "checked: still A's");
    // Between the check and the commit, B signs in.
    persona_bound::before_commit(|| persona_bound::rebind(2, Some(B)));
    let out = pick::commit_local(&mut w, &BlockRegistry::new(), 0, &h, &req(s, None));
    assert_eq!(out, Err(PickRefusal::SignedIn));
    assert_eq!(PickRefusal::SignedIn.line(), "You signed in as someone else. Open it again.");
    assert!(w.works.is_empty(), "nothing chosen");
    // Unraced, the pick lands, and its key is the persona the commit's binding names.
    persona_bound::rebind(1, Some(A));
    let at = pick::commit_local(&mut w, &BlockRegistry::new(), 0, &h, &req(s, None)).expect("the pick lands");
    assert_eq!(chose(&w, at), vec![WorkKey::Npub(npub(A))]);
    // A window opened before the pick now sees another Work at the stone: its pick is refused.
    let h2 = Holder { opening: 9, ..h.clone() };
    assert!(!h2.sees(&w));
    assert_eq!(pick::commit_local(&mut w, &BlockRegistry::new(), 0, &h2, &req(s, None)), Err(PickRefusal::LookAgain));
}

#[test]
fn a_same_frame_close_and_reopen_is_a_new_holder() {
    let s = stone_at(BASE);
    let w = site_world(s);
    let _g = persona_bound::bound_as(1, None);
    let first = Holder::open(&w, 0, s, 1, 0);
    let again = Holder::open(&w, 0, s, 2, 0);
    assert_ne!(first, again, "a close and a reopen in one frame is a new holder");
    assert_eq!((first.stamp, first.work, first.rev), (again.stamp, again.work, again.rev), "only the opening differs");
}

// ── The participant rule (New 1) ─────────────────────────────────────────────────────────────

/// Fix round (review blocker) — through a real `Publication`: seat 0 signed in from the offline cache picks on an
/// unowned world as the home credit (no `home_as`, "Chose it" for Home), exactly as `commit_local` does inside
/// `commit_at`; the same key proven by a challenge binds `home_as` and is named in the deed.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn an_unproven_sign_in_binds_no_home_and_chooses_as_the_home_credit() {
    use crate::signet::native_signer::{Binding, Provenance, Publication};
    static P: Publication = Publication::new();
    let keys = nostr::Keys::generate();
    let (hex_a, a) = (keys.public_key().to_hex(), keys.public_key().to_bytes());
    let s = stone_at(BASE);
    let mut pick_under = |provenance| {
        P.publish(Binding { owner: hex_a.clone(), session: None, provenance });
        let (stamp, _) = Stamp::at_on(&P, 0);
        let mut w = site_world(s);
        let at = persona_bound::commit_at_on(&P, stamp, "works::pick", |persona| {
            let actor = Actor { key: keys::local(0, persona), standing: AuthorKey::Local(0) };
            pick::pick(&mut w, &BlockRegistry::new(), &actor, &req(s, None))
        })
        .expect("the sign-in held")
        .expect("picked");
        let row = w.works.get(at).unwrap().clone();
        (row.home_as, chose(&w, at))
    };
    assert_eq!(pick_under(Provenance::OfflineCache), (None, vec![WorkKey::Home]), "a cached identity is nobody here");
    assert_eq!(pick_under(Provenance::Open), (None, vec![WorkKey::Home]), "nor is an unproven pasted pairing");
    let proven = WorkKey::Npub(npub(a));
    assert_eq!(pick_under(Provenance::Challenged), (Some(proven.clone()), vec![proven]), "a proven one binds Home");
}

/// S9-3 owner-path fix (recheck blocker) — through the production path (the window's request reads the world's
/// owner from its saved metadata, `pick::request_for`; the holder's stamp and the commit on a real `Publication`,
/// `commit_local_on`; then `pick`): a world whose first save claimed an offline cached key names that key as its
/// owner, yet while that key is cached, an unproven pasted pairing, or signed out, a pick at seat 0 or seat 1 binds
/// no `home_as` and "Chose it" names no one (seat 0 is the home credit, seat 1 itself). Controls: the owner proven now binds and is named; another proven
/// persona is itself and leaves Home unbound (a second person on the owner's world, plan §3, call 6).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_world_claimed_by_an_unproven_key_binds_no_home_and_names_no_one() {
    use crate::signet::native_signer::{Binding, Provenance, Publication};
    static P: Publication = Publication::new();
    let _root = crate::save::WorldsRootGuard::new("s9-3-owner-path");
    let (ka, kb) = (nostr::Keys::generate(), nostr::Keys::generate());
    let (hex_a, a) = (ka.public_key().to_hex(), ka.public_key().to_bytes());
    let (hex_b, b) = (kb.public_key().to_hex(), kb.public_key().to_bytes());
    let s = stone_at(BASE);
    let name = "owned_by_a_cached_key";
    let bind = |owner: &str, provenance| P.publish(Binding { owner: owner.to_string(), session: None, provenance });
    // Startup publishes the cached identity; the world's first save claims it, as `save_world` does
    // (`claim_owner(current_owner_pubkey())`, any provenance).
    bind(&hex_a, Provenance::OfflineCache);
    let mut meta = crate::save::WorldMeta::new(name);
    meta.claim_owner(P.binding_at().1.map(|b| b.owner).as_deref());
    crate::save::save_world_meta(name, &meta).expect("meta written");
    assert_eq!(crate::save::load_world_meta(name).owner_pubkey.as_deref(), Some(hex_a.as_str()), "the cached key owns the world");
    let pick_now = |seat: usize| {
        let mut w = site_world(s);
        let h = Holder::open_on(&P, &w, seat, s, 1, 0);
        let req = pick::request_for(name, def::LIGHTHOUSE, s, 400);
        let at = pick::commit_local_on(&P, &mut w, &BlockRegistry::new(), seat, &h, &req).expect("picked");
        let row = w.works.get(at).unwrap();
        (row.home_as.clone(), chose(&w, at), participant(row, &WorkKey::Home))
    };
    let nobody = |seat: usize| (None, vec![keys::local(seat, None)], Some(WorkKey::Home));
    for seat in [0, 1] {
        assert_eq!(pick_now(seat), nobody(seat), "seat {seat}, the owner key cached");
    }
    bind(&hex_a, Provenance::Open);
    for seat in [0, 1] {
        assert_eq!(pick_now(seat), nobody(seat), "seat {seat}, the owner key pasted, unproven");
    }
    P.clear();
    for seat in [0, 1] {
        assert_eq!(pick_now(seat), nobody(seat), "seat {seat}, signed out");
    }
    // Control: the owner, proven now, binds Home and is named.
    bind(&hex_a, Provenance::Challenged);
    let owner = WorkKey::Npub(npub(a));
    assert_eq!(pick_now(0), (Some(owner.clone()), vec![owner.clone()], Some(owner)), "the proven owner");
    assert_eq!(pick_now(1), nobody(1), "seat 1 has no persona of its own and binds nothing");
    // Control: another persona, proven, is itself; Home stays unbound.
    bind(&hex_b, Provenance::LiveQr);
    let other = WorkKey::Npub(npub(b));
    assert_eq!(pick_now(0), (None, vec![other], Some(WorkKey::Home)), "a second person on the owner's world");
}

#[test]
fn home_on_an_owned_world_binds_only_to_the_owner_proven_at_seat_0() {
    let s = stone_at(BASE);
    let mut w = site_world(s);
    let _g = persona_bound::bound_as(1, None);
    // Seat 0 signed out: the saved owner alone binds nothing and "Chose it" names no one.
    let at = pick_as(&mut w, 0, None, Some(O), s).expect("seat 0 picks");
    assert_eq!(w.works.get(at).unwrap().home_as, None, "the saved owner is not bound on its own");
    assert_eq!(chose(&w, at), vec![WorkKey::Home], "Home chose it, naming no one");
    // Later local actions: another proven persona does not bind the owner's home credit; the owner proven does.
    assert_eq!(acting(&mut w.works, at, &keys::local(0, Some(B)), true, Some(&npub(O))), Some(WorkKey::Npub(npub(B))));
    assert_eq!(w.works.get(at).unwrap().home_as, None, "B is not the owner");
    assert_eq!(acting(&mut w.works, at, &keys::local(0, Some(O)), true, Some(&npub(O))), Some(WorkKey::Npub(npub(O))));
    assert_eq!(w.works.get(at).unwrap().home_as, Some(WorkKey::Npub(npub(O))), "the owner, proven, binds it");
    assert_eq!(chose(&w, at), vec![WorkKey::Npub(npub(O))], "and the deed is the owner's now");
    // The rule itself.
    assert_eq!(keys::home_for(Some(&npub(O)), &WorkKey::Home), None);
    assert_eq!(keys::home_for(None, &WorkKey::Home), None);
    assert_eq!(keys::home_for(None, &keys::local(0, Some(A))), Some(npub(A)));
    assert_eq!(keys::home_for(Some(&npub(O)), &keys::local(0, Some(A))), None);
    assert_eq!(keys::home_for(Some(&npub(O)), &keys::local(0, Some(O))), Some(npub(O)));
}

#[test]
fn seat_0_signed_in_and_out_is_the_owner_and_seat_1_is_another_person() {
    let s = stone_at(BASE);
    let mut w = site_world(s);
    let at = pick_as(&mut w, 0, Some(O), Some(O), s).expect("seat 0 as the owner picks");
    let row = w.works.get(at).unwrap();
    let owner = WorkKey::Npub(npub(O));
    assert_eq!(participant(row, &keys::local(0, Some(O))), Some(owner.clone()));
    assert_eq!(participant(row, &keys::local(1, None)), Some(WorkKey::Seat(1)), "seat 1 is itself, never the owner");
    assert_eq!(participant(row, &keys::local(0, None)), Some(owner.clone()), "seat 0 signed out is the owner too");
    // A different persona at seat 0 on the owner's world is another person; a carried credit is nobody.
    assert_eq!(participant(row, &keys::local(0, Some(B))), Some(WorkKey::Npub(npub(B))));
    assert_eq!(participant(row, &WorkKey::Someone), None);
}

#[test]
fn home_binds_to_the_first_persona_that_acts_on_an_unowned_world_and_its_rows_are_rewritten() {
    let s = stone_at(BASE);
    let mut w = site_world(s);
    let at = pick_as(&mut w, 0, None, None, s).expect("Home picks on an unowned world");
    assert_eq!(w.works.get(at).unwrap().home_as, None, "unbound");
    assert_eq!(chose(&w, at), vec![WorkKey::Home]);
    let five: Vec<crate::places::state::Cell> = (0..5).map(|i| (i, BASE, 0)).collect();
    w.works.grow(at, |r| r.laid.push((WorkKey::Home, five.clone())));
    // A joiner acting never binds the home credit.
    assert_eq!(acting(&mut w.works, at, &WorkKey::Npub(npub(B)), false, None), Some(WorkKey::Npub(npub(B))));
    assert_eq!(w.works.get(at).unwrap().home_as, None, "a joiner does not bind it");
    let rev = w.works.rev(at);
    // The first verified persona acting at a local seat: bound, and every Home in the row is it now.
    assert_eq!(acting(&mut w.works, at, &keys::local(0, Some(A)), true, None), Some(WorkKey::Npub(npub(A))));
    let row = w.works.get(at).unwrap();
    assert_eq!(row.home_as, Some(WorkKey::Npub(npub(A))));
    assert_eq!(chose(&w, at), vec![WorkKey::Npub(npub(A))], "the deed is rewritten");
    assert_eq!(row.laid, vec![(WorkKey::Npub(npub(A)), five)], "and the working figure");
    assert!(!row.keys().contains(&&WorkKey::Home), "no Home left");
    assert_ne!(w.works.rev(at), rev, "rev bumped");
    // A picking persona on an unowned world binds at once.
    let mut w2 = site_world(s);
    let at2 = pick_as(&mut w2, 0, Some(B), None, s).unwrap();
    assert_eq!(w2.works.get(at2).unwrap().home_as, Some(WorkKey::Npub(npub(B))));
}

#[test]
fn home_as_never_changes_once_bound() {
    let s = stone_at(BASE);
    let mut w = site_world(s);
    let at = pick_as(&mut w, 0, None, None, s).unwrap();
    assert!(bind_home(&mut w.works, at, &npub(A)));
    assert!(!bind_home(&mut w.works, at, &npub(B)), "bound once");
    assert_eq!(acting(&mut w.works, at, &keys::local(0, Some(B)), true, None), Some(WorkKey::Npub(npub(B))), "B is another person");
    assert_eq!(w.works.get(at).unwrap().home_as, Some(WorkKey::Npub(npub(A))), "still A");
    assert_eq!(participant(w.works.get(at).unwrap(), &WorkKey::Home), Some(WorkKey::Npub(npub(A))));
    assert!(!bind_home(&mut w.works, at + 1, &npub(B)), "no such row");
    // A key that is not an npub never binds.
    let mut w2 = site_world(s);
    let at2 = pick_as(&mut w2, 0, None, None, s).unwrap();
    assert!(!bind_home(&mut w2.works, at2, "npub1nothing"));
    assert_eq!(w2.works.get(at2).unwrap().home_as, None);
}

#[test]
fn chose_it_is_recorded_once_for_home_and_its_bound_persona() {
    let s = stone_at(BASE);
    let mut w = site_world(s);
    let at = pick_as(&mut w, 0, None, None, s).unwrap();
    // As if the persona had a deed of its own beside Home's (two writers before the bind): one after it.
    w.works.grow(at, |r| r.deeds.push((DEED_CHOSE, 0, WorkKey::Npub(npub(A)))));
    let cells = |from: i32| (from..from + 20).map(|i| (i, BASE, 0)).collect::<Vec<crate::places::state::Cell>>();
    w.works.grow(at, |r| r.laid.extend([(WorkKey::Home, cells(0)), (WorkKey::Npub(npub(A)), cells(20))]));
    assert!(bind_home(&mut w.works, at, &npub(A)));
    assert_eq!(chose(&w, at), vec![WorkKey::Npub(npub(A))], "one line, one person");
    let joined: Vec<crate::places::state::Cell> = (0..32).map(|i| (i, BASE, 0)).collect();
    assert_eq!(w.works.get(at).unwrap().laid, vec![(WorkKey::Npub(npub(A)), joined)], "one entry, its cells joined up to the cap");
    // On an owned world the pick itself records it once.
    let mut w2 = site_world(s);
    let at2 = pick_as(&mut w2, 0, Some(O), Some(O), s).unwrap();
    assert_eq!(chose(&w2, at2).len(), 1);
}

// ── Abandoning ───────────────────────────────────────────────────────────────────────────────

#[test]
fn the_stone_breaks_in_the_first_stage_and_refuses_after() {
    let s = stone_at(BASE);
    let mut w = site_world(s);
    let at = pick_as(&mut w, 0, None, None, s).unwrap();
    assert_eq!(pick::break_refusal(&w, s), None, "the first stage");
    w.set_block(s.0, s.1, s.2, block::AIR);
    assert!(w.works.is_empty(), "the break took the Work with it");
    // Picked again, and past the first stage: refused.
    w.set_block(s.0, s.1, s.2, block::WORK_STONE);
    let at = pick_as(&mut w, 0, None, None, s).unwrap_or(at);
    w.works.grow(at, |r| r.step = 0);
    w.works.grow(at, |r| r.stage = 1);
    assert_eq!(pick::break_refusal(&w, s), Some(pick::TOO_FAR_ALONG));
    assert_eq!(pick::TOO_FAR_ALONG, "The work is too far along to abandon.");
    // A finished Build step in the first stage counts the same.
    let mut w2 = site_world(s);
    let at2 = pick_as(&mut w2, 0, None, None, s).unwrap();
    w2.works.grow(at2, |r| r.step = 1);
    assert!(!pick::cancellable(w2.works.get(at2).unwrap()));
    // A path that is never refused (`/we`) still clears the stone, and the Work goes with it.
    w.set_block(s.0, s.1, s.2, block::STONE);
    assert!(w.works.is_empty());
}

// ── The works phase: where it runs and in what order (M7) ────────────────────────────────────

/// The marks of one tick, cut at each logical tick's start: the index of each named mark in `marks`.
fn first(marks: &[Mark], m: Mark) -> Option<usize> {
    marks.iter().position(|x| *x == m)
}

/// Where a path's death sweep stands against Works (fix round, review major 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Deaths {
    /// After Works and the mobs, in the same logical tick (dedicated; standalone by its source order).
    After,
    /// At the logical tick's start, before the lend window (a lending host: its client's death boundary, where the
    /// sweep of the deaths up to the end of the previous window runs; documented in plan §S9-3 and W §3.3).
    AtTickStart,
}

/// On a works beat: every prerequisite (falling blocks, machines, player physics and the Places phase) ran THIS
/// tick and before Works (fix round, review major 2: none may be absent); the mobs after; the death sweep once, where
/// `deaths` says.
fn assert_order(path: &str, marks: &[Mark], deaths: Deaths) {
    let works = first(marks, Mark::System(SimSystem::Works)).unwrap_or_else(|| panic!("{path}: Works ran on the beat: {marks:?}"));
    for before in [SimSystem::FallingBlocks, SimSystem::Machines, SimSystem::Places].map(Mark::System).into_iter().chain([Mark::Physics]) {
        let i = marks.iter().rposition(|x| *x == before).unwrap_or_else(|| panic!("{path}: {before:?} ran on the beat: {marks:?}"));
        assert!(i < works, "{path}: {before:?} before Works: {marks:?}");
    }
    let mobs = marks.iter().rposition(|x| *x == Mark::System(SimSystem::MobAi)).unwrap_or_else(|| panic!("{path}: the mobs ran: {marks:?}"));
    assert!(mobs > works, "{path}: the mobs after Works: {marks:?}");
    let death = Mark::System(SimSystem::DespawnDead);
    assert_eq!(marks.iter().filter(|m| **m == death).count(), 1, "{path}: one death sweep: {marks:?}");
    let d = first(marks, death).unwrap();
    match deaths {
        Deaths::After => assert!(d > mobs, "{path}: the death sweep after Works and the mobs: {marks:?}"),
        Deaths::AtTickStart => assert!(d < works && first(marks, Mark::Physics).is_none_or(|p| d < p), "{path}: the death sweep at the tick's start: {marks:?}"),
    }
}

#[test]
fn the_works_phase_runs_after_falling_blocks_machines_physics_and_places_on_standalone_lent_and_dedicated() {
    use crate::hosted_server::{HostWorld, HostedServer, RemoteTransport};
    // Dedicated: the server's own tick.
    let mut hs = HostedServer::start(0, format!("works-order-dedicated-{}", std::process::id()), 42, 0, RemoteTransport::WebSocket { port: 0 })
        .expect("dedicated server starts");
    hs.server.world.pace = 2;
    let rec = order::record();
    let mut beats = 0;
    for _ in 0..60 {
        let _ = rec.take();
        hs.tick();
        let marks = rec.take();
        if marks.contains(&Mark::System(SimSystem::Works)) {
            beats += 1;
            assert_order("dedicated", &marks, Deaths::After);
        }
    }
    assert_eq!(beats, 3, "dedicated: every 20 ticks");

    // Lent: the host's early machine phase and death boundary, then the authority window; once from a clock on the
    // beat, once from a first lend whose host clock stands off it (17: review major 2, the server's falling counter
    // must take the host clock's phase).
    for start in [0u64, 17] {
        let mut hs = HostedServer::start_host(1, format!("works-order-lent-{start}-{}", std::process::id()), 42, 0, RemoteTransport::WebSocket { port: 0 }, HostWorld::Owned)
            .expect("host starts");
        let mut host = crate::sim_lend::OwnedSimParts::take_from(&mut hs);
        host.world.pace = 2;
        host.clock.tick_counter = start;
        let mut beats = 0;
        for _ in 0..60 {
            let _ = rec.take();
            host.lend_tick(&mut hs);
            let marks = rec.take();
            if marks.contains(&Mark::System(SimSystem::Works)) {
                beats += 1;
                assert_order(&format!("lent from {start}"), &marks, Deaths::AtTickStart);
            }
        }
        assert_eq!(beats, 3, "lent from {start}: every 20 ticks, once");
    }
    drop(rec);

    // Standalone: `GameState::tick` (the GPU harness drives it: `game_harness_a_member_picks_the_lighthouse_...`);
    // here its source order: physics, the Places phase, the falling-blocks block with the machines, THEN the works
    // phase, then bloom, the mobs and the death sweep.
    let src = include_str!("../game_loop.rs");
    let tick = src.find("let player_positions: Vec<glam::Vec3> =\n                    self.players.iter().map(|s| s.player.pos).collect();\n                let falling_changes").expect("the falling block");
    let at = |needle: &str| src.find(needle).unwrap_or_else(|| panic!("{needle}"));
    let works = at("crate::works::phase::run_with(&mut self.world, self.tick_counter, &bodies);");
    let machines = tick + src[tick..].find("self.tick_machines();").expect("the machines");
    assert!(at("slot.player.tick(&intent, &slot.camera") < works, "physics first");
    // The Places phase may run several steps a tick in a loop (a Place trial's arena), so the call is found by
    // name, not by its indentation; it is the only one.
    assert_eq!(src.matches("crate::places_phase::run(").count(), 1, "one standalone Places call");
    assert!(at("crate::places_phase::run(") < works, "the Places phase first");
    assert!(tick < works && machines < works, "falling blocks and machines first");
    assert!(works < at("if self.tick_bloom() {"), "bloom after");
    assert!(works < at("crate::sim_mobs::mob_ai(&mut self.ecs, &self.world, &self.registry, &player_positions, &targets);"), "the mobs after");
    assert!(works < at("        self.tick_deaths();\n"), "the death sweep after");
    assert_eq!(src.matches("crate::works::phase::run_with(").count(), 1, "one standalone call");
    assert_eq!(src.matches("crate::works::phase::run(").count(), 0, "and no call without the bodies");
}

#[test]
fn the_works_phase_sweeps_a_stone_gone_by_a_path_that_did_not_tell_it() {
    let s = stone_at(BASE);
    let mut w = site_world(s);
    pick_as(&mut w, 0, None, None, s).unwrap();
    crate::works::phase::run(&mut w, 20);
    assert_eq!(w.works.len(), 1, "the stone stands");
    // A chunk replaced under it (as a received chunk or a restore does), not through `set_block`.
    let (cx, cy, cz) = World::block_to_chunk(s.0, s.1, s.2);
    let chunk = w.get_chunk_mut(cx, cy, cz).expect("the stone's chunk");
    chunk.set((s.0 - cx * 16) as usize, (s.1 - cy * 16) as usize, (s.2 - cz * 16) as usize, block::AIR);
    assert_eq!(w.works.len(), 1, "the table was not told");
    crate::works::phase::run(&mut w, 40);
    assert!(w.works.is_empty(), "the phase's backstop dropped it");
}

/// Fix round (review minor) — the sweep drops a row only on evidence: the stone's own section is resident (live or
/// in the evicted store, which reads through) and holds no stone. An evicted column keeps its row (the stone reads
/// through); a wholly absent column, and a column where only another section is resident, keep it too (an absent
/// section is no evidence of air).
#[test]
fn the_works_sweep_drops_a_row_only_when_the_stones_own_section_is_resident() {
    let s = stone_at(BASE);
    let (cx, cy, cz) = World::block_to_chunk(s.0, s.1, s.2);
    // Evicted: the column's chunks sit in the store; the stone reads through and stands.
    let mut w = site_world(s);
    pick_as(&mut w, 0, None, None, s).unwrap();
    assert!(w.evict_column(cx, cz), "the column is kept in the store");
    crate::works::phase::run(&mut w, 20);
    assert_eq!(w.works.len(), 1, "an evicted column keeps its row");
    assert!(w.restore_column(cx, cz));
    crate::works::phase::run(&mut w, 40);
    assert_eq!(w.works.len(), 1, "and it is back");
    // Wholly absent.
    let mut w = site_world(s);
    pick_as(&mut w, 0, None, None, s).unwrap();
    w.discard_column(cx, cz);
    crate::works::phase::run(&mut w, 20);
    assert_eq!(w.works.len(), 1, "an absent column is no evidence");
    // Only another section resident: the ground's section under the stone stays, the stone's own section is gone.
    let mut w = site_world(s);
    pick_as(&mut w, 0, None, None, s).unwrap();
    w.set_block(s.0, s.1 - 20, s.2, block::STONE);
    let ground = World::block_to_chunk(s.0, s.1 - 20, s.2).1;
    assert_ne!(ground, cy, "another section");
    w.remove_chunk(cx, cy, cz);
    assert!(w.column_holds_blocks(cx, cz), "the column still holds blocks");
    crate::works::phase::run(&mut w, 20);
    assert_eq!(w.works.len(), 1, "an absent stone section is no evidence");
}

// ── `--no-lend` (owner call 2) ───────────────────────────────────────────────────────────────

#[test]
fn a_no_lend_process_offers_no_great_work_and_saves_field_69_back_unchanged() {
    let s = stone_at(BASE);
    let mut w = site_world(s);
    let _off = crate::hosted_server::NoLendForTest::on();
    assert!(pick::asleep());
    assert_eq!(pick_as(&mut w, 0, None, None, s), Err(PickRefusal::Asleep));
    assert_eq!(PickRefusal::Asleep.line(), "Great Works can't be raised while this world is hosted this way.");
    assert!(w.works.is_empty());
    assert!(!crate::works::phase::runs_here(&w), "no phase");
    drop(_off);
    // A world with a Work, saved; then opened in a `--no-lend` process, where both worlds of a two-world host keep
    // their keep asleep: nothing is in play, and its save writes field 69 back as it loaded it.
    let _root = crate::save::WorldsRootGuard::new("works-site-no-lend");
    let mut h = super::plan_keep_save::fresh("w");
    h.server.world.set_block(s.0, s.1, s.2, block::WORK_STONE);
    h.server.world.works.pick(testing::full(PLACE, s)).unwrap();
    h.server.try_save().unwrap();
    let field = super::plan_keep_save::saved("w").works;
    assert!(field.is_some());
    let _off = crate::hosted_server::NoLendForTest::on();
    let asleep = super::plan_keep_save::open_as("w", crate::plan_keep::KeepRole::Asleep);
    assert!(asleep.server.world.works.is_empty(), "nothing in play");
    assert!(!crate::works::phase::runs_here(&asleep.server.world) || asleep.server.world.pace == 0, "no phase");
    asleep.server.try_save().unwrap();
    assert_eq!(super::plan_keep_save::saved("w").works, field, "written back byte for byte");
}

/// Fix round (review major 1) — a standalone session in a `--no-lend` process: its world's keep role is the one
/// production picks (`KeepRole::for_session`, as `GameState::fix_keep_role` calls it: `Keeps`), and still the Works
/// sleep. A stage-0 stone broken there leaves field 69 as it loaded, byte for byte, and nothing is in play.
#[test]
fn a_no_lend_standalone_session_leaves_field_69_unchanged_when_its_stone_breaks() {
    let s = stone_at(BASE);
    let _root = crate::save::WorldsRootGuard::new("works-site-no-lend-standalone");
    let mut h = super::plan_keep_save::fresh("w");
    h.server.world.set_block(s.0, s.1, s.2, block::WORK_STONE);
    h.server.world.works.pick(testing::chosen(PLACE, s)).unwrap();
    h.server.try_save().unwrap();
    let field = super::plan_keep_save::saved("w").works;
    assert!(field.is_some());
    let _off = crate::hosted_server::NoLendForTest::on();
    let role = crate::plan_keep::KeepRole::for_session(false, false);
    assert_eq!(role, crate::plan_keep::KeepRole::Keeps, "the Plan keep keeps in a standalone session");
    let mut opened = super::plan_keep_save::open_as("w", role);
    assert!(opened.server.world.works.is_empty(), "nothing in play");
    assert_eq!(crate::works::save::role(&opened.server.world), crate::plan_keep::KeepRole::Asleep, "the Works sleep");
    opened.server.world.set_block(s.0, s.1, s.2, block::AIR);
    opened.server.try_save().unwrap();
    assert_eq!(super::plan_keep_save::saved("w").works, field, "written back byte for byte");
    // The role is fixed in one place: `fix_keep_role` asks `KeepRole::for_session`.
    let src = include_str!("../game_loop.rs");
    let fix = src.find("pub(crate) fn fix_keep_role(&mut self)").expect("fix_keep_role");
    assert!(src[fix..fix + 600].contains("crate::plan_keep::KeepRole::for_session("));
}

// ── The Site Board's derived row ─────────────────────────────────────────────────────────────

#[test]
fn the_site_board_shows_the_derived_row_and_it_cannot_be_edited() {
    use crate::site_board::{use_board, Op};
    use crate::site_board_client::work_rows;
    let s = stone_at(BASE);
    let mut w = site_world(s);
    let board = (s.0 + 30, s.1, s.2 + 3);
    w.set_block(board.0, board.1, board.2, block::SITE_BOARD);
    assert!(work_rows(&w, None, board).is_empty(), "no Work, no row");
    let at = pick_as(&mut w, 0, None, None, s).unwrap();
    assert_eq!(work_rows(&w, None, board), vec![("Raise the Lighthouse".to_string(), false)]);
    let none = crate::places_client::RemotePlaces::default();
    assert!(work_rows(&w, Some(&none), board).is_empty(), "a joined client reads its views (none here), never the table");
    // The row is not a task: the board's list is empty, and no op reaches it.
    assert!(w.site_boards.get(&board).is_none_or(|b| b.tasks.is_empty()));
    assert!(use_board(&mut w, board, Op::toggle(0, crate::site_board::Job::PlantTrees), 0).is_err(), "nothing to tick");
    assert!(use_board(&mut w, board, Op::remove(0, crate::site_board::Job::PlantTrees), 0).is_err(), "nothing to remove");
    assert_eq!(work_rows(&w, None, board).len(), 1, "still there");
    // A board in another Place shows nothing; the raised Work is ticked.
    w.works.remove(at);
    w.works.pick(testing::raised(PLACE, s)).expect("a raised Lighthouse");
    assert_eq!(work_rows(&w, None, board), vec![("Raise the Lighthouse".to_string(), true)]);
    assert!(work_rows(&w, None, (300, BASE, 300)).is_empty());
    // Drawn as a disabled row, never an op.
    let mut rig = crate::site_board_ui::tests::Rig::new(
        crate::screen::ViewportRect { x: 0, y: 0, width: 1280, height: 720 },
        1.0,
        false,
        crate::site_board::SiteBoard::default(),
        [0; 3],
        0,
        false,
    );
    rig.works = work_rows(&w, None, board);
    rig.redraw();
    let drawn = rig.drawn();
    assert_eq!(drawn.works.len(), 1);
    assert!(!drawn.works[0].enabled && drawn.works[0].ticked && drawn.works[0].words == "Raise the Lighthouse");
}

#[test]
fn stamp_at_is_the_one_persona_read_in_the_works_window() {
    // The window's holder takes its stamp from `Stamp::at` (one read), never `Stamp::now`.
    let src = include_str!("../works_game.rs");
    assert!(!src.contains("Stamp::now") && !src.contains("current_owner_pubkey"));
    let holder = include_str!("../works/holder.rs");
    assert!(holder.contains("Stamp::at(seat)"));
}
