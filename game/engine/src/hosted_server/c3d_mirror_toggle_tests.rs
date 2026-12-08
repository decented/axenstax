//! C3d run 20 — a Mirror joiner's typed `ToggleBlock` (run 19) keeps the
//! Mirror window order exactly as before: it neither depends on nor moves
//! the window boundary (run-19 review HIGH-1).
use super::c3d_door_tests::{mirror_joined, stand_door, MirrorJoined};
use super::*;
use crate::transport::ClientTransport as _;
use crate::action_identity::ActionFate;
use crate::block::OAK_DOOR;
use crate::meta::Facing;

/// The game loop's Mirror toggle arm, without pumping: one reserved
/// `ToggleBlock` (hotbar slot 0), `FlipEach` predicted in its own world.
fn click(m: &mut MirrorJoined, cell: [i32; 3]) {
    let expected = m.world.get_block(cell[0], cell[1], cell[2]);
    crate::strict_doors::reserve_toggle(&mut m.rc, &m.world, cell, expected, 0).expect("reserved and sent");
    for (c, meta) in crate::strict_doors::toggle_metas(&m.world, cell, crate::strict_doors::OpenRule::FlipEach) {
        m.world.set_meta((c[0], c[1], c[2]), meta);
    }
}

fn open(world: &crate::world::World, c: [i32; 3]) -> bool { crate::block_shape::is_open(world.meta_at(c[0], c[1], c[2])) }

/// Run-19 review HIGH-1: five toggles in one burst (the item-action budget
/// is four, so the fifth waits a tick), then an input reporting a newer
/// window event the client applied (a grant) — the server applies it
/// before the fifth toggle runs. The toggle reads no window: it is served,
/// the seat is never torn down, and the door ends where the client has it.
#[test]
fn c3d_mirror_toggle_that_waits_past_a_window_boundary_move_is_served() {
    let mut m = mirror_joined("mirror-toggle-boundary");
    for w in [&mut m.hs.server.world, &mut m.world] { stand_door(w, [41, 80, 40], Facing::North); }
    let i = m.rc.player_index().expect("joined") as usize;
    let base = m.rc.applied_window_boundary();
    for _ in 0..5 { click(&mut m, [41, 80, 40]); }
    m.hs.grant_to_joiner(i, [crate::item::ItemStack::new_block(crate::block::DIRT, 1)]);
    let event = m.hs.server.players[i].window_events.last_sent();
    assert!(event > base, "the grant is a newer window event");
    m.rc.note_window_event(event);
    m.rc.send_input(&protocol::InputPacket { health: 20.0, ..Default::default() }); // alive (0 reports a death)
    for _ in 0..6 { m.pump(); }
    assert!(!m.hs.disconnected[i], "an honest Mirror joiner is never torn down by its own door click");
    assert_eq!(m.fates, vec![ActionFate::Accepted; 5], "all five toggles served");
    assert_eq!(m.hs.server.world.get_block(41, 80, 40), OAK_DOOR);
    for y in [80, 81] {
        assert!(open(&m.hs.server.world, [41, y, 40]), "five flips leave the server's half at y={y} open");
        assert!(open(&m.world, [41, y, 40]), "and the joiner's");
    }
}

/// C3d run 23 (run-22 review LOW-1): five toggles in one burst (the item
/// budget is four, so the fifth waits a tick), then an input breaking the
/// door, all read in one tick: the input waits behind the deferred toggle,
/// so every click is served on the door before the break removes it — the
/// click is never overtaken by an edit made after it.
#[test]
fn c3d_mirror_deferred_toggle_is_not_overtaken_by_a_later_input() {
    let mut m = mirror_joined("mirror-toggle-overtaken");
    for w in [&mut m.hs.server.world, &mut m.world] { stand_door(w, [41, 80, 40], Facing::North); }
    let i = m.rc.player_index().expect("joined") as usize;
    for _ in 0..5 { click(&mut m, [41, 80, 40]); }
    let air = |y: i32| protocol::BlockChange { x: 41, y, z: 40, new_block: crate::block::AIR, meta: 0 };
    for y in [80, 81] { m.world.set_block(41, y, 40, crate::block::AIR); }
    m.rc.send_input(&protocol::InputPacket { block_changes: vec![air(80), air(81)], health: 20.0, ..Default::default() }.with_paid_claims());
    for _ in 0..6 { m.pump(); }
    assert!(!m.hs.disconnected[i], "never torn down");
    assert_eq!(m.fates, vec![ActionFate::Accepted; 5], "all five clicks served before the later break");
    for y in [80, 81] { assert_eq!(m.hs.server.world.get_block(41, y, 40), crate::block::AIR, "then the break removed the half at y={y}"); }
}

