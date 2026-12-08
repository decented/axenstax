//! The real joiner death window and Hearth return in both inventory modes.
use glam::Vec3;

use super::c3d_client_edit_tests::{Joined, joined_in};
use crate::action_identity::InventoryMode;
use crate::block;
use crate::container_window::CorrectionDebt;
use crate::entity::ItemEntity;
use crate::item::{Item, ItemStack};
use crate::places::state::PlaceKey;
use crate::remote_client::OwnLifeEvent;
use crate::server::{MIN_DEAD_TICKS_BEFORE_RESPAWN, ServerPlayer};
use crate::test_integration::quiet_nights::hamlet;

const MODES: [InventoryMode; 2] = [InventoryMode::Mirror, InventoryMode::Strict];
const HEARTH: [i32; 3] = [44, 80, 40];
const HEARTH_FEET: Vec3 = Vec3::new(44.5, 81.0, 40.5);
const BED: Vec3 = Vec3::new(48.5, 80.0, 40.5);
const PLACE: PlaceKey = PlaceKey::new(2, 2);

fn rig(name: &str, mode: InventoryMode) -> Joined {
    let mut j = joined_in(name, &[(0, ItemStack::new_block(block::GLASS, 4))], false, mode);
    j.hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
    hamlet(&mut j.hs.server.world, HEARTH);
    j.hs.server.players[j.i].spawn_pos = BED;
    j
}

fn die(j: &mut Joined) {
    j.rc.pending_life_events.clear();
    assert!(j.hs.server.report_player_death(j.i));
    j.pump();
    assert!(j.hs.server.players[j.i].combat.dead);
    assert_eq!(j.rc.pending_life_events.iter().filter(|e| matches!(e, OwnLifeEvent::Died(..))).count(), 1);
}

fn respawn(j: &mut Joined) -> Vec3 {
    j.hs.server.players[j.i].dead_ticks = MIN_DEAD_TICKS_BEFORE_RESPAWN;
    j.rc.send_respawn();
    j.pump();
    let at = j.rc.pending_life_events.iter().find_map(|event| match event {
        OwnLifeEvent::Respawned { at, .. } => Some(*at),
        _ => None,
    }).expect("the joiner is told where it respawned");
    assert_eq!(j.hs.server.players[j.i].player.pos, at);
    assert!(j.hs.server.players[j.i].hearth_return.is_none());
    assert!(!j.hs.server.players[j.i].combat.dead);
    at
}

fn no_grave(j: &Joined) {
    assert!(j.hs.server.world.iter_graves().next().is_none());
    assert!(!j.rc.pending_life_events.iter().any(|e| matches!(e, OwnLifeEvent::GraveAt(_))));
}

#[test]
fn dying_in_a_hamlet_keeps_everything_and_makes_no_grave() {
    for mode in MODES {
        let mut j = rig("hearth-death-window", mode);
        let stone = Item::Block(block::STONE);
        let owed = if mode == InventoryMode::Mirror { 3 } else { 0 };
        if owed > 0 {
            j.hs.server.players[j.i].window_events.debt =
                CorrectionDebt::from_entries(vec![(stone.clone(), owed)]).unwrap();
        }
        let offhand = ItemStack::new_block(block::TORCH, 2);
        j.offhand = Some(offhand.clone());
        j.hs.server.players[j.i].offhand = Some(offhand.clone());
        let grant = ItemStack::new_block(block::DIRT, 5);
        j.hs.grant_to_joiner(j.i, [grant.clone()]);
        let drops = j.hs.server.ecs.query::<&ItemEntity>().iter().count();
        die(&mut j);
        no_grave(&j);
        assert_eq!(j.hs.server.ecs.query::<&ItemEntity>().iter().count(), drops);
        assert_eq!(j.inv.slot(0).unwrap().count, 4);
        assert_eq!(j.offhand.as_ref(), Some(&offhand));
        assert_eq!(j.inbox.debt.owed(&stone), owed);

        let calendar = j.hs.server.calendar_id;
        let mut saved = crate::joiner_save::JoinerSave::capture(&j.hs.server.players[j.i], calendar);
        // The transport fixture joins as a guest. Its unrelated personal record
        // is session-only; exercise the persisted window and vitals here.
        saved.personal = None;
        let restored = crate::joiner_save::JoinerSave::decode(&saved.encode().unwrap()).unwrap();
        assert_eq!(restored.debt().unwrap().owed(&stone), owed);
        let window = restored.window().unwrap();
        assert_eq!(window.offhand, Some(offhand));
        assert_eq!(window.inv.slots_iter().flatten().filter(|s| s.item == grant.item).map(|s| u16::from(s.count)).sum::<u16>(), 5);
        let mut restarted = ServerPlayer::new(BED);
        restored.restore_vitals(&mut restarted, calendar);
        assert!(restarted.combat.dead);
        assert!(restarted.hearth_return.is_none());
        assert!(restarted.last_hearth_return_tick.is_none());
    }
}

