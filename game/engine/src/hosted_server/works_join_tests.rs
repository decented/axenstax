//! Tier 3 S9-1 (owner call 10, plan M12/M22 and New 2) — no joined seat sets a Foundation Stone or a Keystone in
//! S9, and no joined seat places a Work Plaque or a Ribbon at all. On the real hosted server with a real client,
//! in both inventory modes: the honest client refuses before taking anything (`works::joined_placement_refusal`,
//! the game loop's `refusal` match); a modified client's edit is refused by the server before Mirror settles it
//! or Strict stages it, with no grant, no block and the server's window unchanged.
use super::c3d_client_edit_tests::{joined_in, Joined, CELLS};
use super::*;
use crate::action_identity::InventoryMode;
use crate::block::{AIR, RIBBON, WORK_KEYSTONE, WORK_PLAQUE, WORK_STONE};
use crate::item::{Item, ItemStack};

fn modes() -> [InventoryMode; 2] {
    [InventoryMode::Mirror, InventoryMode::Strict]
}

fn stack(b: crate::block::BlockId, n: u8) -> ItemStack {
    ItemStack { item: Item::Block(b), count: n }
}

impl Joined {
    /// Units of `b` in the server's copy of the joiner's window.
    fn server_held(&self, b: crate::block::BlockId) -> u32 {
        self.sp().inventory.slots_iter().flatten().filter(|s| s.item == Item::Block(b)).map(|s| u32::from(s.count)).sum()
    }

    /// Units of `b` lying on the server's ground.
    fn ground(&self, b: crate::block::BlockId) -> u32 {
        self.hs.server.ecs.query::<&crate::entity::ItemEntity>().iter().filter(|(_, e)| e.stack.item == Item::Block(b)).map(|(_, e)| u32::from(e.stack.count)).sum()
    }

    /// Pump until served, then inputs that acknowledge what the client applied.
    fn settle_works(&mut self) {
        for _ in 0..4 {
            self.pump();
        }
        for _ in 0..3 {
            self.rc.send_input(&protocol::InputPacket { health: 20.0, ..Default::default() });
            self.pump();
        }
        let _ = self.server_digest();
        assert!(!self.hs.disconnected[self.i], "never torn down");
    }
}

/// The honest client: the game loop asks `works::joined_placement_refusal` in its `refusal` match, before the
/// free-placement quote, the take and the prediction, and a refusal sends nothing. Both windows keep the block
/// and both worlds stay AIR.
#[test]
fn a_joined_client_refuses_a_keystone_or_stone_placement_before_taking_it() {
    let src = include_str!("../game_loop.rs");
    let at = src.find("let refusal = match self.players[pidx].placeable_id_for(hand) {").expect("the refusal match");
    let arm = src[at..].find("crate::works::joined_placement_refusal(placeable, self.joined())").expect("the Works arm");
    let take = src[at..].find("decide_then_take").expect("the take");
    assert!(arm < take, "the refusal is asked before anything is taken");
    for mode in modes() {
        for b in [WORK_STONE, WORK_KEYSTONE] {
            let mut j = joined_in(&format!("works-honest-{b}-{mode:?}"), &[(0, stack(b, 1))], false, mode);
            let placeable = j.inv.slot(0).and_then(|s| crate::joiner_inventory::placeable_block(&s.item));
            assert_eq!(crate::works::joined_placement_refusal(placeable, true), Some(crate::works::TOAST_SET_ON_HOST));
            j.settle_works();
            assert_eq!((j.held(&Item::Block(b)), j.server_held(b)), (1, 1), "{mode:?} {b}: nothing taken on either copy");
            assert_eq!((j.server_cell(CELLS[0]).0, j.client_cell(CELLS[0]).0), (AIR, AIR), "{mode:?} {b}: nothing placed");
        }
    }
}

/// A modified Mirror client (the game loop's Mirror arm without the preflight: `c5_claim_tests::Mirror::place`,
/// the claim, the take, the stamped hand, sent through the real `RemoteClient`) sends the edit anyway, its
/// shadow holding two: refused (`WorkLater`) before `settle_joiner_placement`, so the shadow is unchanged (2), no
/// grant comes back (the client keeps its own predicted take, 1: only `NoRoom` refunds), no block stands and the
/// prediction is sent back.
#[test]
fn a_forced_mirror_keystone_is_refused_with_no_grant_no_block_and_the_shadow_unchanged() {
    for b in [WORK_KEYSTONE, WORK_STONE] {
        let mut m = super::c5_claim_tests::mirror(&format!("works-mirror-{b}"), &[(0, stack(b, 2))], false);
        assert!(!m.place(CELLS[0], 0), "{b}: a paid placement, no free claim");
        m.send(0);
        m.j.settle_works();
        assert_eq!(m.j.server_cell(CELLS[0]).0, AIR, "{b}: no block on the server");
        assert_eq!(m.j.client_cell(CELLS[0]).0, AIR, "{b}: the prediction is sent back");
        assert_eq!(m.j.server_held(b), 2, "{b}: the shadow is unchanged");
        assert_eq!(m.j.held(&Item::Block(b)), 1, "{b}: no refund or grant comes back");
        assert_eq!(m.j.ground(b), 0, "{b}: no item spilled");
    }
}

