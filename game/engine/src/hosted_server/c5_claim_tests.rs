//! Tier 3 S3 step C5a (T §11.3) — the free claim on the wire, Mirror, on a REAL `RemoteClient` joined to
//! a real dedicated `HostedServer` (the `c3d_client_edit_tests` rig, in Mirror). The client half is the
//! game loop's placement arm as far as a test can drive it: the claim is decided once from the Place views
//! the client was told of (`places_client::free_placement`), the taker runs only for a paid placement
//! (`places_client::decide_then_take`, the function the arm itself calls), the edit is queued with its claim
//! (`PendingEdits::push_claimed`) and sent by the real `RemoteClient::send_input`. The arm's own glue is
//! not driven here (it needs a GPU: `test_game_harness`).
//!
//! The server's judge on raw inputs is `test_integration/use_edits/claim.rs`.
//!
//! Tier 3 S3 step C5b — the same rig in Strict. A Strict seat sends no edits on the movement packet: the
//! placement is ONE reserved typed `Edit` (`strict_edits::route_place`, the router the arm itself calls),
//! carrying the claim, its window predicted by the server's own rule (`place_window` with the claim), and
//! sent at once. So `Mirror::place` reserves and sends in Strict and `Mirror::send` is a no-op there.
use super::c3d_client_edit_tests::{joined_in, Joined};
use crate::action_identity::InventoryMode;
use crate::block::{self, AIR, OAK_PLANKS};
use crate::hands::Hand;
use crate::item::{Item, ItemStack};
use crate::places::state::{PlaceKey, Rung, RungState, FULL};
use crate::protocol::{BlockChange, EditHand, InputPacket};
use crate::window_ops::PendingEdits;

const PK: [u8; 32] = [0x46; 32];

fn key() -> PlaceKey {
    PlaceKey::new(2, 2)
}

/// A Mirror joiner (a verified guest, so a paid placement makes its Built row) in a Survival world with a
/// pace and a Place whose Food, Wood and Stone rungs are plentiful when `wood_plentiful`; the client has
/// been told of it (its own copy of the pace, which JoinAccept's rules give a real client, is set here).
pub(super) struct Mirror {
    pub(super) j: Joined,
    pub(super) pending: PendingEdits,
}

pub(super) fn mirror(tag: &str, items: &[(usize, ItemStack)], wood_plentiful: bool) -> Mirror {
    rig(tag, items, wood_plentiful, InventoryMode::Mirror)
}

/// [`mirror`] in either inventory mode (C5b).
pub(super) fn rig(tag: &str, items: &[(usize, ItemStack)], wood_plentiful: bool, mode: InventoryMode) -> Mirror {
    let mut j = joined_in(tag, items, true, mode);
    j.hs.server.players[j.i].inventory.auto_refill = true;
    j.hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
    j.hs.server.players[j.i].verified_pubkey =
        Some(nostr::Keys::new(nostr::SecretKey::from_slice(&PK).unwrap()).public_key().to_bytes());
    let w = &mut j.hs.server.world;
    w.pace = 2;
    crate::test_integration::places::place_hearth(w, (44, 80, 40), &crate::test_integration::places::FOUNDER).expect("a Place");
    let p = w.places.places.get_mut(&key()).expect("the Place");
    p.life_known = true;
    p.life = 1000;
    for r in [Rung::Food, Rung::Wood, Rung::Stone] {
        p.rungs[r.index()] = RungState { progress: FULL, plentiful: true };
    }
    let mut m = Mirror { j, pending: PendingEdits::default() };
    m.j.world.pace = 2;
    m.set_wood(wood_plentiful);
    m.hear();
    m
}

impl Mirror {
    /// Pump past the Places beat (`places_wire::BEAT_TICKS`): the changed-only `PlaceState` reaches the client.
    pub(super) fn hear(&mut self) {
        for _ in 0..crate::places_wire::BEAT_TICKS * 2 + 2 {
            self.j.pump();
        }
    }

    /// The server's Wood rung, changed behind the client's back.
    pub(super) fn set_wood(&mut self, plentiful: bool) {
        let p = self.j.hs.server.world.places.places.get_mut(&key()).expect("the Place");
        p.rungs[Rung::Wood.index()] =
            if plentiful { RungState { progress: FULL, plentiful: true } } else { RungState { progress: 0, plentiful: false } };
    }

    /// The edit hand of hotbar `slot` as it holds now.
    fn hand(&self, slot: usize) -> EditHand {
        let pair = match self.j.inv.hotbar_slot(slot) {
            Some(s) => crate::inventory::item_to_ref(&s.item).to_wire(),
            None => crate::protocol::ItemRef::Empty.to_wire(),
        };
        (slot as u8, pair.0, pair.1, Hand::Main)
    }