#[test]
fn a_safe_death_returns_the_body_at_the_hearth_not_the_bed() {
    for mode in MODES {
        let mut j = rig("hearth-death-return", mode);
        die(&mut j);
        assert_eq!(respawn(&mut j), HEARTH_FEET);
        assert_eq!(j.hs.server.players[j.i].spawn_pos, BED);
        assert!(j.hs.server.players[j.i].last_hearth_return_tick.is_some());
    }
}

#[test]
fn a_death_deep_under_a_hamlet_returns_at_its_hearth_with_everything_and_refilled() {
    for mode in MODES {
        let mut j = rig("hearth-death-underground", mode);
        let sp = &mut j.hs.server.players[j.i];
        sp.player.pos.y = 5.0;
        sp.combat.hunger = 1;
        sp.combat.breath.air = 1;
        die(&mut j);
        no_grave(&j);
        assert_eq!(respawn(&mut j), HEARTH_FEET);
        let sp = &j.hs.server.players[j.i];
        assert_eq!(sp.combat.health, sp.combat.max_health);
        assert_eq!(sp.combat.hunger, sp.combat.max_hunger);
        assert_eq!(sp.combat.breath.air, crate::survival::MAX_AIR_TICKS);
        assert_eq!(j.inv.slot(0).unwrap().count, 4);
    }
}

#[test]
fn the_hearth_chosen_at_death_is_kept_through_the_respawn_delay() {
    for mode in MODES {
        let mut j = rig("hearth-death-delay", mode);
        die(&mut j);
        j.rc.send_respawn();
        j.pump();
        assert!(j.hs.server.players[j.i].combat.dead);
        j.hs.server.world.places.places.get_mut(&PLACE).unwrap().life = 0;
        assert_eq!(respawn(&mut j), HEARTH_FEET);
    }
}

#[test]
fn a_hearth_with_no_dry_standing_sends_the_body_to_its_bed() {
    for mode in MODES {
        for fire in [false, true] {
            let mut j = rig("hearth-death-hazard", mode);
            let radius = crate::spawn_safety::SEARCH_RADIUS;
            let [x, y, z] = HEARTH;
            let bed = Vec3::new(28.5, 80.0, 40.5);
            j.hs.server.players[j.i].spawn_pos = bed;
            j.hs.server.world.set_block(28, 79, 40, block::STONE);
            j.hs.server.loaded_columns.insert((1, 2));
            for dx in -radius..=radius {
                for dz in -radius..=radius {
                    j.hs.server.world.set_block(x + dx, y + 1, z + dz, block::LAVA);
                }
            }
            if fire {
                j.hs.server.world.set_block(x, y + 1, z, block::FIRE);
            }
            die(&mut j);
            assert_eq!(respawn(&mut j), bed, "fire={fire}, {mode:?}");
            assert!(j.hs.server.players[j.i].last_hearth_return_tick.is_none());
            assert_eq!(j.inv.slot(0).unwrap().count, 4);
        }
    }
}

#[test]
fn dying_again_within_200_ticks_of_a_hearth_return_sends_the_body_to_its_bed() {
    for mode in MODES {
        let mut j = rig("hearth-death-loop", mode);
        die(&mut j);
        assert_eq!(respawn(&mut j), HEARTH_FEET);
        let last = j.hs.server.players[j.i].last_hearth_return_tick;
        hamlet(&mut j.hs.server.world, [200, 80, 40]);
        j.hs.server.players[j.i].player.pos = Vec3::new(200.5, 81.0, 40.5);
        j.rc.cancel_respawn_resend();
        die(&mut j);
        no_grave(&j);
        assert_eq!(respawn(&mut j), BED);
        assert_eq!(j.hs.server.players[j.i].last_hearth_return_tick, last);
    }
}