/// The same, with the shadow holding none (the client claims a Keystone it does not hold): still refused, still
/// nothing granted, the shadow still empty.
#[test]
fn a_forced_mirror_keystone_is_refused_with_no_grant_no_block_and_the_shadow_unchanged_with_a_possession_mismatch() {
    let mut m = super::c5_claim_tests::mirror("works-mirror-mismatch", &[(0, stack(WORK_KEYSTONE, 1))], false);
    let i = m.j.i;
    m.j.hs.server.players[i].inventory.set_slot(0, None);
    m.place(CELLS[0], 0);
    m.send(0);
    m.j.settle_works();
    assert_eq!(m.j.server_cell(CELLS[0]).0, AIR, "no block on the server");
    assert_eq!(m.j.server_held(WORK_KEYSTONE), 0, "the shadow still holds none");
    assert_eq!(m.j.held(&Item::Block(WORK_KEYSTONE)), 0, "no free Keystone comes back");
    assert_eq!(m.j.ground(WORK_KEYSTONE), 0);
}

/// A modified Strict client sends the typed edit anyway: refused before staging, a rule refusal, and its window
/// comes back whole (the server's copy never lost the Keystone).
#[test]
fn a_forced_strict_keystone_is_refused_before_staging_and_its_window_is_unchanged() {
    for b in [WORK_KEYSTONE, WORK_STONE] {
        let mut j = joined_in(&format!("works-strict-{b}"), &[(0, stack(b, 2))], false, InventoryMode::Strict);
        let before = j.sp().strict_refusals.other;
        j.place(CELLS[0], 0);
        j.settle_works();
        assert_eq!(j.server_cell(CELLS[0]).0, AIR, "{b}: no block on the server");
        assert_eq!(j.client_cell(CELLS[0]).0, AIR, "{b}: the prediction is sent back");
        assert_eq!(j.server_held(b), 2, "{b}: the server's window is unchanged");
        assert_eq!(j.held(&Item::Block(b)), 2, "{b}: the client's reservation is released");
        assert_eq!(j.sp().strict_refusals.other, before + 1, "{b}: one rule refusal");
        j.assert_honest("a refused Keystone");
    }
}

/// The authority-only guard: a Work Plaque or a Ribbon is known to the registry, so the `is_known` check lets a
/// modified client's placement through; the guard refuses it in both modes. Since the S9-1 fix round no path puts
/// either in the server's copy of a window (the wire decoder makes no item of them, a load drops a saved one), so
/// only the modified client's own copy holds it.
#[test]
fn a_forced_mirror_or_strict_plaque_or_ribbon_placement_is_refused() {
    for mode in modes() {
        for b in [WORK_PLAQUE, RIBBON] {
            let mut m = super::c5_claim_tests::rig(&format!("works-never-{b}-{mode:?}"), &[(0, stack(b, 1))], false, mode);
            m.j.hs.server.players[m.j.i].inventory.set_slot(0, None);
            m.place(CELLS[0], 0);
            m.send(0);
            let j = &mut m.j;
            j.settle_works();
            assert_eq!(j.server_cell(CELLS[0]).0, AIR, "{mode:?} {b}: the authority alone writes it");
            assert_eq!(j.client_cell(CELLS[0]).0, AIR, "{mode:?} {b}: the prediction is sent back");
            assert_eq!(j.ground(b), 0, "{mode:?} {b}: and no item of it appears");
            // S9-1 recheck (Codex) — the refusal is the authority-only guard's (`Protected`), not an ordinary
            // empty-hand one: the server's rule, asked with the block in the hand (as a copy that held it would),
            // still refuses it as protected, in both modes.
            let [x, y, z] = CELLS[0];
            let change = protocol::BlockChange { x, y, z, new_block: b, meta: 0 };
            assert_eq!(
                j.hs.validate_block_edit(j.i, &change, (protocol::item_kind::BLOCK, b), 0),
                Err(EditRefusal::Protected),
                "{mode:?} {b}: the authority-only guard"
            );
        }
    }
}


/// S9-1 fix round (Codex blocker) — a Strict seat in a Creative world asks for a Work Plaque or a Ribbon: the
/// stack does not decode (`inventory::item_from_ref`, the one chokepoint), so the give is refused as an
/// unreadable stack, and neither copy of the window holds one.
#[test]
fn a_strict_creative_give_of_a_never_item_is_refused() {
    use crate::action_identity::ActionFate;
    for b in crate::works::NEVER_AN_ITEM {
        let mut j = super::c3d_item_tests::rig(&format!("works-strict-give-{b}"), &[]);
        j.hs.server.play_mode = crate::play_mode::PlayMode::Creative;
        let action = super::c3d_item_tests::give(&mut j, &stack(b, 4));
        j.pump();
        assert_eq!(super::c3d_client_attack_tests::fate(&j, action), Some(ActionFate::Refused), "{b}: refused");
        j.settle_works();
        let server = crate::window_events::effective_inventory(j.sp());
        let on_server: u32 = server.slots_iter().flatten().filter(|s| s.item == Item::Block(b)).map(|s| u32::from(s.count)).sum();
        assert_eq!((j.held(&Item::Block(b)), on_server), (0, 0), "{b}: neither copy holds one");
    }
}