    /// Placement of what hotbar `slot` holds at `cell`, as the game loop's Mirror arm makes it: the claim
    /// decided once from the views. A free placement runs no taker and Mirror waits for the
    /// authority before showing its voxel. Returns the claim.
    pub(super) fn place(&mut self, cell: [i32; 3], slot: usize) -> bool {
        let hand = self.hand(slot);
        let new = self.j.inv.hotbar_slot(slot).and_then(|s| crate::joiner_inventory::placeable_block(&s.item)).expect("a placeable block");
        let at = (cell[0], cell[1], cell[2]);
        let free = crate::places_client::free_placement(self.j.rc.remote_places(), self.j.world.pace, false, Some(new), at);
        if self.j.rc.inventory_mode == InventoryMode::Strict {
            // The Strict arm: the claim decided once, then ONE typed edit that carries it; the window takes
            // nothing for a free one (`place_window`) and the action is sent now.
            let j = &mut self.j;
            let meta = j.world.meta_at(cell[0], cell[1], cell[2]);
            let old = j.world.get_block(cell[0], cell[1], cell[2]);
            let change = BlockChange { x: cell[0], y: cell[1], z: cell[2], new_block: new, meta };
            let routed = crate::strict_edits::route_place(Some(&mut j.rc), &mut j.ui, &mut j.inv, &mut j.armour, &mut j.offhand, slot, free.is_some(), change, (old, meta), &j.reg)
                .expect("reserved and sent");
            assert!(matches!(routed, crate::strict_edits::Routed::Typed(Some(b)) if b == new), "the placement went typed");
            j.world.place_player_block(cell[0], cell[1], cell[2], new);
            return free.is_some();
        }
        let inv = &mut self.j.inv;
        let (placed, claimed) = crate::places_client::decide_then_take(free, || inv.take_placeable_from_hotbar(slot));
        assert_eq!(placed, Some(new), "the hand's block was placed");
        if !claimed {
            self.j.world.place_player_block(cell[0], cell[1], cell[2], new);
        }
        let meta = self.j.world.meta_at(cell[0], cell[1], cell[2]);
        let mut placement_hand = hand;
        placement_hand.0 |= crate::protocol::EDIT_HAND_PLACEMENT;
        self.pending.push_stamped(
            BlockChange { x: cell[0], y: cell[1], z: cell[2], new_block: new, meta },
            hand,
            placement_hand,
            claimed,
        );
        claimed
    }

    /// A door from hotbar `slot` with its bottom at `cell`, as the game loop's arm makes it in either mode.
    /// The claim is decided ONCE from the bottom cell (`places_client::free_placement`) and is the door's
    /// only one. Mirror: the bottom is an ordinary edit with the claim and the top a `DoorUpper` use edit
    /// (claim false), queued for `send`. Strict: ONE typed `DoorPlace` carrying the claim, sent now.
    /// Returns the claim.
    pub(super) fn place_door(&mut self, cell: [i32; 3], slot: usize) -> bool {
        let hand = self.hand(slot);
        let at = (cell[0], cell[1], cell[2]);
        let facing = crate::meta::Facing::North.to_bits();
        let halves = crate::strict_doors::door_halves(cell, facing).expect("a horizontal facing");
        let free = crate::places_client::free_placement(self.j.rc.remote_places(), self.j.world.pace, false, Some(block::OAK_DOOR), at).is_some();
        if self.j.rc.inventory_mode == InventoryMode::Strict {
            let j = &mut self.j;
            let placed = crate::strict_doors::place_door_joined(&mut j.rc, &mut j.ui, &mut j.inv, &mut j.armour, &mut j.offhand, slot, free, cell, facing, &j.reg)
                .expect("reserved and sent");
            assert_eq!(placed, Some(block::OAK_DOOR), "the window gave the door");
        } else {
            let inv = &mut self.j.inv;
            let (placed, claimed) = crate::places_client::decide_then_take(free.then_some(block::OAK_DOOR), || inv.take_placeable_from_hotbar(slot));
            assert_eq!((placed, claimed), (Some(block::OAK_DOOR), free));
        }
        for (c, meta) in halves {
            self.j.world.place_player_block(c[0], c[1], c[2], block::OAK_DOOR);
            self.j.world.set_meta((c[0], c[1], c[2]), meta);
        }
        if self.j.rc.inventory_mode != InventoryMode::Strict {
            let [(bottom, bottom_meta), (top, top_meta)] = halves;
            self.pending.push_claimed(BlockChange { x: bottom[0], y: bottom[1], z: bottom[2], new_block: block::OAK_DOOR, meta: bottom_meta }, free);
            self.pending.stamp_hands(hand);
            let tag = crate::use_edits::tag(crate::use_edits::UseKind::DoorUpper, top, slot, Hand::Main, None);
            self.pending.push_use(BlockChange { x: top[0], y: top[1], z: top[2], new_block: block::OAK_DOOR, meta: top_meta }, tag);
        }
        free
    }

