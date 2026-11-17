//! Tier 3 S2 step B3 — the guest rule for breaking and harvesting (T §7.5, J24): "Inside a place, in
//! Survival, a guest may place blocks but may not break, harvest, blast or burn a block another
//! player placed; people of the place may." Blasts and fire are B2's (`places_blasts.rs`); this file
//! is the hands: a joiner's edit on a real `HostedServer` and `RemoteClient` (Mirror here, Strict in
//! `hosted_server/c3d_places_tests.rs`), the pure decision a local seat's arms ask, a piston, a fall
//! and a Plan stamp. The transformations are in `use_edits/author.rs`; the local seat's own arms are
//! the GPU harness's (`game_harness_a_guest_seat_cannot_break_a_members_block`).
//!
//! "A person of the place" is the founder, who has a member row from the day the Hearth is placed
//! (S1); "a guest" is any other key. Kept credit (`note_cleared`, `forget_cells`) is step B4's.

use super::places::{host, lived_days, place_hearth, FOUNDER};
use super::places_joined::{cell_beside, edit, founded_by_the_host, npub, rig, wire};
use crate::authorship::AuthorKey;
use crate::block;
use crate::hosted_server::{EditRefusal, HostedServer};
use crate::places::protect::guest_may_not_break;
use crate::places::state::{Cell, Member};
use crate::protocol;

const GUEST: AuthorKey = AuthorKey::Local(1);

fn verdict(hs: &HostedServer, slot: usize, change: &protocol::BlockChange) -> Result<(), EditRefusal> {
    hs.validate_block_edit(slot, change, protocol::ItemRef::Empty.to_wire(), 0)
}

fn built(hs: &mut HostedServer, cell: Cell, b: block::BlockId, who: &AuthorKey) {
    hs.server.world.place_player_block_as(cell.0, cell.1, cell.2, b, Some(who));
}

fn at(hs: &HostedServer, cell: Cell) -> block::BlockId {
    hs.server.world.get_block(cell.0, cell.1, cell.2)
}

