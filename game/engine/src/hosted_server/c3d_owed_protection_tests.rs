//! Tier 3 S2 (T §7.5; review s2b4a item 4 and 5) — what a Strict guest's seat does while the
//! correction of a refused protected action is owed. On a REAL `RemoteClient` joined to a Strict
//! `HostedServer` (the `c3d_client_edit_tests` rig), a guest in a member's place keeps breaking the
//! member's torch: the first refusal's correction goes at once, a retry inside the interval owes
//! the next. Then:
//! - an action judged on the client's window (a chest open, a slot move, a placement from a slot
//!   the two copies disagree on) waits at the head until the owed correction goes, then is
//!   superseded, never refused or torn down;
//! - configuration (`OpenPlayer`, `SetAutoRefill`) is served without comparing its digest;
//! - an own-block break, judged on the server's copy of a slot both copies agree on, is served;
//! - protection corrections are at least 20 ticks apart whatever the client interleaves, and a
//!   later whole-window `Replace` settles what was owed.
use super::c3d_client_edit_tests::{Joined, CELLS};
use super::c3d_places_tests::{fate, strict_guest};
use crate::action_identity::ActionFate;
use crate::block::{AIR, CHEST, DIRT, STONE, TORCH};
use crate::crafting::{Tool, ToolMaterial, ToolType};
use crate::item::{Item, ItemStack};
use crate::remote_client::ConnectionState;
use crate::window::WindowClick;

/// The specified interval between two protection corrections to one seat (T §7.5), written out
/// rather than read from the production constant.
const INTERVAL: u64 = 20;

fn connected(j: &Joined) -> bool {
    matches!(j.rc.state, ConnectionState::Connected { .. })
}

fn assert_apart(ticks: &[u64], what: &str) {
    for pair in ticks.windows(2) {
        assert!(pair[1] - pair[0] >= INTERVAL, "{what}: two {} ticks apart: {ticks:?}", pair[1] - pair[0]);
    }
}

/// A Strict guest in a member's place, the member's torch at `CELLS[0]` (on both worlds), a chest
/// at `CELLS[1]`, and the guest's own stone at `CELLS[2]`; then the torch broken once (its
/// correction goes at once) and again inside the interval (its correction is owed). The client
/// has predicted a wear the server never made.
fn owed(tag: &str) -> Joined {
    let (torch, chest, mine) = (CELLS[0], CELLS[1], CELLS[2]);
    let (mut j, me, founder) = strict_guest(tag);
    j.hs.server.world.place_player_block_as(torch[0], torch[1], torch[2], TORCH, Some(&founder));
    j.world.set_block(torch[0], torch[1], torch[2], TORCH);
    for world in [&mut j.hs.server.world, &mut j.world] {
        world.set_block(chest[0], chest[1], chest[2], CHEST);
        world.set_block(mine[0], mine[1], mine[2], STONE);
    }
    j.hs.server.world.place_player_block_as(mine[0], mine[1], mine[2], STONE, Some(&me));
    j.harvest(torch, 1);
    j.pump();
    j.pump();
    assert_eq!(j.sp().strict_corrections.protection_sent_ticks().len(), 1, "the first refusal's correction went at once");
    j.harvest(torch, 1);
    j.pump();
    assert_eq!(j.sp().strict_corrections.protection_sent_ticks().len(), 1, "the retry's correction is owed");
    assert_ne!(j.client_digest(), j.server_digest(), "the client predicted a wear the server did not make");
    j
}

#[derive(Clone, Copy, Debug)]
enum FollowUp {
    ChestOpen,
    OpenPlayer,
    AutoRefill,
    OwnBreak,
    SlotMove,
}