/// Run-19 review MEDIUM-1: a Mirror toggle waits behind the joiner's
/// waiting edits, as every other Mirror request does. Six edits in one
/// input (four stone, then a door's two halves: the edit budget is four, so
/// the door waits a tick), then a click on that door: the server places the
/// door first and opens it — never judges the toggle against the world
/// before the client's own earlier edits.
#[test]
fn c3d_mirror_toggle_waits_behind_the_joiners_waiting_edits() {
    let mut m = mirror_joined("mirror-toggle-after-edits");
    let i = m.rc.player_index().expect("joined") as usize;
    let bottom = crate::meta::with_facing(0, Facing::North);
    let change = |x: i32, y: i32, z: i32, new_block, meta| protocol::BlockChange { x, y, z, new_block, meta };
    let edits = vec![
        change(39, 80, 40, crate::block::STONE, 0),
        change(39, 80, 41, crate::block::STONE, 0),
        change(39, 80, 39, crate::block::STONE, 0),
        change(40, 80, 42, crate::block::STONE, 0),
        change(42, 80, 41, OAK_DOOR, bottom),
        change(42, 81, 41, OAK_DOOR, crate::use_edits::door_top_meta(bottom)),
    ];
    for e in &edits {
        m.world.set_block(e.x, e.y, e.z, e.new_block);
        m.world.set_meta((e.x, e.y, e.z), e.meta);
    }
    m.rc.send_input(&protocol::InputPacket { block_changes: edits, health: 20.0, ..Default::default() }.with_paid_claims());
    click(&mut m, [42, 80, 41]);
    for _ in 0..6 { m.pump(); }
    assert!(!m.hs.disconnected[i], "never torn down");
    assert_eq!(m.fates, vec![ActionFate::Accepted], "the toggle is served after the door it opens was placed");
    for y in [80, 81] {
        assert_eq!(m.hs.server.world.get_block(42, y, 41), OAK_DOOR, "the waiting edit placed the half at y={y}");
        assert!(open(&m.hs.server.world, [42, y, 41]), "and the toggle opened it");
        assert!(open(&m.world, [42, y, 41]), "as the joiner has it");
    }
}

/// Run 20 (with HIGH-1): a live Mirror toggle whose base predates a
/// whole-window `Replace` the client hadn't applied (here a correction
/// `Replace` queued after the click — a Strict-only path driven on a Mirror
/// seat; run 21 adds the Mirror case that happens, the join sync, below) is SERVED, not superseded: it read
/// nothing from the window and the client predicted nothing in it, so
/// there is nothing for the `Replace` to make stale. The door opens on both
/// copies; the seat is never torn down.
#[test]
fn c3d_mirror_toggle_made_before_a_replace_is_served() {
    let mut m = mirror_joined("mirror-toggle-pre-replace");
    for w in [&mut m.hs.server.world, &mut m.world] { stand_door(w, [41, 80, 40], Facing::North); }
    let i = m.rc.player_index().expect("joined") as usize;
    let base = m.rc.applied_window_boundary();
    click(&mut m, [41, 80, 40]);
    m.hs.queue_correction_replace(i);
    assert!(m.hs.server.players[i].window_events.predates_replace(base), "the click's base predates the Replace");
    for _ in 0..6 { m.pump(); }
    assert!(!m.hs.disconnected[i], "never torn down");
    assert_eq!(m.fates, vec![ActionFate::Accepted], "served, not superseded");
    for y in [80, 81] {
        assert!(open(&m.hs.server.world, [41, y, 40]), "the server's half at y={y} is open");
        assert!(open(&m.world, [41, y, 40]), "and the joiner's");
    }
}

