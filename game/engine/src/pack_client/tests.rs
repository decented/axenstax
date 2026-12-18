//! Private bodies survive the actual canonical installation boundary.
use super::*;
use crate::{action_identity::InventoryMode, container_window::CorrectionDebt, pack_wire::PackWindow, window_events::EffectiveWindow};

fn empty() -> EffectiveWindow {
    EffectiveWindow { inv: crate::inventory::Inventory::new(), armour: Default::default(), cursor: None, grid: Default::default(), offhand: None }
}
fn apply(window: &mut EffectiveWindow, packet: &PackWindow, uses: &crate::use_edits::SentUses, debt: &mut CorrectionDebt, mode: InventoryMode) -> Result<(), String> {
    apply_canonical_window(&mut WindowMut { inv: &mut window.inv, armour: &mut window.armour, offhand: &mut window.offhand, cursor: &mut window.cursor, grid: &mut window.grid, container: None }, packet, &crate::block::BlockRegistry::new(), uses, debt, mode)
}
fn plan(stack: &ItemStack) -> &crate::plan::PlanData {
    let Item::Plan(body) = &stack.item else { panic!("canonical place lost its Plan") };
    body
}

#[test]
fn d2c2_canonical_pack_moves_held_body_and_retains_pending_use_body_in_both_modes() {
    for mode in [InventoryMode::Mirror, InventoryMode::Strict] {
        let _root = crate::save::WorldsRootGuard::new(&format!("d2c2-canonical-custody-{mode:?}"));
        let mut held = crate::plan::PlanData::debug_3x3_stone();
        held.name = "Exact held pack fence body".into();
        let encoded = bincode::serialize(&held).unwrap();
        let marker = crate::plan::marker(&held);
        let original_allocation = held.cells.as_ptr();
        let mut window = empty();
        window.inv.auto_refill = false;
        window.inv.set_locked_from(&[3]);
        window.inv.set_slot(3, Some(ItemStack { item: Item::Plan(Box::new(held)), count: 1 }));
        let mut history = crate::use_edits::SentUses::default();
        let mut pending = crate::plan::PlanData::debug_3x3_stone();
        pending.name = "Pending use remains owned across pack fence".into();
        let pending_encoded = bincode::serialize(&pending).unwrap();
        let pending_marker = crate::plan::marker(&pending);
        history.record(crate::use_edits::UseRecord { cell: [1, 2, 3], kind: 0, slot: 0, cost: Some(Item::Plan(Box::new(pending))), landed: None, made_at: 1, hand: crate::hands::Hand::Main });
        let mut canonical = empty();
        canonical.cursor = Some(ItemStack { item: Item::Plan(Box::new(crate::plan::PlanData::marker_placeholder(marker, true))), count: 1 });
        let packet = PackWindow::capture(&canonical, &CorrectionDebt::default(), &crate::block::BlockRegistry::new()).unwrap();
        apply(&mut window, &packet, &history, &mut CorrectionDebt::default(), mode).unwrap();
        let actual = plan(window.cursor.as_ref().unwrap());
        assert_eq!(actual.cells.as_ptr(), original_allocation, "a real held body moves ownership rather than being recreated from its marker");
        assert_eq!(bincode::serialize(actual).unwrap(), encoded);
        assert!(window.inv.slot(3).is_none());
        assert!(!window.inv.auto_refill);
        assert_eq!(window.inv.is_locked(3), mode == InventoryMode::Mirror);
        assert_eq!(bincode::serialize(history.private_plans().next().unwrap()).unwrap(), pending_encoded, "canonical installation never retires pending use history");
        assert_eq!(bincode::serialize(&crate::plan_store::resolve(marker).unwrap()).unwrap(), encoded);
        assert_eq!(bincode::serialize(&crate::plan_store::resolve(pending_marker).unwrap()).unwrap(), pending_encoded, "history body retention completes before physical replacement");
        // A later window can remove the last held place only after its exact
        // body has already become recoverable in the checked local store.
        let cleared = PackWindow::capture(&empty(), &CorrectionDebt::default(), &crate::block::BlockRegistry::new()).unwrap();
        apply(&mut window, &cleared, &history, &mut CorrectionDebt::default(), mode).unwrap();
        assert!(window.cursor.is_none());
        assert_eq!(bincode::serialize(&crate::plan_store::resolve(marker).unwrap()).unwrap(), encoded);
    }
}

