//! Tier 3 S3 step C5a (T §11.3) — the free claim on the wire, Mirror, the server's judge. A real
//! `HostedServer` over the in-process transport (the `use_edits.rs` rig): each edit is sent with its claim
//! (`InputPacket.edit_free`), and the server decides alone. The rules pinned here:
//! - claimed free where the cell is free: free (nothing taken from the copy, the free bit set, no Built row);
//! - claimed paid where the cell is free: accepted as paid (taken, no bit, a row);
//! - claimed free where it is not (a slipped Place, a block outside every class, open land, a `--no-lend`
//!   process): refused as `NotFree`, the real block sent back, nothing taken, never converted to paid;
//! - a claim of `true` on a break or a use is ignored;
//! - a door's top takes its bottom half's bit; an off-hand placement is free in the off-hand;
//! - an input whose claims are not as many as its edits is malformed: every edit refused, uses included.
//!
//! The real client half (the claim captured at prediction, kept through trimming) is
//! `hosted_server/c5_claim_tests.rs`.

use super::{mat, Rig, ABOVE};
use crate::authorship::AuthorKey;
use crate::block;
use crate::hands::Hand;
use crate::item::{Item, ItemStack, MaterialId};
use crate::places::state::{PlaceKey, RungState, FULL};
use crate::protocol::{BlockChange, EditHand};
use crate::use_edits::UseKind;

const PK: [u8; 32] = [0x45; 32];

fn me() -> AuthorKey {
    AuthorKey::Npub(crate::hosted_server::pubkey_to_npub(&nostr::Keys::new(nostr::SecretKey::from_slice(&PK).unwrap()).public_key().to_bytes()))
}

fn key() -> PlaceKey {
    PlaceKey::new(2, 2)
}

/// A Survival dedicated server with a pace and a Place founded beside the joiner whose Food, Wood and
/// Stone rungs are plentiful (Iron is not), and the joiner a verified guest of it, so a paid placement
/// makes its Built row and a free one does not.
fn rig(tag: &str) -> Rig {
    let mut rig = Rig::dedicated(tag);
    rig.hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
    rig.sp().verified_pubkey = Some(nostr::Keys::new(nostr::SecretKey::from_slice(&PK).unwrap()).public_key().to_bytes());
    let w = rig.world();
    w.pace = 2;
    super::super::places::place_hearth(w, (44, 80, 40), &super::super::places::FOUNDER).expect("a Place");
    let p = w.places.places.get_mut(&key()).expect("the Place");
    p.life_known = true;
    p.life = 1000;
    for r in 0..3 {
        p.rungs[r] = RungState { progress: FULL, plentiful: true };
    }
    rig
}

/// Wood runs short: the next placement of a Wood block is paid.
fn wood_slips(rig: &mut Rig) {
    let p = rig.world().places.places.get_mut(&key()).expect("the Place");
    p.rungs[crate::places::state::Rung::Wood.index()] = RungState { progress: 0, plentiful: false };
}

fn planks(cell: [i32; 3]) -> BlockChange {
    BlockChange { x: cell[0], y: cell[1], z: cell[2], new_block: block::OAK_PLANKS, meta: 0 }
}

fn hand_of(rig: &Rig) -> EditHand {
    let (slot, (kind, id)) = rig.hand_now();
    (slot as u8, kind, id, Hand::Main)
}

fn free(rig: &mut Rig, cell: [i32; 3]) -> bool {
    rig.world().is_free_cell(cell[0], cell[1], cell[2])
}

/// The Built rows the joiner's placements made in the Place: how many cells it has seen.
fn built_cells(rig: &mut Rig) -> usize {
    rig.world().places.places[&key()]
        .pending
        .values()
        .map(|row| row.seen.len(crate::places::standing::DeedKind::Built))
        .sum()
}

fn units_of(rig: &Rig, item: &Item) -> u32 {
    rig.hs.server.players[rig.c.slot].inventory.slots_iter().flatten().filter(|s| &s.item == item).map(|s| u32::from(s.count)).sum()
}