/// A joiner (Mirror) who is a guest of the founder's place cannot break, harvest or build over a block
/// another player placed there, whoever that was; it may place, break its own block and break a natural
/// one; the founder's own seat and a member (here the joiner once given a row) may; Creative and a
/// world with no Place change nothing. A refused edit is sent back and leaves the block and its author.
#[test]
fn a_guest_joiner_cannot_break_a_members_block_in_a_place() {
    let (_g, mut hs, mut j, slot) = rig("guest-rule", true);
    let me = AuthorKey::Npub(npub());
    let other_guest = AuthorKey::Npub("npub1someoneelse".into());
    let members = cell_beside(&hs, slot, 0, 0, 2);
    let crop = cell_beside(&hs, slot, 1, 0, 2);
    let others = cell_beside(&hs, slot, -1, 0, 2);
    let mine = cell_beside(&hs, slot, 0, 0, -2);
    let natural = cell_beside(&hs, slot, -1, 0, -2);
    let empty = cell_beside(&hs, slot, 1, 0, -2);
    built(&mut hs, members, block::STONE, &AuthorKey::Local(0));
    built(&mut hs, (crop.0, crop.1 - 1, crop.2), block::TILLED_SOIL, &AuthorKey::Local(0));
    built(&mut hs, crop, block::WHEAT_STAGE_3, &AuthorKey::Local(0));
    built(&mut hs, others, block::STONE, &other_guest);
    built(&mut hs, mine, block::STONE, &me);
    hs.server.world.set_block(natural.0, natural.1, natural.2, block::STONE);

    // No Place yet: nothing is protected (the control for what follows).
    assert_eq!(verdict(&hs, slot, &edit(members, block::AIR)), Ok(()), "outside a place a member's block is not protected");

    let hearth = cell_beside(&hs, slot, 3, 0, 0);
    founded_by_the_host(&mut hs, hearth);
    j.changes_seen.clear();
    let harvest = edit(crop, block::TILLED_SOIL);
    for (what, change) in [
        ("a member's block", edit(members, block::AIR)),
        ("a member's crop (a harvest)", harvest.clone()),
        ("another guest's block", edit(others, block::AIR)),
        ("a member's block built over", edit(members, block::DIRT)),
    ] {
        assert_eq!(verdict(&hs, slot, &change), Err(EditRefusal::SomeoneElsesBuild), "{what}");
    }
    let before = (at(&hs, members), hs.server.world.author_at(members.0, members.1, members.2).cloned());
    wire(&mut j, &mut hs, edit(members, block::AIR));
    wire(&mut j, &mut hs, harvest);
    wire(&mut j, &mut hs, edit(others, block::AIR));
    assert_eq!((at(&hs, members), hs.server.world.author_at(members.0, members.1, members.2).cloned()), before, "the block stands, its author kept");
    assert_eq!(at(&hs, crop), block::WHEAT_STAGE_3, "the crop is not harvested");
    assert_eq!(at(&hs, others), block::STONE, "nor is another guest's block taken");
    for cell in [members, crop, others] {
        assert!(
            j.changes_seen.iter().any(|c| (c.x, c.y, c.z) == cell && c.new_block != block::AIR && c.new_block != block::TILLED_SOIL),
            "the refused edit at {cell:?} is sent back ({:?})",
            j.changes_seen
        );
    }

    // What a guest may still do: break its own block and a natural one, and place.
    assert_eq!(verdict(&hs, slot, &edit(mine, block::AIR)), Ok(()), "its own block");
    assert_eq!(verdict(&hs, slot, &edit(natural, block::AIR)), Ok(()), "a natural block");
    assert_eq!(verdict(&hs, slot, &edit(empty, block::STONE)), Ok(()), "a placement");
    wire(&mut j, &mut hs, edit(mine, block::AIR));
    assert_eq!(at(&hs, mine), block::AIR, "its own block is gone");
    wire(&mut j, &mut hs, edit(empty, block::STONE));
    assert_eq!(at(&hs, empty), block::STONE, "the placement landed");
    assert_eq!(hs.server.world.author_at(empty.0, empty.1, empty.2), Some(&me), "and is the guest's");
    // A block it placed is still its own to break (the sentence says "another player placed").
    assert_eq!(verdict(&hs, slot, &edit(empty, block::AIR)), Ok(()));

    // Creative bypasses it, as it does Commons protection.
    hs.server.set_play_mode(crate::play_mode::PlayMode::Creative);
    assert_eq!(verdict(&hs, slot, &edit(members, block::AIR)), Ok(()), "Creative");
    hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
    assert_eq!(verdict(&hs, slot, &edit(members, block::AIR)), Err(EditRefusal::SomeoneElsesBuild));

    // A member of the place may, whoever placed the block: give the joiner a row.
    let key = super::places_joined::key_of(members);
    lived_days(&mut hs.server.world, 4);
    let today = hs.server.world.use_record.lived_day();
    hs.server.world.places.places.get_mut(&key).unwrap().members.insert(
        me.clone(),
        Member { joined_seq: 1, joined_lived_day: today, last_name: String::new() },
    );
    assert_eq!(verdict(&hs, slot, &edit(members, block::AIR)), Ok(()), "a member");
    assert_eq!(verdict(&hs, slot, &edit(others, block::AIR)), Ok(()), "a member, another guest's block");
    wire(&mut j, &mut hs, edit(members, block::AIR));
    assert_eq!(at(&hs, members), block::AIR, "the member's break lands");
    // In a world with no pace there is no place, so nothing is protected.
    hs.server.world.pace = 0;
    hs.server.world.places.places.get_mut(&key).unwrap().members.remove(&me);
    assert_eq!(verdict(&hs, slot, &edit(others, block::AIR)), Ok(()), "no pace, no place");
}

/// A joiner with no verified key is a guest of every place: it may not break an authored block either,
/// and the blocks it places carry no author (so they are free to anyone).
#[test]
fn a_keyless_joiner_cannot_break_an_authored_block_in_a_place() {
    let (_g, mut hs, _j, slot) = rig("guest-rule-keyless", false);
    let cell = cell_beside(&hs, slot, 0, 0, 2);
    let hearth = cell_beside(&hs, slot, 3, 0, 0);
    founded_by_the_host(&mut hs, hearth);
    built(&mut hs, cell, block::STONE, &AuthorKey::Local(0));
    assert_eq!(verdict(&hs, slot, &edit(cell, block::AIR)), Err(EditRefusal::SomeoneElsesBuild));
    let free = cell_beside(&hs, slot, 0, 0, -2);
    hs.server.world.set_block(free.0, free.1, free.2, block::STONE);
    assert_eq!(verdict(&hs, slot, &edit(free, block::AIR)), Ok(()), "a block no one is recorded as placing");
}

// ── The decision a local seat's arms ask (the GPU harness drives the arms themselves) ──────────────