    /// Send what waits as one input, through the real `RemoteClient::send_input`.
    pub(super) fn send(&mut self, slot: usize) {
        if self.j.rc.inventory_mode == InventoryMode::Strict {
            return; // a typed action was sent when it was reserved
        }
        let hand = self.hand(slot);
        let (block_changes, edit_hands, stamps, uses, edit_free) = self.pending.take(hand);
        self.j.rc.note_edit_stamps(stamps);
        self.j.rc.note_edit_uses(uses);
        self.j.rc.send_input(&InputPacket { health: 20.0, block_changes, edit_hands, edit_free, ..Default::default() });
    }

    pub(super) fn units(&self, item: &Item) -> (u32, u32) {
        let count = |inv: &crate::inventory::Inventory| inv.slots_iter().flatten().filter(|s| &s.item == item).map(|s| u32::from(s.count)).sum();
        (count(&self.j.inv), count(&self.j.sp().inventory))
    }

    pub(super) fn free_at(&self, cell: [i32; 3]) -> bool {
        self.j.hs.server.world.is_free_cell(cell[0], cell[1], cell[2])
    }

    pub(super) fn server_block(&self, cell: [i32; 3]) -> block::BlockId {
        self.j.hs.server.world.get_block(cell[0], cell[1], cell[2])
    }

    /// Cells the joiner has been credited with building in the Place.
    pub(super) fn built(&self) -> usize {
        self.j.hs.server.world.places.places[&key()]
            .pending
            .values()
            .map(|row| row.seen.len(crate::places::standing::DeedKind::Built))
            .sum()
    }
}

/// The joiner's shadow and its client agree on a free placement: the client took nothing for a free one and
/// the copy takes nothing, the paid control (a block outside every class) is taken on both, and the two
/// windows end identical, slot for slot and by digest.
#[test]
fn the_joiner_shadow_and_the_client_agree_on_a_free_placement_in_mirror_and_in_strict() {
    for mode in [InventoryMode::Mirror, InventoryMode::Strict] {
        agree_on_a_free_placement(mode);
    }
}

fn agree_on_a_free_placement(mode: InventoryMode) {
    let cells = [[41, 80, 40], [41, 80, 41], [39, 80, 40]];
    let wood = Item::Block(OAK_PLANKS);
    let glass = Item::Block(block::GLASS);
    let mut m = rig(&format!("c5-agree-{mode:?}"), &[(0, ItemStack::new_block(OAK_PLANKS, 8)), (1, ItemStack::new_block(block::GLASS, 8))], true, mode);
    assert!(m.j.rc.remote_places().live_at_column(2, 2).is_some_and(|(_, _, v)| v.free & 1 != 0), "the client was told Wood is free here");
    let claims = [m.place(cells[0], 0), m.place(cells[1], 1), m.place(cells[2], 0)];
    assert_eq!(claims, [true, false, true], "Wood is claimed free; glass is in no class, so paid");
    m.send(0);
    for _ in 0..4 {
        m.j.pump();
    }
    assert_eq!(cells.map(|c| m.server_block(c)), [OAK_PLANKS, block::GLASS, OAK_PLANKS], "all three landed");
    assert_eq!(cells.map(|c| m.free_at(c)), [true, false, true], "the two Wood cells are free, the glass is paid");
    assert_eq!(m.units(&wood), (8, 8), "no Wood taken on either side");
    assert_eq!(m.units(&glass), (7, 7), "one glass taken on both");
    let client: Vec<_> = m.j.inv.slots_iter().map(|s| s.cloned()).collect();
    let server: Vec<_> = m.j.sp().inventory.slots_iter().map(|s| s.cloned()).collect();
    assert_eq!(client, server, "the 36 slots are identical");
    assert_eq!(m.j.client_digest(), m.j.server_digest(), "and the digests agree");
    assert_eq!(m.built(), 1, "only the paid cell is a Built deed");
    assert_eq!(m.j.rc.pending_life_events.iter().filter(|event| matches!(event,
        crate::remote_client::OwnLifeEvent::FreePlacement(OAK_PLANKS))).count(), 1,
        "the authority reports the first free placement once");
    if mode == InventoryMode::Strict {
        // A Strict seat has no shadow: its raw window is the server's, and none of its actions was refused.
        assert!(m.j.sp().strict_refusals.summary().is_none(), "no Strict edit was refused");
    }
}

/// PlaceState delayed, the edit in flight: the Place slips after the client predicted free. The server finds
/// the cell not free and refuses; the client took nothing and the copy takes nothing, so no window needs
/// correcting, and the block is put back. Then the client, told, predicts again as paid.
#[test]
fn a_free_claim_made_stale_by_a_slip_is_refused_in_mirror_and_in_strict() {
    for mode in [InventoryMode::Mirror, InventoryMode::Strict] {
        a_slipped_free_claim(mode);
    }
}