/// Claimed free where the cell is free: free. The copy keeps its block (the client, which took nothing,
/// and the shadow agree), the cell carries the bit, and no Built row is made.
#[test]
fn a_claimed_free_placement_where_the_cell_is_free_is_free_and_takes_nothing_from_the_copy() {
    let mut rig = rig("claim-free");
    let wood = Item::Block(block::OAK_PLANKS);
    rig.give(0, wood.clone(), 8);
    let hand = hand_of(&rig);
    rig.send_input_claims(vec![planks(ABOVE)], vec![hand], vec![], vec![true]);
    rig.tick();
    assert_eq!(rig.block(ABOVE), block::OAK_PLANKS, "placed");
    assert!(free(&mut rig, ABOVE), "free: the bit is set");
    assert!(rig.world().is_placed(ABOVE[0], ABOVE[1], ABOVE[2]), "and still a placed block");
    assert_eq!(units_of(&rig, &wood), 8, "the copy took nothing");
    rig.assert_lockstep("a free placement");
    assert_eq!((rig.tally().matched, rig.tally().mismatched), (1, 0), "judged as the held block, once");
    assert_eq!(built_cells(&mut rig), 0, "no Built row for a free block");
    assert!(rig.c.changes.iter().all(|b| [b.x, b.y, b.z] != ABOVE || b.new_block == block::OAK_PLANKS), "nothing sent back");
}

/// Claimed paid where the cell is free: accepted as a paid placement. The client took one, so does the
/// copy; the cell gets no bit and its Built row is made.
#[test]
fn a_paid_claim_where_the_cell_is_free_is_accepted_as_paid() {
    let mut rig = rig("claim-paid");
    let wood = Item::Block(block::OAK_PLANKS);
    rig.give(0, wood.clone(), 8);
    // The client's own take (it believed the place short of Wood).
    assert!(rig.c.inv.take_placeable_from_hotbar(0).is_some());
    let hand = hand_of(&rig);
    rig.send_input_claims(vec![planks(ABOVE)], vec![hand], vec![], vec![false]);
    rig.tick();
    assert_eq!(rig.block(ABOVE), block::OAK_PLANKS, "placed");
    assert!(!free(&mut rig, ABOVE), "paid: no bit");
    assert_eq!(units_of(&rig, &wood), 7, "the copy took one, as the client did");
    rig.assert_lockstep("a paid placement in a free place");
    assert_eq!(built_cells(&mut rig), 1, "a paid block makes its Built row");
}

/// Claimed free where the server finds it is not: refused as `NotFree`, the real block sent back, nothing
/// taken from the copy, no row; never converted to paid. A slipped Place, a block outside every class, a
/// class that is not plentiful and open land are each one.
#[test]
fn a_free_claim_the_server_finds_stale_is_refused_and_never_converted_to_paid() {
    for case in ["slipped", "no class", "short class", "open land"] {
        let mut rig = rig(&format!("claim-stale-{}", case.replace(' ', "-")));
        let (cell, new_block) = match case {
            "slipped" => {
                wood_slips(&mut rig);
                (ABOVE, block::OAK_PLANKS)
            }
            "no class" => (ABOVE, block::GLASS),
            "short class" => (ABOVE, block::IRON_BLOCK),
            // Column (3, 2) is open land: the Place stands at key (2, 2) and is 9 x 9, so pick a cell far off.
            _ => ([200, 80, 200], block::OAK_PLANKS),
        };
        if case == "open land" {
            // The joiner must still be able to reach the cell, so judge it through the verdict: the claim
            // is refused before anything about reach, which is exactly the order under test.
            let verdict = rig.hs.judge_free_claim(&BlockChange { x: cell[0], y: cell[1], z: cell[2], new_block, meta: 0 }, true, true, None, (0, 0));
            assert_eq!(verdict, Err(crate::hosted_server::EditRefusal::NotFree), "{case}: judged not free");
            continue;
        }
        let item = Item::Block(new_block);
        rig.give(0, item.clone(), 8);
        let hand = hand_of(&rig);
        let change = BlockChange { x: cell[0], y: cell[1], z: cell[2], new_block, meta: 0 };
        let verdict = rig.hs.judge_free_claim(&change, true, true, None, (hand.1, hand.2));
        assert_eq!(verdict, Err(crate::hosted_server::EditRefusal::NotFree), "{case}: judged not free");
        rig.send_input_claims(vec![change], vec![hand], vec![], vec![true]);
        rig.tick();
        assert_eq!(rig.block(cell), block::AIR, "{case}: refused, nothing placed");
        assert!(!free(&mut rig, cell), "{case}: and no bit");
        assert_eq!(units_of(&rig, &item), 8, "{case}: nothing taken from the copy (the client took nothing either)");
        rig.assert_lockstep(case);
        assert_eq!((rig.tally().matched, rig.tally().mismatched, rig.tally().unchecked), (0, 0, 0), "{case}: never classified: it is not converted to a paid placement");
        assert_eq!(built_cells(&mut rig), 0, "{case}: no Built row");
        assert!(
            rig.c.changes.iter().any(|b| [b.x, b.y, b.z] == cell && b.new_block == block::AIR),
            "{case}: the real block is sent back: {:?}",
            rig.c.changes,
        );
    }
}