/// Review s2b4a items 4 and 5 (I1, I2) — after a refused protected retry, each of a chest open,
/// opening the player inventory, an auto-refill change, an own-block break and a slot move, sent
/// before the interval is up: the seat stays connected, no correction counts towards `FellBehind`,
/// and the windows match in the end. The open and the move wait and are superseded; the two
/// configuration ops are served without their digest; the own-block break is served.
#[test]
fn a_strict_guests_follow_ups_after_a_refused_protected_retry_stay_connected_and_uncounted() {
    for follow in [FollowUp::ChestOpen, FollowUp::OpenPlayer, FollowUp::AutoRefill, FollowUp::OwnBreak, FollowUp::SlotMove] {
        let mut j = owed(&format!("owed-{follow:?}"));
        match follow {
            FollowUp::ChestOpen => j.ui.open_container_joined(&mut j.rc, CELLS[1], &j.inv, &j.armour, &j.offhand).expect("reserved and sent"),
            FollowUp::OpenPlayer => assert!(j.ui.open_joined(&mut j.rc, None, &mut j.inv, &mut j.armour, &mut j.offhand, &j.reg).expect("reserved and sent")),
            FollowUp::AutoRefill => {
                j.inv.auto_refill = !j.inv.auto_refill;
                j.ui.sync_auto_refill_joined(&mut j.rc, &j.inv, &j.armour, &j.offhand).expect("reserved and sent");
            }
            FollowUp::OwnBreak => {
                j.harvest(CELLS[2], 1);
            }
            FollowUp::SlotMove => {
                let eye = j.sp().player.eye_pos();
                let ctx = crate::window::ClickCtx::new(false, j.ui.station(), eye, |_| AIR);
                for click in [WindowClick::Slot { slot: 0, right: false }, WindowClick::Slot { slot: 5, right: false }] {
                    j.ui.apply_joined_click(&mut j.rc, &mut j.inv, &mut j.armour, &mut j.offhand, &click, &ctx, &j.reg).expect("reserved and sent");
                }
            }
        }
        let action = j.newest_header();
        let mut seen = None;
        for tick in 0..30 {
            j.pump();
            assert!(connected(&j), "{follow:?}: still connected {tick} ticks on");
            seen = seen.or(fate(&j, action));
        }
        let expected = match follow {
            FollowUp::ChestOpen | FollowUp::SlotMove => ActionFate::Superseded,
            FollowUp::OpenPlayer | FollowUp::AutoRefill | FollowUp::OwnBreak => ActionFate::Accepted,
        };
        assert_eq!(seen, Some(expected), "{follow:?}");
        assert_eq!(j.sp().strict_corrections.counted(), 0, "{follow:?}: no correction counted towards the rate bound");
        j.assert_honest(&format!("{follow:?} after a refused protected retry"));
        if matches!(follow, FollowUp::AutoRefill) {
            assert_eq!(j.sp().inventory.auto_refill, j.inv.auto_refill, "the setting was served on the server's copy");
        }
        if matches!(follow, FollowUp::OwnBreak) {
            assert_eq!(j.hs.server.world.get_block(CELLS[2][0], CELLS[2][1], CELLS[2][2]), AIR, "the own block broke");
        }
        assert_apart(j.sp().strict_corrections.protection_sent_ticks(), &format!("{follow:?}"));
        assert_eq!(j.hs.server.world.get_block(CELLS[0][0], CELLS[0][1], CELLS[0][2]), TORCH, "{follow:?}: the torch stands");
    }
}

/// I3 — an honest client's held action completes within 20 ticks: a chest open sent while the
/// correction is owed is not judged until the owed correction goes, and is superseded in the very
/// tick it goes, at most 20 ticks after it was first held.
#[test]
fn a_strict_guests_held_chest_open_completes_when_the_owed_correction_goes() {
    let mut j = owed("owed-held-open");
    j.ui.open_container_joined(&mut j.rc, CELLS[1], &j.inv, &j.armour, &j.offhand).expect("reserved and sent");
    let open = j.newest_header();
    j.pump();
    let held_at = j.hs.server.tick_counter;
    assert_eq!(fate(&j, open), None, "held, not judged");
    let mut done_at = None;
    for _ in 0..30 {
        j.pump();
        if fate(&j, open).is_some() {
            done_at = Some(j.hs.server.tick_counter);
            break;
        }
    }
    let done_at = done_at.expect("the held open completed");
    let sent = j.sp().strict_corrections.protection_sent_ticks().to_vec();
    assert_eq!(fate(&j, open), Some(ActionFate::Superseded));
    assert!(done_at - held_at <= INTERVAL, "held from tick {held_at} to tick {done_at}");
    assert_eq!(sent.len(), 2, "one owed correction went: {sent:?}");
    // `tick_counter` is read after the tick that ran, so the tick a correction is sent on is one less.
    assert_eq!(sent[1] + 1, done_at, "the open completed in the tick the owed correction went: {sent:?}");
    assert!(connected(&j));
    j.assert_honest("a held open");
}