fn a_slipped_free_claim(mode: InventoryMode) {
    let cell = [41, 80, 40];
    let wood = Item::Block(OAK_PLANKS);
    let mut m = rig(&format!("c5-slip-{mode:?}"), &[(0, ItemStack::new_block(OAK_PLANKS, 8))], true, mode);
    assert!(m.place(cell, 0), "the client's view says free");
    m.set_wood(false); // the server's Place slips before the client can hear
    m.send(0);
    m.j.hs.tick(); // processes the edit with the slipped rung; the client has not polled
    assert_eq!(m.server_block(cell), AIR, "refused: nothing placed");
    assert!(!m.free_at(cell), "no bit");
    assert_eq!(m.units(&wood), (8, 8), "nothing taken from either window");
    assert_eq!(m.j.sp().possession.matched + m.j.sp().possession.mismatched + m.j.sp().possession.unchecked, 0, "never classified: not converted to paid");
    assert_eq!(m.built(), 0, "no Built row");
    if mode == InventoryMode::Strict {
        let t = m.j.sp().strict_refusals;
        assert_eq!((t.stale_world, t.other, t.world_fact), (1, 0, 0), "a stale-world refusal, once: refused, not converted to paid");
    }
    for _ in 0..4 {
        m.j.pump();
    }
    assert!(m.j.rc.pending_life_events.iter().all(|event| !matches!(event,
        crate::remote_client::OwnLifeEvent::FreePlacement(_))), "refusal reports no free placement");
    assert_eq!(m.j.world.get_block(cell[0], cell[1], cell[2]), AIR, "the real block is sent back and the client's guess goes");
    assert_eq!(m.j.client_digest(), m.j.server_digest(), "both copies of the window end equal");
    // Told now, the client predicts again, as paid.
    m.hear();
    assert!(!m.place(cell, 0), "the newer PlaceState makes it a paid claim");
    m.send(0);
    for _ in 0..4 {
        m.j.pump();
    }
    assert_eq!((m.server_block(cell), m.free_at(cell)), (OAK_PLANKS, false), "placed paid");
    assert_eq!(m.units(&wood), (7, 7));
    assert_eq!(m.j.client_digest(), m.j.server_digest());
}

/// The mirror image: the place rises after the client predicted paid. The server accepts it as a paid
/// placement: the client took one, the copy takes one, the cell has no free bit and the Built deed is made.
#[test]
fn a_paid_claim_made_stale_by_a_rise_is_accepted_as_paid_in_mirror_and_in_strict() {
    for mode in [InventoryMode::Mirror, InventoryMode::Strict] {
        a_risen_paid_claim(mode);
    }
}

fn a_risen_paid_claim(mode: InventoryMode) {
    let cell = [41, 80, 40];
    let wood = Item::Block(OAK_PLANKS);
    let mut m = rig(&format!("c5-rise-{mode:?}"), &[(0, ItemStack::new_block(OAK_PLANKS, 8))], false, mode);
    assert!(!m.place(cell, 0), "the client's view says Wood is short: a paid claim");
    m.set_wood(true); // the server's Place rises before the client can hear
    m.send(0);
    m.j.hs.tick();
    assert_eq!(m.server_block(cell), OAK_PLANKS, "accepted");
    assert!(!m.free_at(cell), "as a paid placement: no free bit");
    assert_eq!(m.units(&wood), (7, 7), "the client took one, so did the copy");
    assert_eq!(m.built(), 1, "and it is a Built deed");
    assert!(m.j.sp().strict_refusals.summary().is_none(), "no refusal in either mode: a paid claim is always acceptable");
    for _ in 0..4 {
        m.j.pump();
    }
    assert_eq!(m.j.client_digest(), m.j.server_digest(), "both copies of the window end equal");
    assert_eq!(m.j.world.get_block(cell[0], cell[1], cell[2]), OAK_PLANKS);
}