/// The server reads the claim only for a placement: a `true` on a break or on a use is ignored (the edit is
/// judged as it always was, never refused for the claim). Placed paid first so the break has a block.
#[test]
fn a_true_claim_on_a_break_or_a_use_is_ignored() {
    let mut harvest = rig("claim-ignored-harvest");
    use crate::protocol::{InputPacket, MinedBlock, WireItem};
    use crate::transport::ClientTransport;
    harvest.set(ABOVE, block::WHEAT_STAGE_3);
    harvest.c.input_seq += 1;
    let sp = &harvest.hs.server.players[harvest.c.slot];
    let [x, y, z] = ABOVE;
    let packet = InputPacket {
        tick: harvest.c.input_seq,
        x: sp.player.pos.x,
        y: sp.player.pos.y,
        z: sp.player.pos.z,
        health: 20.0,
        block_changes: vec![BlockChange::with_meta(x, y, z, block::TILLED_SOIL, 0)],
        mined: vec![MinedBlock { x, y, z, tool: WireItem::None }],
        edit_free: vec![true],
        ..Default::default()
    };
    harvest.c.transport.send_to_server(&crate::protocol::serialize_packet(crate::protocol::PacketType::ClientInput, &packet));
    harvest.tick();
    assert_eq!(harvest.block(ABOVE), block::TILLED_SOIL);
    assert!(harvest.c.inv.slots_iter().flatten().any(|stack| stack.item == mat(MaterialId::Wheat)));

    let mut rig = rig("claim-ignored-till");
    let soil = [x, y - 1, z];
    rig.set(soil, block::DIRT);
    rig.give(0, Item::Tool(crate::crafting::Tool::new(crate::crafting::ToolType::Hoe, crate::crafting::ToolMaterial::Stone)), 1);
    let (tag, edit, hand, _) = rig.make_use(UseKind::Till, soil, block::TILLED_SOIL, 0);
    rig.used_on = rig.next_tick();
    rig.send_input_claims(vec![edit], vec![hand], vec![tag], vec![true]);
    rig.tick();
    rig.assert_mirrored("tilling with a free claim", soil, block::TILLED_SOIL);
    assert!(rig.c.refused.is_empty());
    assert!(!free(&mut rig, soil));
}

/// A door is one claim: the bottom half carries it as an ordinary edit, its top (a `DoorUpper` use edit,
/// claim `false`) takes the bottom's provenance when it lands, so the two halves never differ. Free place
/// and paid place; the paid door's top is paid even though the place has since gone free (control).
#[test]
fn a_door_and_a_mirror_off_hand_placement_are_free_in_a_free_place() {
    let top = [ABOVE[0], ABOVE[1] + 1, ABOVE[2]];
    let door = Item::Block(block::OAK_DOOR);
    for claimed in [true, false] {
        let mut rig = rig(if claimed { "claim-door-free" } else { "claim-door-paid" });
        let what = if claimed { "a free door" } else { "a paid door" };
        rig.give(0, door.clone(), 3);
        if !claimed {
            assert!(rig.c.inv.take_placeable_from_hotbar(0).is_some(), "the client paid");
        }
        assert!(crate::places::free_here(rig.world(), (ABOVE[0], ABOVE[1], ABOVE[2]), block::OAK_DOOR), "{what}: a Wood door is free here");
        let hand = hand_of(&rig);
        let bottom = BlockChange { x: ABOVE[0], y: ABOVE[1], z: ABOVE[2], new_block: block::OAK_DOOR, meta: 0 };
        let upper = BlockChange { x: top[0], y: top[1], z: top[2], new_block: block::OAK_DOOR, meta: crate::use_edits::door_top_meta(0) };
        let tag = crate::use_edits::tag(UseKind::DoorUpper, top, 0, Hand::Main, None);
        // One input: the bottom with its claim, then the top (a use: claim false).
        rig.send_input_claims(vec![bottom, upper], vec![hand, hand], vec![tag], vec![claimed, false]);
        rig.tick();
        assert_eq!((rig.block(ABOVE), rig.block(top)), (block::OAK_DOOR, block::OAK_DOOR), "{what}: both halves landed");
        assert_eq!((free(&mut rig, ABOVE), free(&mut rig, top)), (claimed, claimed), "{what}: both halves carry the one bit");
        assert_eq!(units_of(&rig, &door), if claimed { 3 } else { 2 }, "{what}: the copy took the door once, or not at all");
        rig.assert_lockstep(what);
    }
    // The off-hand: a free placement from the off-hand takes nothing from it; a paid one takes one.
    for claimed in [true, false] {
        let mut rig = rig(if claimed { "claim-off-free" } else { "claim-off-paid" });
        let what = if claimed { "a free off-hand placement" } else { "a paid off-hand placement" };
        rig.sp().offhand = Some(ItemStack { item: Item::Block(block::OAK_PLANKS), count: 5 });
        // The off-hand item is the one placed: its wire pair is what the edit's hand names.
        let pair = crate::inventory::item_to_ref(&Item::Block(block::OAK_PLANKS)).to_wire();
        let off: EditHand = (rig.hand_now().0 as u8, pair.0, pair.1, Hand::Off);
        rig.send_input_claims(vec![planks(ABOVE)], vec![off], vec![], vec![claimed]);
        rig.tick();
        assert_eq!(rig.block(ABOVE), block::OAK_PLANKS, "{what}: placed");
        assert_eq!(free(&mut rig, ABOVE), claimed, "{what}: the bit follows the claim");
        let left = rig.sp().offhand.as_ref().map(|s| s.count);
        assert_eq!(left, Some(if claimed { 5 } else { 4 }), "{what}: the off-hand's count");
    }
}

