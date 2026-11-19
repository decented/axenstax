//! Tier 3 S3 step C5a (T §11.3) — the free claim on the wire, Mirror, on a REAL `RemoteClient` joined to
//! a real dedicated `HostedServer` (the `c3d_client_edit_tests` rig, in Mirror). The client half is the
//! game loop's placement arm as far as a test can drive it: the claim is decided once from the Place views
//! the client was told of (`places_client::free_placement`), the taker runs only for a paid placement
//! (`places_client::decide_then_take`, the function the arm itself calls), the edit is queued with its claim
//! (`PendingEdits::push_claimed`) and sent by the real `RemoteClient::send_input`. The arm's own glue is
//! not driven here (it needs a GPU: `test_game_harness`).
//!
//! The server's judge on raw inputs is `test_integration/use_edits/claim.rs`. Strict half: C5b.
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
    let mut j = joined_in(tag, items, true, InventoryMode::Mirror);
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
    /// decided once from the views, a free placement runs no taker, the prediction written into the
    /// client's world and the edit queued with its claim. Returns the claim.
    pub(super) fn place(&mut self, cell: [i32; 3], slot: usize) -> bool {
        let hand = self.hand(slot);
        let new = self.j.inv.hotbar_slot(slot).and_then(|s| crate::joiner_inventory::placeable_block(&s.item)).expect("a placeable block");
        let at = (cell[0], cell[1], cell[2]);
        let free = crate::places_client::free_placement(self.j.rc.remote_places(), self.j.world.pace, false, Some(new), at);
        let inv = &mut self.j.inv;
        let (placed, claimed) = crate::places_client::decide_then_take(free, || inv.take_placeable_from_hotbar(slot));
        assert_eq!(placed, Some(new), "the hand's block was placed");
        self.j.world.place_player_block(cell[0], cell[1], cell[2], new);
        let meta = self.j.world.meta_at(cell[0], cell[1], cell[2]);
        self.pending.push_claimed(BlockChange { x: cell[0], y: cell[1], z: cell[2], new_block: new, meta }, claimed);
        self.pending.stamp_hands(hand);
        claimed
    }

    /// Send what waits as one input, through the real `RemoteClient::send_input`.
    pub(super) fn send(&mut self, slot: usize) {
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
// Strict half: C5b.
#[test]
fn the_joiner_shadow_and_the_client_agree_on_a_free_placement_in_mirror_and_in_strict() {
    let cells = [[41, 80, 40], [41, 80, 41], [39, 80, 40]];
    let wood = Item::Block(OAK_PLANKS);
    let glass = Item::Block(block::GLASS);
    let mut m = mirror("c5-agree", &[(0, ItemStack::new_block(OAK_PLANKS, 8)), (1, ItemStack::new_block(block::GLASS, 8))], true);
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
}

/// PlaceState delayed, the edit in flight: the Place slips after the client predicted free. The server finds
/// the cell not free and refuses; the client took nothing and the copy takes nothing, so no window needs
/// correcting, and the block is put back. Then the client, told, predicts again as paid.
// Strict half: C5b.
#[test]
fn a_free_claim_made_stale_by_a_slip_is_refused_in_mirror_and_in_strict() {
    let cell = [41, 80, 40];
    let wood = Item::Block(OAK_PLANKS);
    let mut m = mirror("c5-slip", &[(0, ItemStack::new_block(OAK_PLANKS, 8))], true);
    assert!(m.place(cell, 0), "the client's view says free");
    m.set_wood(false); // the server's Place slips before the client can hear
    m.send(0);
    m.j.hs.tick(); // processes the edit with the slipped rung; the client has not polled
    assert_eq!(m.server_block(cell), AIR, "refused: nothing placed");
    assert!(!m.free_at(cell), "no bit");
    assert_eq!(m.units(&wood), (8, 8), "nothing taken from either window");
    assert_eq!(m.j.sp().possession.matched + m.j.sp().possession.mismatched + m.j.sp().possession.unchecked, 0, "never classified: not converted to paid");
    assert_eq!(m.built(), 0, "no Built row");
    for _ in 0..4 {
        m.j.pump();
    }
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
// Strict half: C5b.
#[test]
fn a_paid_claim_made_stale_by_a_rise_is_accepted_as_paid_in_mirror_and_in_strict() {
    let cell = [41, 80, 40];
    let wood = Item::Block(OAK_PLANKS);
    let mut m = mirror("c5-rise", &[(0, ItemStack::new_block(OAK_PLANKS, 8))], false);
    assert!(!m.place(cell, 0), "the client's view says Wood is short: a paid claim");
    m.set_wood(true); // the server's Place rises before the client can hear
    m.send(0);
    m.j.hs.tick();
    assert_eq!(m.server_block(cell), OAK_PLANKS, "accepted");
    assert!(!m.free_at(cell), "as a paid placement: no free bit");
    assert_eq!(m.units(&wood), (7, 7), "the client took one, so did the copy");
    assert_eq!(m.built(), 1, "and it is a Built deed");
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
