//! Playtest 12-01 (P3, owner "Two-block bed") — a joiner's bed on the server,
//! in both inventory modes, on the real hosted server with a real client:
//! the client sends only the FOOT (the clicked cell); the server derives the
//! HEAD, refuses the whole bed when the head has no room (both cells sent
//! back), and a break of either half clears the pair and yields one bed.
use super::*;
use super::c3d_client_edit_tests::{joined_in, Joined};
use crate::action_identity::InventoryMode;
use crate::bed::{foot_meta, head_meta};
use crate::block::{AIR, BED, COBBLESTONE, STONE};
use crate::item::{Item, ItemStack};
use crate::meta::Facing;

const FOOT: [i32; 3] = [41, 80, 40];
const HEAD: [i32; 3] = [42, 80, 40];

fn beds(n: u8) -> ItemStack { ItemStack { item: Item::Block(BED), count: n } }

fn modes() -> [InventoryMode; 2] { [InventoryMode::Mirror, InventoryMode::Strict] }

impl Joined {
    /// The game loop's bed placement: the foot stamped by `placement_meta`
    /// (looking East), routed as any placement (typed in Strict, on the
    /// movement packet in Mirror), and both halves predicted in the client's
    /// world. The head is never sent.
    fn place_bed(&mut self, foot: [i32; 3], slot: usize) {
        self.place_bed_looking(foot, slot, glam::Vec3::X);
    }

    /// [`Self::place_bed`] looking `look` (the bed points that way).
    fn place_bed_looking(&mut self, foot: [i32; 3], slot: usize, look: glam::Vec3) {
        let meta = crate::placement_meta::placement_meta(BED, [0, 1, 0], look).expect("a bed stamps its meta");
        assert!(matches!(crate::bed::part(meta), crate::bed::BedPart::Foot(_)), "a foot");
        let change = protocol::BlockChange { x: foot[0], y: foot[1], z: foot[2], new_block: BED, meta };
        let old = (self.world.get_block(foot[0], foot[1], foot[2]), self.world.meta_at(foot[0], foot[1], foot[2]));
        let held = self.inv.slot(slot).map(|s| s.item.clone());
        match crate::strict_edits::route_place(Some(&mut self.rc), &mut self.ui, &mut self.inv, &mut self.armour, &mut self.offhand, slot, false, change.clone(), old, &self.reg).expect("reserved and sent") {
            crate::strict_edits::Routed::Typed(placed) => assert_eq!(placed, Some(BED)),
            crate::strict_edits::Routed::Legacy => {
                self.inv.take_placeable_from_hotbar(slot);
                let (kind, id) = crate::inventory::item_to_ref(held.as_ref().unwrap()).to_wire();
                self.rc.send_input(&protocol::InputPacket { health: 20.0, block_changes: vec![change], edit_hands: vec![(slot as u8 | protocol::EDIT_HAND_PLACEMENT, kind, id, crate::hands::Hand::Main)], ..Default::default() });
            }
        }
        let head = crate::bed::placed_head(foot, meta).expect("a foot has a head");
        for (c, m) in [(foot, meta), (head, head_meta(crate::meta::facing(meta)))] {
            self.world.place_player_block(c[0], c[1], c[2], BED);
            self.world.set_meta((c[0], c[1], c[2]), m);
        }
    }