/// The pure rule, for local seats (the founder is seat 0, a guest seat 1): true only for an authored
/// block in a place, in Survival, for someone not of it who is not its author. Every other row of
/// the table is the control for one of those conditions.
#[test]
fn guest_may_not_break_is_true_only_for_someone_elses_authored_block_in_a_place() {
    let mut h = host(2);
    let w = &mut h.server.world;
    place_hearth(w, (40, 64, 40), &FOUNDER).expect("a Place");
    let (theirs, mine, natural, outside) = ((44, 64, 40), (45, 64, 40), (46, 64, 40), (400, 64, 400));
    w.place_player_block_as(theirs.0, theirs.1, theirs.2, block::STONE, Some(&FOUNDER));
    w.place_player_block_as(mine.0, mine.1, mine.2, block::STONE, Some(&GUEST));
    w.set_block(natural.0, natural.1, natural.2, block::STONE);
    w.place_player_block_as(outside.0, outside.1, outside.2, block::STONE, Some(&FOUNDER));
    let ask = |w: &crate::world::World, cell: Cell, by: &AuthorKey| guest_may_not_break(w, cell, Some(by), false);
    assert!(ask(w, theirs, &GUEST), "a guest seat, the founder seat's block");
    assert!(!ask(w, theirs, &FOUNDER), "the founder seat");
    assert!(!ask(w, mine, &GUEST), "a guest's own block");
    assert!(!ask(w, mine, &FOUNDER), "and the founder may break it");
    assert!(!ask(w, natural, &GUEST), "a natural block");
    assert!(!ask(w, outside, &GUEST), "outside every place");
    assert!(!ask(w, (47, 64, 40), &GUEST), "air");
    assert!(!ask(w, (40, 64, 40), &GUEST), "the Hearth has its own rule (places_edit::judge)");
    assert!(guest_may_not_break(w, theirs, None, false), "a body with no standing key is a guest");
    assert!(!guest_may_not_break(w, theirs, Some(&GUEST), true), "Creative bypasses it");
    w.places.creative = true;
    assert!(!ask(w, theirs, &GUEST), "as does the world's own Creative flag");
    w.places.creative = false;
    // A member of the place may; becoming one is the member row, nothing else.
    let key = crate::places::state::PlaceKey::new(2, 2);
    w.places.places.get_mut(&key).unwrap().members.insert(
        GUEST,
        Member { joined_seq: 1, joined_lived_day: 1, last_name: String::new() },
    );
    assert!(!ask(w, theirs, &GUEST), "a member");
    w.places.places.get_mut(&key).unwrap().members.remove(&GUEST);
    w.pace = 0;
    assert!(!ask(w, theirs, &GUEST), "a world with no pace has no places");
}

// ── Pistons and falls carry the author ──────────────────────────────────────────────────────────────

/// A piston shoves an authored block and the author goes with it, as the placed bit does; sticky
/// retract pulls it back with it; a natural block stays natural; the guest rule reads the new cell.
#[test]
fn a_piston_moves_an_authored_block_with_its_author() {
    let mut h = host(2);
    let w = &mut h.server.world;
    place_hearth(w, (40, 64, 40), &FOUNDER).expect("a Place");
    w.set_block(45, 70, 45, block::STICKY_PISTON);
    w.set_meta((45, 70, 45), 5);
    w.place_player_block_as(46, 70, 45, block::STONE, Some(&FOUNDER));
    w.set_block(45, 70, 50, block::PISTON);
    w.set_meta((45, 70, 50), 5);
    w.set_block(46, 70, 50, block::STONE);

    crate::piston::extend(w, (45, 70, 45), 5);
    assert_eq!(w.get_block(47, 70, 45), block::STONE, "shoved one cell");
    assert!(w.is_placed(47, 70, 45));
    assert_eq!(w.author_at(47, 70, 45), Some(&FOUNDER), "with its author");
    assert_eq!(w.author_at(46, 70, 45), None, "the cell it left holds the head, nobody's");
    assert!(guest_may_not_break(w, (47, 70, 45), Some(&GUEST), false), "and its protection went with it");
    crate::piston::retract(w, (45, 70, 45), 5, true);
    assert_eq!(w.get_block(46, 70, 45), block::STONE, "a sticky piston pulls it back");
    assert_eq!(w.author_at(46, 70, 45), Some(&FOUNDER), "still its author's");
    assert_eq!(w.author_at(47, 70, 45), None);

    crate::piston::extend(w, (45, 70, 50), 5);
    assert_eq!(w.get_block(47, 70, 50), block::STONE);
    assert_eq!(w.author_at(47, 70, 50), None, "a natural block stays nobody's");
    assert!(!w.is_placed(47, 70, 50));
}