/// More edits than one packet carries, free and paid mixed: the client trims the packet and holds the rest
/// back, and every edit keeps the claim it was made with (`PairedEdit`'s fifth member). The server then
/// drains them, four a tick, each judged with its own claim. Claims alternate by edit, so a claim shifted
/// onto its neighbour anywhere flips the bit of every cell after the cut. The first pass is over air (each
/// paid one takes one from the copy); later passes write the other Wood block over it (the claim sets or clears the bit).
// Mirror only: Strict edits are typed actions, never trimmed.
#[test]
fn a_trimmed_edit_backlog_keeps_each_edits_free_claim() {
    let wood = Item::Block(OAK_PLANKS);
    let items: Vec<(usize, ItemStack)> = (0..36).map(|s| (s, ItemStack::new_block(OAK_PLANKS, 64))).collect();
    let mut m = mirror("c5-trim", &items, true);
    // Cells well inside reach of the joiner at (40.5, 80, 40.5), but not on its own column: x and z 38..=42, y 80..=81.
    let mut cells: Vec<[i32; 3]> = (38..=42)
        .flat_map(|x| (38..=42).flat_map(move |z| (80..=81).map(move |y| [x, y, z])))
        .filter(|c| !(c[0] == 40 && c[2] == 40))
        .collect();
    // An odd count, so a cell's claim differs from one pass over the cells to the next.
    if cells.len() % 2 == 0 {
        cells.pop();
    }
    let n_cells = cells.len();
    // One packet carries about 2,700 edits (64 KiB at 24 bytes each): send more than that.
    let total = 3_000usize;
    let claim_of = |k: usize| k % 2 == 0;
    // Each pass over the cells writes the other Wood block (a write of the block already standing changes
    // nothing, and so no bit), so every later edit really rewrites its cell.
    let block_of = |k: usize| if (k / n_cells) % 2 == 0 { OAK_PLANKS } else { block::OAK_LOG };
    let hand = m.hand(0);
    for k in 0..total {
        let c = cells[k % n_cells];
        m.pending.push_claimed(BlockChange { x: c[0], y: c[1], z: c[2], new_block: block_of(k), meta: 0 }, claim_of(k));
        m.pending.stamp_hands(hand);
    }
    m.send(0);
    assert!(m.j.rc.has_carry_over(), "the packet was trimmed and the rest waits");
    // The server's budget is four edits a tick; the held-back tail goes with the next inputs.
    let mut ticks = 0;
    while m.j.rc.has_carry_over() {
        m.send(0);
        m.j.pump();
        ticks += 1;
        assert!(ticks < 50, "the client's backlog went out");
    }
    // The server's budget is four edits a tick: drain what it queues.
    let slot = m.j.i;
    let mut ticks = 0;
    while m.j.hs.edit_queue_len_for_test(slot) > 0 {
        m.j.hs.tick();
        ticks += 1;
        assert!(ticks < 2_000, "the server's queue drained");
    }
    m.j.hs.tick();
    let t = m.j.sp().possession;
    assert_eq!(t.matched + t.mismatched + t.unchecked, total as u32, "every edit was classified: none refused ({t:?})");
    // The final write of each cell decides its bit: the last edit k with k % N_CELLS == cell index.
    let mut wrong = Vec::new();
    for (i, c) in cells.iter().enumerate() {
        let last = (0..total).rev().find(|k| k % n_cells == i).expect("every cell is written");
        if m.free_at(*c) != claim_of(last) || m.server_block(*c) != block_of(last) {
            wrong.push((last, *c, claim_of(last), m.free_at(*c), m.server_block(*c)));
        }
    }
    wrong.sort_unstable();
    assert!(wrong.is_empty(), "cells whose last edit's claim did not land: {wrong:?}");
    // First writes over air: the paid ones (odd k) took one each from the copy; later writes took nothing.
    let paid_first = (0..n_cells).filter(|k| !claim_of(*k)).count() as u32;
    let (_, shadow) = m.units(&wood);
    assert_eq!(shadow, 36 * 64 - paid_first, "the copy took one for each paid first write and nothing else");
}

/// The pack-flight branch of the intake (an old edit prefix sent while a pack action is in flight) refuses
/// the input's edits and clears them with their hands, tags and claims. A Strict seat's movement packet may
/// carry no mutation authority (a non-empty `edit_free` is as much a mutation field as `edit_hands`), so a
/// claim left behind would fail the session closed instead of just refusing the edits: the session must
/// stay up, the cell stays air and the block is sent back.
#[test]
fn the_pack_flight_branch_clears_the_claims_with_the_edits() {
    let cell = [41, 80, 40];
    let mut j = super::c3d_client_edit_tests::joined("c5-pack", &[(0, ItemStack::new_block(OAK_PLANKS, 4))], true);
    j.hs.server.players[j.i].pack_flight = Some(crate::pack_state::PackFlight {
        action: crate::action_identity::ActionHeader { session: [7; 16], epoch: 0, life: 1, seq: 1, events_applied: 0 },
        event: 0,
        requires_personal: false,
        #[cfg(not(target_arch = "wasm32"))]
        personal_ack: None,
    });
    j.rc.send_input(&InputPacket {
        health: 20.0,
        block_changes: vec![BlockChange { x: cell[0], y: cell[1], z: cell[2], new_block: OAK_PLANKS, meta: 0 }],
        edit_free: vec![true],
        ..Default::default()
    });
    for _ in 0..3 {
        j.pump();
    }
    assert!(j.sp().is_present_and_alive(), "the seat is still in the world: a claim left behind would have released the Strict seat");
    assert!(
        matches!(j.rc.state, crate::remote_client::ConnectionState::Connected { .. }),
        "and its session is still up",
    );
    assert_eq!(j.hs.server.world.get_block(cell[0], cell[1], cell[2]), AIR, "the edit was refused, not applied");
}