    /// The game loop's break of a bed half: the primary sent (mined), the
    /// pair cleared in the client's own world.
    fn break_bed(&mut self, cell: [i32; 3], slot: usize) {
        let old = (self.world.get_block(cell[0], cell[1], cell[2]), self.world.meta_at(cell[0], cell[1], cell[2]));
        let pair = crate::two_cell::companion(&self.world, cell).expect("a whole bed");
        let change = protocol::BlockChange { x: cell[0], y: cell[1], z: cell[2], new_block: AIR, meta: 0 };
        match crate::strict_edits::route_break(Some(&mut self.rc), &mut self.ui, &mut self.inv, &mut self.armour, &mut self.offhand, slot, change.clone(), old, &self.reg).expect("reserved and sent") {
            crate::strict_edits::Routed::Typed(_) => {}
            crate::strict_edits::Routed::Legacy => {
                let mined = protocol::MinedBlock { x: cell[0], y: cell[1], z: cell[2], tool: protocol::WireItem::None };
                let (kind, id) = self.inv.slot(slot).map_or(protocol::ItemRef::Empty.to_wire(), |s| crate::inventory::item_to_ref(&s.item).to_wire());
                self.rc.send_input(&protocol::InputPacket { health: 20.0, block_changes: vec![change], edit_hands: vec![(slot as u8, kind, id, crate::hands::Hand::Main)], mined: vec![mined], ..Default::default() });
            }
        }
        for c in [cell, pair] {
            self.world.set_block(c[0], c[1], c[2], AIR);
            self.world.set_meta((c[0], c[1], c[2]), 0);
        }
    }

    /// Beds in the server's copy of the joiner's window, and on its ground.
    fn server_beds(&self) -> (u32, u32) {
        let held = self.sp().inventory.slots_iter().flatten().filter(|s| s.item == Item::Block(BED)).map(|s| u32::from(s.count)).sum();
        let ground = self.hs.server.ecs.query::<&crate::entity::ItemEntity>().iter().filter(|(_, e)| e.stack.item == Item::Block(BED)).map(|(_, e)| u32::from(e.stack.count)).sum();
        (held, ground)
    }

    /// Pump until served, then the inputs that acknowledge what the client applied, and the
    /// server's waiting window events applied through that boundary (a Mirror yield is a grant).
    fn settle(&mut self) {
        for _ in 0..4 { self.pump(); }
        for _ in 0..3 {
            self.rc.send_input(&protocol::InputPacket { health: 20.0, ..Default::default() });
            self.pump();
        }
        let _ = self.server_digest();
        assert!(!self.hs.disconnected[self.i], "never torn down");
    }
}

/// A joiner's bed reaches the server whole: the foot it sent, the head the
/// server derived pointing the same way, ONE bed taken on both copies.
#[test]
fn a_joiners_bed_stands_whole_on_the_server_in_both_modes() {
    for mode in modes() {
        let mut j = joined_in(&format!("bed-place-{mode:?}"), &[(0, beds(2))], false, mode);
        j.place_bed(FOOT, 0);
        j.settle();
        assert_eq!(j.server_cell(FOOT), (BED, foot_meta(Facing::East)), "{mode:?}: the foot");
        assert_eq!(j.server_cell(HEAD), (BED, head_meta(Facing::East)), "{mode:?}: the server derived the head");
        assert!(j.hs.server.world.is_placed(HEAD[0], HEAD[1], HEAD[2]), "{mode:?}: the head is player-placed");
        assert_eq!(j.client_cell(HEAD), (BED, head_meta(Facing::East)), "{mode:?}: the client's head stands");
        assert_eq!(j.server_beds(), (1, 0), "{mode:?}: one bed taken from the server's copy");
        assert_eq!(j.held(&Item::Block(BED)), 1, "{mode:?}: and from the client's");
        if mode == InventoryMode::Strict {
            j.assert_honest("bed place");
        }
    }
}

/// No room for the head on the server (the client did not know): the whole
/// bed is refused, both cells come back to the client, nothing is taken.
#[test]
fn a_joiners_bed_with_no_room_on_the_server_is_refused_whole() {
    for mode in modes() {
        let mut j = joined_in(&format!("bed-room-{mode:?}"), &[(0, beds(2))], false, mode);
        j.hs.server.world.set_block(HEAD[0], HEAD[1], HEAD[2], STONE);
        j.place_bed(FOOT, 0);
        j.settle();
        assert_eq!(j.server_cell(FOOT).0, AIR, "{mode:?}: no foot on the server");
        assert_eq!(j.server_cell(HEAD).0, STONE, "{mode:?}: the head cell untouched");
        assert_eq!(j.client_cell(FOOT).0, AIR, "{mode:?}: the client's foot sent back");
        assert_eq!(j.client_cell(HEAD).0, STONE, "{mode:?}: the client's predicted head sent back");
        assert_eq!(j.server_beds(), (2, 0), "{mode:?}: nothing taken from the server's copy");
        // S11b G3a (item 4) — and the client has its bed back: a paid Mirror placement is refunded.
        assert_eq!(j.held(&Item::Block(BED)), 2, "{mode:?}: the client's bed comes back");
    }
}