#[test]
fn d2c2_canonical_unknown_marker_and_wrong_develop_state_stay_honest_stubs() {
    let _root = crate::save::WorldsRootGuard::new("d2c2-canonical-stubs");
    let mut body = crate::plan::PlanData::debug_3x3_stone();
    body.name = "Known body with a different develop state".into();
    crate::plan_store::remember_checked(&body, 0).unwrap();
    let marker = crate::plan::marker(&body);
    for mode in [InventoryMode::Mirror, InventoryMode::Strict] {
        let mut canonical = empty();
        canonical.inv.set_slot(2, Some(ItemStack { item: Item::Plan(Box::new(crate::plan::PlanData::marker_placeholder([0xD2; 32], true))), count: 1 }));
        canonical.cursor = Some(ItemStack { item: Item::Plan(Box::new(crate::plan::PlanData::marker_placeholder(marker, false))), count: 1 });
        let packet = PackWindow::capture(&canonical, &CorrectionDebt::default(), &crate::block::BlockRegistry::new()).unwrap();
        let mut window = empty();
        apply(&mut window, &packet, &Default::default(), &mut Default::default(), mode).unwrap();
        let unknown = plan(window.inv.slot(2).unwrap());
        assert_eq!(crate::plan::marker(unknown), [0xD2; 32]);
        assert!(unknown.marker.is_some() && unknown.cells.is_empty());
        let latent = plan(window.cursor.as_ref().unwrap());
        assert_eq!(crate::plan::marker(latent), marker);
        assert!(!latent.develop_state.is_developed());
        assert!(latent.marker.is_some() && latent.cells.is_empty(), "a cached developed body cannot replace a latent marker");
    }
}

#[test]
fn d2c2_canonical_retention_failure_leaves_every_physical_place_unchanged() {
    for mode in [InventoryMode::Mirror, InventoryMode::Strict] {
        let _root = crate::save::WorldsRootGuard::new(&format!("d2c2-canonical-retain-failure-{mode:?}"));
        let mut body = crate::plan::PlanData::debug_3x3_stone();
        body.name = "x".repeat(crate::action_capacity::MAX_PRIVATE_BODY_BYTES + 1);
        let mut window = empty();
        window.inv.set_slot(7, Some(ItemStack { item: Item::Plan(Box::new(body)), count: 1 }));
        window.cursor = Some(ItemStack::new_block(crate::block::STONE, 3));
        let before = bincode::serialize(&(window.inv.slots_iter().collect::<Vec<_>>(), &window.cursor, &window.grid, &window.armour)).unwrap();
        let packet = PackWindow::capture(&empty(), &Default::default(), &crate::block::BlockRegistry::new()).unwrap();
        let mut debt = CorrectionDebt::default();
        assert!(apply(&mut window, &packet, &Default::default(), &mut debt, mode).is_err(), "an unstorable private body must refuse before the canonical replacement");
        assert_eq!(bincode::serialize(&(window.inv.slots_iter().collect::<Vec<_>>(), &window.cursor, &window.grid, &window.armour)).unwrap(), before);
        assert!(debt.is_empty());
    }
}