/// I3, I4 — a sustained pattern: every tick for 200 ticks the guest breaks the member's torch (its
/// client predicting the break whether or not the last undo has arrived) and opens a chest. Every
/// whole-window `Replace` the seat is sent is at least 20 ticks after the one before, compared
/// against the literal 20; the held queue stays bounded; nothing is counted or torn down.
#[test]
fn a_strict_guests_protected_break_and_chest_open_every_tick_keep_replacements_twenty_ticks_apart() {
    let (mut j, chest) = (owed("owed-flood"), CELLS[1]);
    let torch = CELLS[0];
    let mut longest = 0usize;
    for tick in 0..200 {
        j.world.set_block(torch[0], torch[1], torch[2], TORCH);
        j.harvest(torch, 1);
        j.ui.open_container_joined(&mut j.rc, chest, &j.inv, &j.armour, &j.offhand).expect("reserved and sent");
        j.pump();
        longest = longest.max(j.sp().action_queue.as_ref().map_or(0, |q| q.len()));
        assert!(connected(&j), "still connected at tick {tick}");
    }
    for _ in 0..40 {
        j.pump();
    }
    j.assert_honest("200 ticks of protected breaks and chest opens");
    assert_eq!(j.sp().strict_corrections.counted(), 0, "no correction counted towards the rate bound");
    // Two actions a tick, held at most 20 ticks (40), drained at the per-tick budgets (four edit
    // credits and eight window ops) once the owed correction goes; 37 when this was written.
    assert!(longest <= 64, "the held queue stays bounded: {longest}");
    // Every whole-window replacement from the first protection correction on (the join's sync
    // before it is not one).
    let first = j.sp().strict_corrections.protection_sent_ticks()[0];
    let replaces: Vec<u64> = j.sp().window_events.replace_ticks().iter().copied().filter(|t| *t >= first).collect();
    assert!(replaces.len() >= 5, "corrections went as they came due: {replaces:?}");
    assert_apart(&replaces, "whole-window replacements");
    assert_apart(j.sp().strict_corrections.protection_sent_ticks(), "protection corrections");
    assert_eq!(j.hs.server.world.get_block(torch[0], torch[1], torch[2]), TORCH, "the torch stands");
}

/// I1 for an edit — the client's predicted wear broke its pickaxe (one durability point left) on
/// the refused retry, so a grant lands in that slot on the client's copy and in the next one on
/// the server's. A placement from that slot claims a block the server's copy of the slot does not
/// hold: judged, it would be an ordinary refusal counted towards `FellBehind`. It waits for the
/// owed correction and is superseded instead.
#[test]
fn a_strict_guests_placement_from_a_slot_its_copies_disagree_on_waits_for_the_owed_correction() {
    let (torch, mine, free) = (CELLS[0], CELLS[1], CELLS[2]);
    let (mut j, me, founder) = strict_guest("owed-grant-slot");
    let mut worn = Tool::new(ToolType::Pickaxe, ToolMaterial::Stone);
    worn.durability = 1;
    j.inv.set_slot(1, Some(ItemStack { item: Item::Tool(worn), count: 1 }));
    j.hs.server.players[j.i].inventory.set_slot(1, Some(ItemStack { item: Item::Tool(worn), count: 1 }));
    j.hs.server.world.place_player_block_as(torch[0], torch[1], torch[2], TORCH, Some(&founder));
    j.world.set_block(torch[0], torch[1], torch[2], TORCH);
    j.world.set_block(mine[0], mine[1], mine[2], DIRT);
    j.hs.server.world.place_player_block_as(mine[0], mine[1], mine[2], DIRT, Some(&me));
    j.harvest(torch, 1);
    j.pump();
    j.pump();
    j.harvest(torch, 1);
    j.pump();
    assert!(j.inv.slot(1).is_none(), "the client's predicted wear broke its pickaxe");
    assert!(j.sp().inventory.slot(1).is_some(), "the server's is whole: the correction is owed");
    // The guest's own dirt, by hand from an empty slot both copies agree on: served.
    j.harvest(mine, 2);
    let own = j.newest_header();
    j.pump();
    assert_eq!(fate(&j, own), Some(ActionFate::Accepted), "an own-block break is served");
    assert_eq!(j.inv.slot(1).map(|s| s.item.clone()), Some(Item::Block(DIRT)), "the yield landed in the freed slot on the client");
    assert!(matches!(j.sp().inventory.slot(1).map(|s| &s.item), Some(Item::Tool(_))), "and beside the pickaxe on the server");
    j.place(free, 1);
    let placed = j.newest_header();
    let mut seen = None;
    for tick in 0..30 {
        j.pump();
        assert!(connected(&j), "still connected {tick} ticks on");
        seen = seen.or(fate(&j, placed));
    }
    assert_eq!(seen, Some(ActionFate::Superseded), "the placement waited and was superseded, never refused");
    assert_eq!(j.sp().strict_corrections.counted(), 0, "no correction counted towards the rate bound");
    assert_eq!(j.hs.server.world.get_block(free[0], free[1], free[2]), AIR, "nothing was placed");
    j.assert_honest("a placement from a slot the copies disagreed on");
}