/// A whole bed standing on the server and in the client's world (another player placed it), its foot at
/// `foot` pointing `f`, placed by nobody in particular.
fn stand_bed(j: &mut Joined, foot: [i32; 3], f: Facing) -> [i32; 3] {
    let head = crate::bed::placed_head(foot, foot_meta(f)).expect("a foot has a head");
    for (c, m) in [(foot, foot_meta(f)), (head, head_meta(f))] {
        j.hs.server.world.place_player_block(c[0], c[1], c[2], BED);
        j.hs.server.world.set_meta((c[0], c[1], c[2]), m);
        j.world.place_player_block(c[0], c[1], c[2], BED);
        j.world.set_meta((c[0], c[1], c[2]), m);
    }
    head
}

/// S11b G3a (item 2, Mirror split) — two players choose the same foot cell from different directions: the
/// first bed stands whole; the second placement reaches the server after it (its client had not heard) and is
/// refused, never re-facing the first bed's foot. The second bed comes back to its client, both its cells are
/// sent back, and breaking the bed that stands yields exactly one bed.
#[test]
fn a_second_bed_onto_a_bed_half_is_refused_and_refunded() {
    for mode in modes() {
        let mut j = joined_in(&format!("bed-second-{mode:?}"), &[(0, beds(1))], false, mode);
        // The first player's bed: foot at FOOT, pointing North; this client has not heard of it.
        let north = stand_bed(&mut j, FOOT, Facing::North);
        for c in [FOOT, north] {
            j.world.set_block(c[0], c[1], c[2], AIR);
            j.world.set_meta((c[0], c[1], c[2]), 0);
        }
        j.place_bed_looking(FOOT, 0, glam::Vec3::X);
        assert_eq!(j.held(&Item::Block(BED)), 0, "{mode:?}: the client took its bed");
        j.settle();
        assert_eq!(j.server_cell(FOOT), (BED, foot_meta(Facing::North)), "{mode:?}: the first bed's foot is untouched");
        assert_eq!(j.server_cell(north), (BED, head_meta(Facing::North)), "{mode:?}: and its head");
        assert_eq!(j.server_cell(HEAD).0, AIR, "{mode:?}: no head for the second bed");
        assert_eq!(j.client_cell(FOOT), (BED, foot_meta(Facing::North)), "{mode:?}: the client is told the first bed's foot");
        assert_eq!(j.client_cell(HEAD).0, AIR, "{mode:?}: and its predicted head is sent back");
        assert_eq!(j.server_beds(), (1, 0), "{mode:?}: nothing taken from the server's copy");
        assert_eq!(j.held(&Item::Block(BED)), 1, "{mode:?}: the second bed comes back to its client");
        // Breaking the bed that stands yields exactly one bed.
        j.world.set_block(north[0], north[1], north[2], BED);
        j.world.set_meta((north[0], north[1], north[2]), head_meta(Facing::North));
        j.break_bed(FOOT, 1);
        j.settle();
        for c in [FOOT, north] {
            assert_eq!(j.server_cell(c).0, AIR, "{mode:?}: both halves gone ({c:?})");
        }
        let (held, ground) = j.server_beds();
        assert_eq!(held + ground, 2, "{mode:?}: the refunded bed and one bed from the break");
    }
}