/// Tier 3 S9-3 (W §3.3) — a joiner's edit of a Foundation Stone whose Work is past its first stage is refused as
/// protected, in both modes, as a local seat's break is ("The work is too far along to abandon."); in the first
/// stage the rule lets it through (the Work goes with the stone).
#[test]
fn a_joiner_break_of_a_stone_past_its_first_stage_is_refused() {
    for mode in modes() {
        let mut j = joined_in(&format!("works-break-{mode:?}"), &[], false, mode);
        let [x, y, z] = CELLS[0];
        j.hs.server.world.set_block(x, y, z, WORK_STONE);
        let at = j.hs.server.world.works.pick(crate::works::testing::chosen(crate::places::state::PlaceKey::new(0, 0), (x, y, z))).unwrap();
        let change = protocol::BlockChange { x, y, z, new_block: AIR, meta: 0 };
        let edit = |j: &Joined| j.hs.validate_block_edit(j.i, &change, (protocol::item_kind::EMPTY, 0), 0);
        assert_ne!(edit(&j), Err(EditRefusal::Protected), "{mode:?}: the first stage");
        j.hs.server.world.works.grow(at, |w| w.stage = 1);
        assert_eq!(edit(&j), Err(EditRefusal::Protected), "{mode:?}: too far along");
    }
}

/// Tier 3 S9-5 — a Keystone in a Set socket holds against a joiner's Survival break as against a local seat's
/// ("The keystones hold the work now."): the server refuses the edit (`validate_block_edit_as`, the same
/// `works::sockets::break_refusal`), so the Keystone and its setter stand. A Keystone outside a socket is mined as any
/// block is.
#[test]
fn a_joiner_cannot_break_a_set_keystone_in_survival() {
    // One rig per break: each the joiner's first, so nothing but the rule decides it.
    for (cell, stands) in [(CELLS[0], true), (CELLS[1], false)] {
        let mut j = keystone_rig(&format!("works-keystone-break-{stands}"));
        j.mine(cell, 0);
        j.settle_works();
        if stands {
            assert_eq!(j.server_cell(cell).0, WORK_KEYSTONE, "the set Keystone stands");
            assert_eq!(j.hs.server.world.works.iter().next().unwrap().sockets.len(), 1, "its setter too");
        } else {
            assert_eq!(j.server_cell(cell).0, AIR, "an ordinary Keystone is mined");
        }
    }
}

/// A joiner holding a pickaxe, with the server's Lighthouse in its Keystones step and socket 0 (`CELLS[0]`) set;
/// `CELLS[1]` holds an ordinary Keystone.
fn keystone_rig(tag: &str) -> Joined {
    use crate::works::state::{SavedWork, Setter, WorkKey};
    let mut j = joined_in(tag, &[(0, ItemStack { item: Item::Tool(super::c3d_client_edit_tests::pick(None)), count: 1 })], false, InventoryMode::Mirror);
    let socket = CELLS[0];
    // The Lighthouse's first socket is 19 above its stone and 4 north.
    let stone = (socket[0], socket[1] - 19, socket[2] + 4);
    let w = &mut j.hs.server.world;
    w.set_block(stone.0, stone.1, stone.2, WORK_STONE);
    let mut row = SavedWork::chosen(crate::works::def::LIGHTHOUSE, crate::places::state::PlaceKey::new(2, 2), 0, stone, 0, 0);
    (row.stage, row.step) = (1, 1);
    row.sockets.push((0, Setter::Person(WorkKey::Home)));
    w.works.pick(row).expect("recorded");
    crate::works::build::reindex(w);
    for c in [CELLS[0], CELLS[1]] {
        j.hs.server.world.set_block(c[0], c[1], c[2], WORK_KEYSTONE);
        j.world.set_block(c[0], c[1], c[2], WORK_KEYSTONE);
    }
    assert!(crate::works::sockets::break_refusal(&j.hs.server.world, (socket[0], socket[1], socket[2])).is_some());
    j
}

/// Plan §S9-9: S9-1's joined Keystone and stone pins rerun on the protocol that serves joined holds (v113 since
/// the merge; v111 on `tier3-s9`): still refused, with no free item.
#[test]
fn a_joined_keystone_and_stone_are_still_refused_with_no_free_item_after_s9_9() {
    assert!(crate::protocol::PROTOCOL_VERSION >= 113, "the protocol with ItemAction::Work served (111 on tier3-s9, 113 at its merge, 114 with S6b-2)");
    a_joined_client_refuses_a_keystone_or_stone_placement_before_taking_it();
    a_forced_mirror_keystone_is_refused_with_no_grant_no_block_and_the_shadow_unchanged();
    a_forced_strict_keystone_is_refused_before_staging_and_its_window_is_unchanged();
    a_forced_mirror_or_strict_plaque_or_ribbon_placement_is_refused();
}