/// Off-hand review M1: a canonical window replaces the off-hand too (so it
/// repairs drift there), and a held Plan body moves into and out of the
/// off-hand as it does for the cursor.
#[test]
fn a_canonical_window_installs_the_off_hand_and_moves_its_plan_body() {
    for mode in [InventoryMode::Mirror, InventoryMode::Strict] {
        let _root = crate::save::WorldsRootGuard::new(&format!("offhand-canonical-{mode:?}"));
        let registry = crate::block::BlockRegistry::new();
        // Drift: the client shows stone where the canonical window holds a torch.
        let mut window = empty();
        window.offhand = Some(ItemStack::new_block(crate::block::STONE, 3));
        let mut canonical = empty();
        canonical.offhand = Some(ItemStack::new_block(crate::block::TORCH, 2));
        let packet = PackWindow::capture(&canonical, &CorrectionDebt::default(), &registry).unwrap();
        apply(&mut window, &packet, &Default::default(), &mut CorrectionDebt::default(), mode).unwrap();
        assert_eq!(window.offhand, canonical.offhand, "the canonical off-hand is installed");
        // A held body in the off-hand moves to the cursor the canonical window names.
        let mut held = crate::plan::PlanData::debug_3x3_stone();
        held.name = format!("Off-hand body {mode:?}");
        let encoded = bincode::serialize(&held).unwrap();
        let marker = crate::plan::marker(&held);
        let allocation = held.cells.as_ptr();
        let mut window = empty();
        window.offhand = Some(ItemStack { item: Item::Plan(Box::new(held)), count: 1 });
        let mut canonical = empty();
        canonical.cursor = Some(ItemStack { item: Item::Plan(Box::new(crate::plan::PlanData::marker_placeholder(marker, true))), count: 1 });
        let packet = PackWindow::capture(&canonical, &CorrectionDebt::default(), &registry).unwrap();
        apply(&mut window, &packet, &Default::default(), &mut CorrectionDebt::default(), mode).unwrap();
        assert!(window.offhand.is_none());
        let moved = plan(window.cursor.as_ref().unwrap());
        assert_eq!(moved.cells.as_ptr(), allocation, "the off-hand's body moved to the cursor");
        assert_eq!(bincode::serialize(moved).unwrap(), encoded);
        // And back into the off-hand.
        let mut canonical = empty();
        canonical.offhand = Some(ItemStack { item: Item::Plan(Box::new(crate::plan::PlanData::marker_placeholder(marker, true))), count: 1 });
        let packet = PackWindow::capture(&canonical, &CorrectionDebt::default(), &registry).unwrap();
        apply(&mut window, &packet, &Default::default(), &mut CorrectionDebt::default(), mode).unwrap();
        assert!(window.cursor.is_none());
        let back = plan(window.offhand.as_ref().unwrap());
        assert_eq!(back.cells.as_ptr(), allocation, "the body moved into the off-hand");
        assert_eq!(bincode::serialize(back).unwrap(), encoded);
    }
}

/// Carrier narrow fix (notes 19, 20a): Strict installs every current-life
/// result; Mirror installs only an accepted one.
#[test]
fn carrier_install_decision_matrix() {
    use crate::action_identity::ActionFate::*;
    for fate in [Accepted, Refused, NormalisedAcceptedNoop, CancelledNoop, Superseded] {
        assert!(installs_canonical(InventoryMode::Strict, fate), "Strict installs {fate:?}");
        assert_eq!(installs_canonical(InventoryMode::Mirror, fate), fate == Accepted, "Mirror and {fate:?}");
    }
}