#[test]
fn a_refounded_place_does_not_receive_an_earlier_hearth_return() {
    for mode in MODES {
        let mut j = rig("hearth-death-incarnation", mode);
        die(&mut j);
        let old = j.hs.server.world.places.places.remove(&PLACE).unwrap().incarnation;
        j.hs.server.world.set_block(HEARTH[0], HEARTH[1], HEARTH[2], block::AIR);
        hamlet(&mut j.hs.server.world, HEARTH);
        assert_ne!(j.hs.server.world.places.places[&PLACE].incarnation, old);
        assert_eq!(respawn(&mut j), BED);
    }
}

#[test]
fn hearth_return_state_is_cleared_on_enter_and_slot_release() {
    let mut j = rig("hearth-death-release", InventoryMode::Mirror);
    die(&mut j);
    let choice = j.hs.server.players[j.i].hearth_return.expect("the pending return");
    j.hs.server.players[j.i].last_hearth_return_tick = Some(10);
    j.hs.release_slot(j.i, None);
    let slot = &mut j.hs.server.players[j.i];
    assert!(slot.hearth_return.is_none(), "before the slot is reused");
    assert!(slot.last_hearth_return_tick.is_none());
    slot.hearth_return = Some(choice);
    slot.last_hearth_return_tick = Some(10);
    slot.enter_world();
    assert!(slot.hearth_return.is_none());
    assert!(slot.last_hearth_return_tick.is_none());
}

#[test]
fn a_keep_inventory_death_outside_a_hamlet_keeps_the_window_and_clears_debt() {
    let mut j = rig("hearth-death-ordinary-keep", InventoryMode::Mirror);
    j.hs.server.world.keep_inventory = true;
    j.hs.server.players[j.i].player.pos.x = 200.5;
    let stone = Item::Block(block::STONE);
    let debt = CorrectionDebt::from_entries(vec![(stone, 3)]).unwrap();
    j.inbox.debt = debt.clone();
    j.hs.server.players[j.i].window_events.debt = debt;
    die(&mut j);
    no_grave(&j);
    assert!(j.inbox.debt.is_empty());
    assert!(crate::window_events::effective_window_and_debt(&j.hs.server.players[j.i]).debt.is_empty());
    assert_eq!(j.inv.slot(0).unwrap().count, 4);
}


#[test]
fn a_village_without_a_hearth_returns_at_its_current_anchor() {
    let mut j = rig("village-death-return", InventoryMode::Mirror);
    let world = &mut j.hs.server.world;
    let place = world.places.places.get_mut(&PLACE).unwrap();
    place.kind = crate::places::state::PlaceKind::Village;
    place.hearth = None;
    world.set_block(HEARTH[0], HEARTH[1], HEARTH[2], block::AIR);
    world.village_anchors.insert((0, 0), [41, 80, 40]);
    die(&mut j);
    j.hs.server.world.village_anchors.insert((0, 0), [42, 80, 40]);
    assert_eq!(respawn(&mut j), Vec3::new(42.5, 80.0, 40.5));
}


#[test]
fn a_reported_death_keeps_its_window_if_the_hearth_is_removed_before_settlement() {
    let mut j = rig("hearth-death-same-poll", InventoryMode::Mirror);
    let stone = Item::Block(block::STONE);
    j.hs.server.players[j.i].window_events.debt =
        CorrectionDebt::from_entries(vec![(stone.clone(), 2)]).unwrap();
    assert!(j.hs.server.report_player_death(j.i));
    // An operator edit or a Places beat can change the Place before the
    // existing end-of-tick grant and window settlement.
    j.hs.server.world.places.places.remove(&PLACE);
    j.hs.server.world.set_block(HEARTH[0], HEARTH[1], HEARTH[2], block::AIR);
    j.pump();
    no_grave(&j);
    assert_eq!(j.inv.slot(0).unwrap().count, 4);
    assert_eq!(j.inbox.debt.owed(&stone), 2);
    assert_eq!(respawn(&mut j), BED);
}