/// C3d run 21 (run-20 review LOW-4) — the Mirror case that happens: a
/// toggle clicked in the first round trip after the join, before the client
/// has applied the join sync's whole-window `Replace` (sent by the join's
/// own `send_inventory_sync` to a returning joiner or one with a kit,
/// `hosted_server.rs` join path; a fresh guest gets none, so the test sends
/// it as the join does). This harness never applies window events, so the
/// click's base predates it. It reads no window, so it is served, never
/// superseded or torn down.
#[test]
fn c3d_mirror_toggle_before_the_join_replace_is_applied_is_served() {
    let mut m = mirror_joined("mirror-toggle-pre-join-replace");
    for w in [&mut m.hs.server.world, &mut m.world] { stand_door(w, [41, 80, 40], Facing::North); }
    let i = m.rc.player_index().expect("joined") as usize;
    let fold = crate::window_events::effective_window_and_debt(&m.hs.server.players[i]);
    m.hs.send_inventory_sync(i, fold.window, fold.debt);
    let base = m.rc.applied_window_boundary();
    assert!(m.hs.server.players[i].window_events.predates_replace(base), "the click's base predates the join sync's Replace");
    click(&mut m, [41, 80, 40]);
    for _ in 0..6 { m.pump(); }
    assert!(!m.hs.disconnected[i], "never torn down");
    assert_eq!(m.fates, vec![ActionFate::Accepted], "served, not superseded");
    for y in [80, 81] { assert!(open(&m.hs.server.world, [41, y, 40]) && open(&m.world, [41, y, 40]), "open on both at y={y}"); }
}

// ─── Carrier narrow fix, note 20b: config ops during the death sync ──────

use super::pack_tests::{carrier::ClientModel, Rig};
use crate::pack_wire::{PackNote, PackOperation};
use crate::window::WindowClick;

fn kill(hs: &mut HostedServer, i: usize) {
    let sp = &mut hs.server.players[i];
    sp.combat.health = 0.0;
    sp.combat.dead = true;
}

/// A Mirror joiner with an opened pack dies. Before its client applies the
/// death sync, it makes `op` (advertising the PRE-Replace boundary, so the
/// guard sees `death_replace` still set), changing its own window by
/// `local`. It then applies the death sync, respawns, and presses Open on
/// the pack with its own digest. Returns the rig, the model, the server's
/// `window_refused` tally change, and the Open's result.
fn op_before_death_sync(tag: &str, seed: impl Fn(&mut Rig, &mut ClientModel), op: protocol::WireWindowOp, local: impl Fn(&mut ClientModel)) -> (Rig, ClientModel, u32, crate::pack_wire::PackResult) {
    let (mut rig, mut model) = Rig::opened(tag, None);
    seed(&mut rig, &mut model);
    let i = rig.joiner.i;
    kill(&mut rig.hs, i);
    rig.hs.tick();
    let death_sync = rig.heard();
    let pre_replace = rig.joiner.applied;
    let replace = rig.hs.server.players[i].window_events.death_replace.expect("the death sync is queued");
    assert!(pre_replace < replace, "the op advertises the pre-Replace boundary");
    let refused_before = rig.hs.server.players[i].possession.window_refused;
    local(&mut model);
    let pkt = protocol::WindowOpPacket { op_seq: 1, op, digest: model.digest(&rig.hs.server.registry), events_applied: pre_replace, touched: Vec::new(), claims: Vec::new(), client_ok: true };
    rig.joiner.client.send_to_server(&protocol::serialize_packet(protocol::PacketType::WindowOp, &pkt));
    rig.hs.tick();
    assert!(rig.hs.server.players[i].window_events.death_replace.is_some(), "the death sync still waits");
    let refused = rig.hs.server.players[i].possession.window_refused - refused_before;
    assert!(rig.absorb(&mut model, death_sync).is_none());
    rig.hs.server.players[i].dead_ticks = crate::server::MIN_DEAD_TICKS_BEFORE_RESPAWN;
    rig.joiner.client.send_to_server(&protocol::serialize_packet(protocol::PacketType::Respawn, &()));
    rig.hs.tick();
    assert!(rig.hs.server.players[i].is_present_and_alive(), "respawned");
    let later = rig.heard();
    assert!(rig.absorb(&mut model, later).is_none());
    // The steed walks over to the respawned joiner.
    let sp = &rig.hs.server.players[i];
    let at = sp.player.pos + crate::camera::forward_from(sp.yaw, 0.0) * 1.5;
    rig.hs.server.ecs.get::<&mut crate::entity::Position>(rig.entity).unwrap().0 = at;
    let press = rig.press(&model, PackOperation::Open);
    let heard = rig.dispatch(&press);
    let opened = rig.deliver(&mut model, heard);
    assert!(!rig.hs.disconnected[i]);
    (rig, model, refused, opened)
}