/// A whole-window `Replace` sent after the refusal settles the owed correction: a stale-world
/// refusal (a Drift, its own counted correction) goes first, and a chest open on the corrected
/// window is then served at once, with no second protection correction sent for nothing.
#[test]
fn an_ordinary_correction_after_a_refused_protected_retry_settles_what_was_owed() {
    let mut j = owed("owed-settled");
    let mine = CELLS[2];
    // The server's cell changes under the client (it still sees its stone): a Drift.
    j.hs.server.world.set_block(mine[0], mine[1], mine[2], DIRT);
    j.harvest(mine, 1);
    let drift = j.newest_header();
    j.pump();
    assert_eq!(fate(&j, drift), Some(ActionFate::Refused), "the Drift is refused");
    assert_eq!(j.sp().strict_corrections.counted(), 1, "with its own counted correction");
    j.pump();
    j.ui.open_container_joined(&mut j.rc, CELLS[1], &j.inv, &j.armour, &j.offhand).expect("reserved and sent");
    let open = j.newest_header();
    j.pump();
    assert_eq!(fate(&j, open), Some(ActionFate::Accepted), "served at once on the corrected window");
    for _ in 0..30 {
        j.pump();
    }
    assert_eq!(j.sp().strict_corrections.protection_sent_ticks().len(), 1, "no protection correction went for nothing");
    assert!(connected(&j));
    j.assert_honest("an open after an ordinary correction");
}

/// Review of the B4 fix steps (item 6b) — the gate's `DoorPlace` arm. While a protection correction is owed, a typed
/// door placement from a slot whose copies disagree (the client holds a door there, the server's copy holds nothing)
/// waits at the head and is superseded: never refused, never counted towards the rate bound, nothing placed. The
/// control: a slot both copies hold a door in is judged on the server's copy and served at once.
#[test]
fn a_strict_guests_door_placement_waits_when_its_copies_disagree_and_is_served_when_they_agree() {
    let bottom = [43, 80, 40];
    for agree in [false, true] {
        let mut j = owed(&format!("owed-door-{agree}"));
        j.inv.set_slot(3, Some(super::c3d_door_tests::doors(1)));
        if agree {
            j.hs.server.players[j.i].inventory.set_slot(3, Some(super::c3d_door_tests::doors(1)));
        }
        j.place_door(bottom, 3, crate::meta::Facing::North);
        let action = j.newest_header();
        let mut seen = None;
        for tick in 0..30 {
            j.pump();
            assert!(connected(&j), "agree={agree}: still connected {tick} ticks on");
            seen = seen.or(fate(&j, action));
        }
        let (expected, block) = if agree { (ActionFate::Accepted, crate::block::OAK_DOOR) } else { (ActionFate::Superseded, AIR) };
        assert_eq!(seen, Some(expected), "agree={agree}");
        assert_eq!(j.hs.server.world.get_block(bottom[0], bottom[1], bottom[2]), block, "agree={agree}: the door on the server");
        assert_eq!(j.sp().strict_corrections.counted(), 0, "agree={agree}: no correction counted towards the rate bound");
        j.assert_honest(&format!("a door placement, copies agreeing: {agree}"));
    }
}

/// Review of the B4 fix steps (item 6b) — the gate's mined-tool clause. A break whose claimed hand is what the server's
/// slot holds by item reference (a tool is named by its tier alone) but whose mined tool is of another kind there (the
/// client holds a stone pickaxe in the slot, the server's copy a stone shovel) is judged on a window the server never
/// made: it waits and is superseded, uncounted, and the guest's block stands. The control: the same tool on both copies
/// is served and the block breaks.
#[test]
fn a_strict_guests_break_with_a_tool_its_copies_disagree_on_waits_and_is_served_when_they_agree() {
    let mine = CELLS[2];
    let tool = |t| ItemStack { item: Item::Tool(Tool::new(t, ToolMaterial::Stone)), count: 1 };
    for agree in [false, true] {
        let mut j = owed(&format!("owed-tool-{agree}"));
        j.inv.set_slot(3, Some(tool(ToolType::Pickaxe)));
        j.hs.server.players[j.i].inventory.set_slot(3, Some(tool(if agree { ToolType::Pickaxe } else { ToolType::Shovel })));
        j.harvest(mine, 3);
        let action = j.newest_header();
        let mut seen = None;
        for tick in 0..30 {
            j.pump();
            assert!(connected(&j), "agree={agree}: still connected {tick} ticks on");
            seen = seen.or(fate(&j, action));
        }
        let (expected, block) = if agree { (ActionFate::Accepted, AIR) } else { (ActionFate::Superseded, STONE) };
        assert_eq!(seen, Some(expected), "agree={agree}");
        assert_eq!(j.hs.server.world.get_block(mine[0], mine[1], mine[2]), block, "agree={agree}: the guest's own block on the server");
        assert_eq!(j.sp().strict_corrections.counted(), 0, "agree={agree}: no correction counted towards the rate bound");
    }
}