/// Sand a player placed falls and keeps its author (and its placed bit); gravel nobody placed falls
/// anonymous; the cell it fell out of keeps nothing. A stale entry at the landing cell is not inherited.
#[test]
fn a_falling_block_keeps_its_author_in_a_place() {
    let mut h = host(2);
    let w = &mut h.server.world;
    place_hearth(w, (40, 64, 40), &FOUNDER).expect("a Place");
    for x in 44..=46 {
        w.set_block(x, 63, 44, block::STONE);
    }
    w.place_player_block_as(44, 65, 44, block::SAND, Some(&FOUNDER));
    w.set_block(45, 65, 44, block::GRAVEL);
    // A stale author entry on the landing cell of the third column, left by a block since taken away.
    w.set_placed(46, 64, 44, true);
    w.authors.set(crate::authorship::chunk_of(46, 64, 44), crate::authorship::cell_of(46, 64, 44), Some(&GUEST));
    w.place_player_block_as(46, 65, 44, block::SAND, Some(&FOUNDER));
    let reg = crate::block::BlockRegistry::new();
    let mut water = crate::water::WaterSystem::new();
    let changes = crate::falling_blocks::tick_falling_blocks(w, &reg, &mut water, &[glam::Vec3::new(45.0, 64.0, 44.0)], 15);
    assert!(!changes.is_empty());
    assert_eq!(w.get_block(44, 64, 44), block::SAND, "it fell");
    assert!(w.is_placed(44, 64, 44));
    assert_eq!(w.author_at(44, 64, 44), Some(&FOUNDER), "and is still the founder's");
    assert_eq!(w.author_at(44, 65, 44), None, "the cell it left holds nothing");
    assert!(guest_may_not_break(w, (44, 64, 44), Some(&GUEST), false), "a guest may not break it where it landed");
    assert_eq!(w.get_block(45, 64, 44), block::GRAVEL);
    assert_eq!(w.author_at(45, 64, 44), None, "natural gravel falls anonymous");
    assert_eq!(w.author_at(46, 64, 44), Some(&FOUNDER), "and the landing cell's stale entry is replaced by the block's own author");
}

// ── The Plan stamp ──────────────────────────────────────────────────────────────────────────────────

/// A Plan's stamp skips a cell holding a block another player placed in a place unless the build's
/// starter is that block's author, the founder or a member; a natural cell and the starter's own are
/// stamped. A skipped cell costs nothing and its item comes back with the leftovers.
#[test]
fn a_plan_stamp_skips_a_guest_protected_cell_as_it_skips_a_commons_one() {
    use crate::plan::{tick_build_reporting, ConstructionAnchorData, PlanData};
    let anchor: Cell = (60, 63, 60);
    let run = |starter: AuthorKey| {
        let mut h = host(2);
        let w = &mut h.server.world;
        place_hearth(w, (70, 64, 70), &FOUNDER).expect("a Place");
        w.place_player_block_as(60, 64, 60, block::OAK_PLANKS, Some(&FOUNDER));
        w.place_player_block_as(62, 64, 62, block::OAK_PLANKS, Some(&GUEST));
        w.set_block(61, 64, 61, block::OAK_PLANKS);
        let data = ConstructionAnchorData {
            plan: PlanData::debug_3x3_stone(),
            rotations: 0,
            anchor,
            placed_index: 0,
            locked_materials: vec![crate::item::ItemStack::new_block(block::STONE, 9)],
            is_creative_build: false,
            pace_divider: 1,
            pace_counter: 0,
            builder_credit: None,
        };
        w.construction_anchors.insert(anchor, data);
        w.authors.set_starter(anchor, Some(&starter));
        let (mut placed, mut skipped) = (0, 0);
        for _ in 0..14 {
            let step = tick_build_reporting(w, anchor);
            placed += step.placed.len();
            skipped += step.skipped.len();
        }
        let left: u32 = w.construction_anchors.get(&anchor).map_or(0, |a| {
            a.locked_materials.iter().filter(|s| matches!(s.item, crate::item::Item::Block(b) if b == block::STONE)).map(|s| u32::from(s.count)).sum()
        });
        (h, placed, skipped, left)
    };

    // A guest's Plan: the founder's planks are skipped, its own and the natural planks are stamped over.
    let (h, placed, skipped, left) = run(GUEST);
    let w = &h.server.world;
    assert_eq!(w.get_block(60, 64, 60), block::OAK_PLANKS, "the founder's block stands");
    assert_eq!(w.author_at(60, 64, 60), Some(&FOUNDER));
    assert_eq!(w.get_block(62, 64, 62), block::STONE, "its own block is stamped over");
    assert_eq!(w.get_block(61, 64, 61), block::STONE, "a natural one too");
    assert_eq!((placed, skipped), (8, 1), "one cell skipped");
    assert_eq!(left, 1, "and it cost nothing: its stone is still locked for the leftovers");

    // The founder's Plan stamps over everything.
    let (h, placed, skipped, _) = run(FOUNDER);
    assert_eq!((placed, skipped), (9, 0));
    assert_eq!(h.server.world.get_block(60, 64, 60), block::STONE);
}