/// A door is ONE claim. In a free place the whole door is free in either mode: nothing taken from either
/// window, both halves carry the free bit and neither earns a Built row. The control is the same door
/// claimed paid (Wood short): both halves paid, one door taken from each window, both halves earn a row.
/// Mirror's top half takes the bit of the bottom half's cell; Strict decides once from the bottom.
#[test]
fn a_door_in_a_free_place_is_free_in_both_halves_in_mirror_and_in_strict() {
    let door = Item::Block(block::OAK_DOOR);
    let cell = [41, 80, 40];
    let top = [cell[0], cell[1] + 1, cell[2]];
    for mode in [InventoryMode::Mirror, InventoryMode::Strict] {
        for wood_plentiful in [true, false] {
            let what = format!("{mode:?}, {}", if wood_plentiful { "a free door" } else { "a paid door" });
            let mut m = rig(&format!("c5-door-{mode:?}-{wood_plentiful}"), &[(0, ItemStack::new_block(block::OAK_DOOR, 3))], wood_plentiful, mode);
            assert_eq!(m.place_door(cell, 0), wood_plentiful, "{what}: the claim follows the client's view");
            m.send(0);
            for _ in 0..4 {
                m.j.pump();
            }
            assert_eq!((m.server_block(cell), m.server_block(top)), (block::OAK_DOOR, block::OAK_DOOR), "{what}: both halves landed");
            assert_eq!((m.free_at(cell), m.free_at(top)), (wood_plentiful, wood_plentiful), "{what}: both halves carry the one bit");
            assert_eq!(m.units(&door), if wood_plentiful { (3, 3) } else { (2, 2) }, "{what}: a free door takes nothing from either window");
            assert_eq!(m.built() == 0, wood_plentiful, "{what}: a free door earns no Built row, a paid one does");
            assert_eq!(m.j.client_digest(), m.j.server_digest(), "{what}: both copies of the window end equal");
        }
    }
}

/// The place slips after the client predicted a free door: ONE decision refuses the whole door, in either
/// mode. Neither half lands, nothing is taken, no bit is set, and the client's guess of both halves goes
/// (Strict: `refuse_door` with a stale-world refusal and one window correction; Mirror: the bottom is
/// refused as `NotFree` and its top, standing over nothing, as a top over a refused bottom). The server
/// never converts it to a paid door. Told, the client claims paid and the same door lands whole and paid.
#[test]
fn a_stale_free_door_is_refused_whole_in_mirror_and_in_strict() {
    let door = Item::Block(block::OAK_DOOR);
    let cell = [41, 80, 40];
    let top = [cell[0], cell[1] + 1, cell[2]];
    for mode in [InventoryMode::Mirror, InventoryMode::Strict] {
        let mut m = rig(&format!("c5-stale-door-{mode:?}"), &[(0, ItemStack::new_block(block::OAK_DOOR, 3))], true, mode);
        assert!(m.place_door(cell, 0), "{mode:?}: the client's view says free");
        m.set_wood(false); // the Place slips before the client can hear
        m.send(0);
        m.j.hs.tick();
        assert_eq!((m.server_block(cell), m.server_block(top)), (AIR, AIR), "{mode:?}: neither half landed");
        assert_eq!((m.free_at(cell), m.free_at(top)), (false, false), "{mode:?}: no bit on either");
        assert_eq!(m.units(&door), (3, 3), "{mode:?}: nothing taken from either window");
        assert_eq!(m.built(), 0, "{mode:?}: no Built row");
        if mode == InventoryMode::Strict {
            let t = m.j.sp().strict_refusals;
            assert_eq!((t.stale_world, t.other, t.world_fact), (1, 0, 0), "{mode:?}: one stale-world refusal for the whole door");
        }
        for _ in 0..4 {
            m.j.pump();
        }
        assert_eq!((m.j.world.get_block(cell[0], cell[1], cell[2]), m.j.world.get_block(top[0], top[1], top[2])), (AIR, AIR), "{mode:?}: the client's guess of both halves goes");
        assert_eq!(m.j.client_digest(), m.j.server_digest(), "{mode:?}: both copies of the window end equal");
        // Told, it claims paid and the door lands whole.
        m.hear();
        assert!(!m.place_door(cell, 0), "{mode:?}: the newer PlaceState makes it a paid claim");
        m.send(0);
        for _ in 0..4 {
            m.j.pump();
        }
        assert_eq!((m.server_block(cell), m.server_block(top)), (block::OAK_DOOR, block::OAK_DOOR), "{mode:?}: the paid door landed whole");
        assert_eq!((m.free_at(cell), m.free_at(top)), (false, false), "{mode:?}: paid");
        assert_eq!(m.units(&door), (2, 2), "{mode:?}: one door taken on both");
        assert_eq!(m.j.client_digest(), m.j.server_digest(), "{mode:?}");
    }
}