/// S11b G3a (item 3, plot boundary) — a bed whose foot stands in a Plot another player owns and whose head
/// stands outside it: a joiner who may not build in that Plot breaks the head, outside, and is refused in
/// both modes (breaking the head would clear the protected foot). Both halves stand, on the server and the
/// client.
#[test]
fn breaking_a_bed_half_outside_a_plot_is_refused_when_the_other_half_is_inside() {
    for mode in modes() {
        let mut j = joined_in(&format!("bed-plot-{mode:?}"), &[(0, beds(1))], false, mode);
        let head = stand_bed(&mut j, FOOT, Facing::East);
        assert_eq!(head, HEAD);
        // The Plot's east edge is the foot's column (x 41); the head (x 42) is outside it.
        crate::plot::register_claim(&mut j.hs.server.world.plots, crate::plot::PlotOwner::Npub("npub1owner".into()), FOOT[0] - crate::plot::PLOT_HALF_EXTENT, 80, FOOT[2]);
        let plots = &j.hs.server.world.plots;
        assert!(crate::plot::is_in_foreign_plot_for_npub(plots, FOOT[0], FOOT[2], None), "the foot is in the Plot");
        assert!(!crate::plot::is_in_foreign_plot_for_npub(plots, HEAD[0], HEAD[2], None), "the head is not");
        j.break_bed(HEAD, 1);
        j.settle();
        assert_eq!(j.server_cell(FOOT), (BED, foot_meta(Facing::East)), "{mode:?}: the protected foot stands");
        assert_eq!(j.server_cell(HEAD), (BED, head_meta(Facing::East)), "{mode:?}: and the head");
        assert_eq!(j.client_cell(FOOT).0, BED, "{mode:?}: both come back to the client");
        assert_eq!(j.client_cell(HEAD).0, BED, "{mode:?}: both come back to the client");
        assert_eq!(j.server_beds(), (1, 0), "{mode:?}: no bed yielded");
    }
}

/// Breaking either half clears both on the server and yields ONE bed.
#[test]
fn breaking_either_half_of_a_joiners_bed_clears_both_and_yields_one_bed() {
    for mode in modes() {
        for (which, cell) in [("head", HEAD), ("foot", FOOT)] {
            let mut j = joined_in(&format!("bed-break-{which}-{mode:?}"), &[(0, beds(1))], false, mode);
            j.place_bed(FOOT, 0);
            j.settle();
            assert_eq!(j.server_beds(), (0, 0));
            j.break_bed(cell, 1);
            j.settle();
            for c in [FOOT, HEAD] {
                assert_eq!(j.server_cell(c).0, AIR, "{mode:?}/{which}: both halves gone ({c:?})");
                assert_eq!(j.client_cell(c).0, AIR, "{mode:?}/{which}: and on the client ({c:?})");
            }
            let (held, ground) = j.server_beds();
            assert_eq!(held + ground, 1, "{mode:?}/{which}: exactly one bed back");
            if mode == InventoryMode::Strict {
                j.assert_honest("bed break");
            }
        }
    }
}

/// A Strict bed placement takes two edit credits (two cells), as a door's
/// does: after three placements in one tick it waits for the next.
#[test]
fn a_strict_bed_placement_waits_for_two_edit_credits() {
    let cobble = ItemStack { item: Item::Block(COBBLESTONE), count: 8 };
    let mut j = joined_in("bed-credits", &[(0, beds(1)), (1, cobble)], false, InventoryMode::Strict);
    for c in super::c3d_client_edit_tests::CELLS { j.place(c, 1); }
    j.place_bed([43, 80, 43], 0);
    j.hs.tick();
    assert!(super::c3d_client_edit_tests::CELLS.iter().all(|c| j.server_cell(*c).0 == COBBLESTONE), "three placements served");
    assert_eq!(j.server_cell([43, 80, 43]).0, AIR, "the bed waits: one credit is left, it needs two");
    j.hs.tick();
    assert_eq!((j.server_cell([43, 80, 43]).0, j.server_cell([44, 80, 43]).0), (BED, BED), "both halves next tick");
    j.assert_honest("bed after placements");
}