#[test]
fn the_hearth_search_continues_past_a_burning_neighbour_to_a_dry_alcove() {
    let mut j = rig("hearth-death-alcove", InventoryMode::Mirror);
    die(&mut j);
    let [x, y, z] = HEARTH;
    let radius = crate::spawn_safety::SEARCH_RADIUS;
    let world = &mut j.hs.server.world;
    for dx in -radius..=radius {
        for dz in -radius..=radius {
            world.set_block(x + dx, y + 4, z + dz, block::LAVA);
            if [(0, -1), (-1, 0)].contains(&(dx, dz)) {
                world.set_block(x + dx, y, z + dz, block::STONE);
                world.set_block(x + dx, y + 1, z + dz, block::AIR);
                world.set_block(x + dx, y + 2, z + dz, block::AIR);
            } else {
                world.set_block(x + dx, y + 1, z + dz, block::LAVA);
            }
        }
    }
    world.set_block(x, y + 1, z - 1, block::FIRE);
    assert_eq!(respawn(&mut j), Vec3::new(43.5, 81.0, 40.5));
}

// ── Tier 3 S9-9 piece 3: the authority's word on a joiner's death (`DiedOf.kept_at_hearth`) ──

/// A Hamlet ten chunk columns east of the joiner's floor (its footprint 8..=16, the joiner's column 2 outside it).
const FAR_HEARTH: [i32; 3] = [44 + 160, 80, 40];
const FAR: PlaceKey = PlaceKey::new(12, 2);

fn far_rig(name: &str, mode: InventoryMode) -> Joined {
    let mut j = joined_in(name, &[(0, ItemStack::new_block(block::GLASS, 4))], false, mode);
    j.hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
    hamlet(&mut j.hs.server.world, FAR_HEARTH);
    assert_eq!(crate::places::boons::safe_at(&j.hs.server.world.places, 40, 40), None, "no footprint covers the joiner");
    j
}

/// The far Hamlet's Great Work halo over chunk columns `min_cx..=20` (rows 0..=5), as `works::raise::rebuild_halos`
/// would set it on the beat a Work is raised.
fn halo(j: &mut Joined, min_cx: i32) {
    let incarnation = j.hs.server.world.places.places[&FAR].incarnation;
    j.hs.server.world.places.set_halos(vec![crate::places::state::Halo { source: FAR, incarnation, min: (min_cx, 0), max: (20, 5) }]);
}

fn kept_word(j: &Joined) -> Option<bool> {
    j.rc.pending_life_events.iter().find_map(|e| match e {
        OwnLifeEvent::Died(_, kept) => Some(*kept),
        _ => None,
    }).expect("the joiner is told of its death")
}

/// The halo turns on in the very tick the joiner dies (the completion beat): the authority keeps the death by the
/// halo and says so, in both modes; with the halo gone, the next death is not kept, and says that too.
#[test]
fn a_joiner_dying_on_the_completion_beat_is_told_what_the_authority_decided() {
    for mode in MODES {
        let mut j = far_rig("works-died-beat", mode);
        halo(&mut j, 0);
        die(&mut j);
        assert_eq!(kept_word(&j), Some(true), "{mode:?}: kept by the halo, and told so");
        no_grave(&j);
        assert_eq!(j.inv.slot(0).map(|s| s.count), Some(4), "{mode:?}: the bag stays");
        respawn(&mut j);
        j.hs.server.world.places.set_halos(Vec::new());
        j.hs.server.players[j.i].player.pos = Vec3::new(40.5, 80.0, 40.5);
        die(&mut j);
        assert_eq!(kept_word(&j), Some(false), "{mode:?}: no halo, not kept, and told so");
        assert!(j.hs.server.world.iter_graves().next().is_some(), "{mode:?}: the bag went to a grave");
    }
}

/// The joiner steps into a halo in the frame it dies, before any Place view could reach it: its own view says
/// nothing covers it, and the authority's word (kept) is what it is told.
#[test]
fn a_joiner_dying_on_the_interest_change_frame_is_told_what_the_authority_decided() {
    for mode in MODES {
        let mut j = far_rig("works-died-interest", mode);
        halo(&mut j, 3);
        for _ in 0..crate::places_wire::BEAT_TICKS + 2 {
            j.pump();
        }
        j.hs.server.players[j.i].player.pos = Vec3::new(48.5, 80.0, 40.5);
        assert_eq!(crate::places_client::safe_at(j.rc.remote_places(), 48, 40), None, "{mode:?}: its view knows no cover");
        die(&mut j);
        assert_eq!(kept_word(&j), Some(true), "{mode:?}: the authority kept it by the halo, and said so");
        no_grave(&j);
    }
}