#[test]
fn a_stale_mirror_free_door_preserves_the_standing_paid_pair() {
    let bottom = [41, 80, 40];
    let door = Item::Block(block::OAK_DOOR);
    let mut m = mirror("c5-door-race", &[(0, ItemStack::new_block(block::OAK_DOOR, 2))], true);
    assert!(m.place_door(bottom, 0));
    m.set_wood(false);
    let world = &mut m.j.hs.server.world;
    let facing = crate::meta::Facing::South.to_bits();
    let standing = crate::strict_doors::door_halves(bottom, facing).unwrap();
    for ([x, y, z], meta) in standing {
        world.place_player_block(x, y, z, block::OAK_DOOR);
        world.set_meta((x, y, z), meta);
    }

    // Deliver the upper in a later input, after the bottom's refusal.
    let (edits, hands, _, tags, claims) = m.pending.take(m.hand(0));
    m.j.rc.send_input(&InputPacket {
        health: 20.0,
        block_changes: vec![edits[0].clone()],
        edit_hands: vec![hands[0]],
        edit_free: vec![claims[0]],
        ..Default::default()
    });
    m.j.pump();
    m.j.rc.note_edit_uses(vec![tags[1].clone()]);
    m.j.rc.send_input(&InputPacket {
        health: 20.0,
        block_changes: vec![edits[1].clone()],
        edit_hands: vec![hands[1]],
        edit_free: vec![claims[1]],
        ..Default::default()
    });
    for _ in 0..4 {
        m.j.pump();
    }
    for ([x, y, z], meta) in standing {
        assert_eq!(m.server_block([x, y, z]), block::OAK_DOOR);
        assert_eq!(m.j.hs.server.world.meta_at(x, y, z), meta);
        assert_eq!(m.j.world.meta_at(x, y, z), meta);
        assert!(!m.free_at([x, y, z]));
    }
    assert_eq!(m.units(&door), (2, 2));
}

#[test]
fn a_paid_mirror_hand_placement_still_debits_when_the_cell_fills_in_flight() {
    let cell = [41, 80, 40];
    let wood = Item::Block(OAK_PLANKS);
    let mut m = mirror("c5-paid-fill", &[(0, ItemStack::new_block(OAK_PLANKS, 2))], false);
    assert!(!m.place(cell, 0));
    m.set_wood(true);
    m.j.hs.server.world.set_block(cell[0], cell[1], cell[2], block::GLASS);
    m.send(0);
    for _ in 0..4 {
        m.j.pump();
    }
    assert_eq!(m.server_block(cell), OAK_PLANKS);
    assert!(!m.free_at(cell));
    assert_eq!(m.units(&wood), (1, 1));
    assert_eq!(m.built(), 1);
    assert_eq!(m.j.client_digest(), m.j.server_digest());
}

// ── Tier 3 S5: free iron in a Village ─────────────────────────────────

/// A mined break at `cell` with hotbar `slot` in either mode, as the game loop routes it (`route_break`):
/// Strict sends one typed action; Mirror sends the cell on the movement packet as `network_send_input`
/// builds it (review of the S5 diff, m11): a living body's health, the selected slot and what the main hand
/// holds, the edit's own slot and hand, and the mined tag with its tool.
fn mine_iron(m: &mut Mirror, cell: [i32; 3], slot: usize) {
    let hand = m.hand(slot);
    let j = &mut m.j;
    let tool = match j.inv.slot(slot).map(|s| &s.item) {
        Some(Item::Tool(t)) => Some(*t),
        _ => None,
    };
    let held = crate::protocol::HeldWire::of(j.inv.slot(slot).map(|s| &s.item));
    let change = BlockChange { x: cell[0], y: cell[1], z: cell[2], new_block: AIR, meta: 0 };
    let old = (j.world.get_block(cell[0], cell[1], cell[2]), j.world.meta_at(cell[0], cell[1], cell[2]));
    let routed = crate::strict_edits::route_break(Some(&mut j.rc), &mut j.ui, &mut j.inv, &mut j.armour, &mut j.offhand, slot, change.clone(), old, &j.reg)
        .expect("reserved and sent");
    if matches!(routed, crate::strict_edits::Routed::Legacy) {
        j.inv.use_tool_at(slot);
        let mined = crate::protocol::MinedBlock {
            x: cell[0],
            y: cell[1],
            z: cell[2],
            tool: tool.map_or(crate::protocol::WireItem::None, |t| crate::inventory::item_to_wire_full(&Item::Tool(t))),
        };
        j.rc.send_input(&InputPacket {
            health: 20.0,
            hotbar_slot: Some(slot as u8),
            held_kind: held.kind,
            held_id: held.id,
            held_tool: held.tool,
            block_changes: vec![change],
            edit_hands: vec![hand],
            mined: vec![mined],
            ..Default::default()
        });
    }
    j.world.set_block(cell[0], cell[1], cell[2], AIR);
}