/// `--no-lend` (BRIDGE): nothing is free in that process, so a joiner never claims free there and a claim
/// of true is refused as `NotFree` like any other.
#[test]
fn a_free_claim_in_a_no_lend_process_is_refused() {
    let mut rig = rig("claim-no-lend");
    let _no_lend = crate::hosted_server::NoLendForTest::on();
    let change = planks(ABOVE);
    assert_eq!(rig.hs.judge_free_claim(&change, true, true, None, (0, 0)), Err(crate::hosted_server::EditRefusal::NotFree));
    assert_eq!(rig.hs.judge_free_claim(&change, false, true, None, (0, 0)), Ok(false), "a paid claim is still accepted");
}

/// An input whose claims are not as many as its edits is malformed: every edit in it is refused and
/// sent back (a use among them told and undone), nothing is taken, and the edits queue behind nothing.
/// A list too short, too long and empty are each one; the same edits with their claims are the control.
#[test]
fn an_edit_free_length_mismatch_refuses_the_inputs_edits() {
    let cells = [ABOVE, [ABOVE[0], ABOVE[1], ABOVE[2] + 1], [ABOVE[0] - 1, ABOVE[1], ABOVE[2]]];
    let wood = Item::Block(block::OAK_PLANKS);
    for claims in [vec![true, false], vec![true, false, true, false], vec![]] {
        let mut rig = rig(&format!("claim-mismatch-{}", claims.len()));
        rig.give(0, wood.clone(), 8);
        rig.give(1, mat(MaterialId::Bucket), 2);
        let source = [ABOVE[0] + 1, ABOVE[1], ABOVE[2] + 1];
        rig.water_source(source);
        let hand = hand_of(&rig);
        // Three placements and, last, a bucket fill (a tagged use): four edits in all.
        rig.c.hot = 1;
        let (tag, fill, fill_hand, _) = rig.make_use(UseKind::BucketFill, source, block::AIR, 0);
        rig.c.hot = 0;
        let mut edits: Vec<BlockChange> = cells.iter().copied().map(planks).collect();
        edits.pop();
        edits.push(fill);
        let hands = vec![hand, hand, fill_hand];
        // Three edits sent; `claims` is not three long.
        assert_ne!(claims.len(), edits.len());
        rig.send_input_claims(edits, hands, vec![tag], claims.clone());
        rig.tick();
        let what = format!("{} claims for 3 edits", claims.len());
        for cell in [cells[0], cells[1]] {
            assert_eq!(rig.block(cell), block::AIR, "{what}: nothing placed at {cell:?}");
            assert!(
                rig.c.changes.iter().any(|b| [b.x, b.y, b.z] == cell && b.new_block == block::AIR),
                "{what}: the real block is sent back at {cell:?}",
            );
        }
        assert_eq!(rig.block(source), block::WATER, "{what}: the fill never happened");
        assert_eq!(rig.c.refused.len(), 1, "{what}: the use is refused, as for any refused edit");
        assert_eq!(rig.c.undone, 1, "{what}: and undone from the client's own record");
        assert_eq!(units_of(&rig, &wood), 8, "{what}: nothing taken");
        assert_eq!(built_cells(&mut rig), 0, "{what}: no row");
        // The control: the same three edits with three claims land as sent.
        let hand = hand_of(&rig);
        rig.send_input_claims(cells.iter().copied().map(planks).collect(), vec![hand; 3], vec![], vec![true, false, true]);
        rig.tick();
        assert_eq!(
            cells.iter().map(|&c| (rig.block(c), free(&mut rig, c))).collect::<Vec<_>>(),
            vec![(block::OAK_PLANKS, true), (block::OAK_PLANKS, false), (block::OAK_PLANKS, true)],
            "{what}: with a claim each, each lands as claimed",
        );
    }
}