#[test]
fn lock_toggled_before_death_sync_still_admits_the_next_pack_action() {
    let toggle = protocol::WireWindowOp::Click(WindowClick::ToggleLock { slot: 3 });
    let (rig, model, refused, opened) = op_before_death_sync("carrier-20b-lock", |_, _| {}, toggle, |m| m.w.inv.set_locked_from(&[3]));
    assert_eq!(refused, 0, "the lock toggle is served during the death sync");
    assert_eq!(model.w.inv.locked_indices(), vec![3]);
    assert_eq!(rig.hs.server.players[rig.joiner.i].inventory.locked_indices(), vec![3], "both copies hold the lock");
    assert_eq!(opened.note, PackNote::Done, "the next pack action is admitted");
}

#[test]
fn refill_set_before_death_sync_still_admits_the_next_pack_action() {
    let on = !crate::inventory::Inventory::new().auto_refill;
    let (rig, model, refused, opened) = op_before_death_sync("carrier-20b-refill", |_, _| {}, protocol::WireWindowOp::SetAutoRefill { on }, move |m| m.w.inv.auto_refill = on);
    assert_eq!(refused, 0, "the refill setting is served during the death sync");
    assert_eq!(model.w.inv.auto_refill, on);
    assert_eq!(rig.hs.server.players[rig.joiner.i].inventory.auto_refill, on, "both copies hold the setting");
    assert_eq!(opened.note, PackNote::Done, "the next pack action is admitted");
}

/// Control: a holding op made in the same window (a real stack picked up)
/// is still discarded; the death's grave keeps the stack, nothing else moves.
#[test]
fn holding_op_during_death_replace_is_still_discarded() {
    let dirt = crate::item::ItemStack::new_block(crate::block::DIRT, 5);
    let seed = |rig: &mut Rig, model: &mut ClientModel| {
        rig.hs.server.players[rig.joiner.i].inventory.set_slot(0, Some(crate::item::ItemStack::new_block(crate::block::DIRT, 5)));
        model.w.inv.set_slot(0, Some(crate::item::ItemStack::new_block(crate::block::DIRT, 5)));
    };
    let pick = protocol::WireWindowOp::Click(WindowClick::Slot { slot: 0, right: false });
    let (rig, model, refused, _) = op_before_death_sync("carrier-20b-holding", seed, pick, |m| { m.w.cursor = m.w.inv.take_slot(0); });
    assert_eq!(refused, 1, "the holding op is discarded");
    let sp = &rig.hs.server.players[rig.joiner.i];
    assert!(sp.inventory.slots_iter().all(|s| s.is_none()) && sp.cursor.is_none(), "the respawned host copy holds nothing");
    assert!(model.w.inv.slots_iter().all(|s| s.is_none()) && model.w.cursor.is_none(), "the client's copy holds nothing");
    let graves: u32 = rig.hs.server.world.iter_graves().flat_map(|(_, grave)| grave.slots.iter().flatten()).filter(|s| s.item == dirt.item).map(|s| u32::from(s.count)).sum();
    let floor = rig.floor(&dirt.item);
    assert_eq!(graves + floor, 5, "the five dirt went to the grave (or its spill) once");
}