/// A failed repair evicts the warm cache entry. The real Close must still
/// finish while the path stays blocked, without losing any private body.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn d2c2_blocked_close_requires_a_matching_destination_for_each_held_plan() {
    use crate::{action_identity::ActionFate, plan::PlanData, plan_store};
    for mode in [InventoryMode::Mirror, InventoryMode::Strict] {
        let _root = crate::save::WorldsRootGuard::new(&format!("d2c2-blocked-close-{mode:?}"));
        let registry = crate::block::BlockRegistry::new();
        let mut held = PlanData::debug_3x3_stone();
        held.name = format!("Private byre {mode:?}");
        let id = crate::plan::marker(&held);
        let stack = |body| ItemStack { item: Item::Plan(body), count: 1 };
        let mut bag = empty();
        bag.inv.set_slot(8, Some(stack(Box::new(held.clone()))));
        bag.offhand = Some(stack(Box::new(held.clone())));
        let original = plan(bag.inv.slot(8).unwrap()).cells.as_ptr();
        let answer = |second| {
            let mut canonical = empty();
            canonical.cursor = Some(stack(Box::new(PlanData::marker_placeholder(id, true))));
            canonical.grid[0][1] = second;
            PackWindow::capture(&canonical, &CorrectionDebt::default(), &registry).unwrap()
        };
        let install = |w: &mut EffectiveWindow, packet: &PackWindow, fate, carrier, history: &crate::use_edits::SentUses| {
            install_window(&mut WindowMut { inv: &mut w.inv, armour: &mut w.armour, offhand: &mut w.offhand, cursor: &mut w.cursor, grid: &mut w.grid, container: None },
                packet, fate, &registry, history, &mut Default::default(), mode, carrier)
        };

        plan_store::remember_checked(&held, 0).unwrap();
        let path = plan_store::root_for_test().join(hex::encode(id));
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        let swapped = answer(Some(stack(Box::new(PlanData::marker_placeholder([35; 32], true)))));
        // Even an ordinary Accepted carrier must recheck before releasing a
        // body. This stale cache hit would otherwise accept a swapped marker.
        assert!(install(&mut bag, &swapped, ActionFate::Accepted, Carrier::Pack, &Default::default()).is_err());
        assert!(retain_pack_holdings(bag.inv.slots_iter().flatten(), &PackOperation::Open).is_err());
        retain_pack_holdings(bag.inv.slots_iter().flatten(), &PackOperation::Close { incarnation: 1 }).unwrap();
        let refused = install(&mut bag, &swapped, ActionFate::Refused, Carrier::PackClose, &Default::default());
        if mode == InventoryMode::Mirror { assert!(!refused.unwrap()); } else { assert!(refused.is_err()); }
        for invalid in [swapped, answer(None), answer(Some(stack(Box::new(PlanData::marker_placeholder(id, false)))))] {
            assert!(install(&mut bag, &invalid, ActionFate::Accepted, Carrier::PackClose, &Default::default()).is_err());
            assert_eq!(plan(bag.inv.slot(8).unwrap()).cells.as_ptr(), original);
            assert_eq!(plan(bag.offhand.as_ref().unwrap()), &held);
        }

        let both = answer(Some(stack(Box::new(PlanData::marker_placeholder(id, true)))));
        assert!(!can_move_all(&[(id, true, 2)], &both.decode_window(&registry).unwrap().window),
            "two single destinations cannot receive one stack of two");
        let mut history = crate::use_edits::SentUses::default();
        history.record(crate::use_edits::UseRecord { cell: [1, 2, 3], kind: 0, slot: 0, cost: Some(Item::Plan(Box::new(held.clone()))), landed: None, made_at: 1, hand: crate::hands::Hand::Main });
        assert!(install(&mut bag, &both, ActionFate::Accepted, Carrier::PackClose, &history).is_err());
        assert_eq!(history.private_plans().next(), Some(&held));
        assert!(install(&mut bag, &both, ActionFate::Accepted, Carrier::PackClose, &Default::default()).unwrap());
        assert!(bag.inv.slot(8).is_none() && bag.offhand.is_none());
        assert_eq!(plan(bag.cursor.as_ref().unwrap()).cells.as_ptr(), original);
        assert_eq!(plan(bag.grid[0][1].as_ref().unwrap()), &held);
        assert!(path.is_dir());
        std::fs::remove_dir(&path).unwrap();
        // Once a disappearing body can be retained, normal installation resumes.
        assert!(install(&mut bag, &answer(None), ActionFate::Accepted, Carrier::PackClose, &Default::default()).unwrap());
        assert_eq!(plan_store::resolve(id), Some(held));
        assert!(plan_store::is_held(id));
    }
}