/// Pump until the break is served, then the inputs that acknowledge what the client applied (each stamped
/// with its applied window events by `RemoteClient::send_input`), so the server's copy of the bag settles.
fn settle_break(m: &mut Mirror) {
    for _ in 0..10 {
        m.j.pump();
    }
    for _ in 0..3 {
        m.j.rc.send_input(&InputPacket { health: 20.0, ..Default::default() });
        m.j.pump();
    }
}

/// Iron blocks lying on the authority's ground.
fn iron_on_the_ground(m: &Mirror) -> u32 {
    let iron = Item::Block(block::IRON_BLOCK);
    m.j.hs.server.ecs.query::<&crate::entity::ItemEntity>().iter().filter(|(_, e)| e.stack.item == iron).map(|(_, e)| u32::from(e.stack.count)).sum()
}

/// Tier 3 S5 (T §5.4): in a Village a joiner's iron is free in Mirror and in Strict. The cell holds the block
/// with its free bit and neither copy's count moves; then the free block and a paid `IRON_BLOCK` outside the
/// Place are broken with the same stone pickaxe, selected: both cells are air and only the paid break gives the
/// block, which settles into the server's copy of the bag (review of the S5 diff, m11).
/// The rungs are seeded, as this rig seeds them (the Village by play is `bloomery_village.rs`).
#[test]
fn a_joiner_places_free_iron_in_mirror_and_in_strict() {
    for mode in [InventoryMode::Mirror, InventoryMode::Strict] {
        free_iron(mode);
    }
}

fn free_iron(mode: InventoryMode) {
    use crate::crafting::{Tool, ToolMaterial, ToolType};
    let iron = Item::Block(block::IRON_BLOCK);
    let pick = ItemStack { item: Item::Tool(Tool::new(ToolType::Pickaxe, ToolMaterial::Stone)), count: 1 };
    let mut m = rig(&format!("s5-iron-{mode:?}"), &[(0, ItemStack::new_block(block::IRON_BLOCK, 4)), (1, pick)], true, mode);
    // The joiner stands at the Place's east edge: its last column is 6 (x 96 to 111), column 7 is outside.
    let cs = crate::chunk::CHUNK_SIZE as i32;
    for x in 100..=124 {
        for z in 36..=44 {
            m.j.hs.server.world.set_block(x, 79, z, block::STONE);
            m.j.world.set_block(x, 79, z, block::STONE);
        }
    }
    for col in [(6, 2), (7, 2)] {
        m.j.hs.server.loaded_columns.insert(col);
        m.j.hs.hold_column_for_test(m.j.i, col);
    }
    let paid = [113, 80, 40];
    m.j.hs.server.world.set_block(paid[0], paid[1], paid[2], block::IRON_BLOCK);
    m.j.world.set_block(paid[0], paid[1], paid[2], block::IRON_BLOCK);
    {
        let sp = &mut m.j.hs.server.players[m.j.i];
        sp.player.pos = glam::Vec3::new(111.5, 80.0, 40.5);
        sp.player.velocity = glam::Vec3::ZERO;
        sp.player.on_ground = true;
    }
    assert_eq!(PlaceKey::column_of(paid[0]), 7, "the paid block is outside the Place ({})", paid[0] / cs);
    // A Village: Iron Plentiful above the three rungs the rig made Plentiful.
    m.j.hs.server.world.places.places.get_mut(&key()).unwrap().rungs[Rung::Iron.index()] = RungState { progress: FULL, plentiful: true };
    m.hear();
    let free = [109, 80, 40];
    assert_eq!(m.units(&iron), (4, 4));
    assert!(m.place(free, 0), "{mode:?}: iron is claimed free in a Village");
    m.send(0);
    for _ in 0..4 {
        m.j.pump();
    }
    assert_eq!(m.server_block(free), block::IRON_BLOCK, "{mode:?}: the cell holds the block");
    assert!(m.free_at(free), "{mode:?}: with its free bit");
    assert_eq!(m.units(&iron), (4, 4), "{mode:?}: the count held is the same on both copies");
    // Both broken with the same stone pickaxe, selected in the hand that breaks; each break acknowledged.
    mine_iron(&mut m, free, 1);
    settle_break(&mut m);
    assert_eq!(m.server_block(free), AIR, "{mode:?}: the free block is broken");
    assert_eq!(m.units(&iron), (4, 4), "{mode:?}: the free break gives nothing, in the client's bag or the server's copy");
    assert_eq!(iron_on_the_ground(&m), 0, "{mode:?}: nor on the ground");
    mine_iron(&mut m, paid, 1);
    settle_break(&mut m);
    assert_eq!(m.server_block(paid), AIR, "{mode:?}: the paid block is broken");
    assert_eq!(m.units(&iron), (5, 5), "{mode:?}: the paid break gives the block, settled into the server's copy of the bag");
    assert_eq!(iron_on_the_ground(&m), 0, "{mode:?}: and none is left on the ground");
    assert_eq!(m.j.client_digest(), m.j.server_digest(), "{mode:?}: the two windows agree");
}
