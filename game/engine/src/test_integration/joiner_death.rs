//! MP-A3 (2026-10-06) — a dead joiner stays dead on the server until they
//! choose Respawn.
//!
//! The server copy of a remote player used to revive itself 40 ticks after it
//! died (a BRIDGE: the server couldn't see the client's death-screen choice),
//! so while the joiner was still reading "You died" their server copy was
//! back on its feet — walking on queued input and vacuuming up the very items
//! the death had scattered. Now death is a state the server holds: no physics,
//! no pickups, no edits, invisible to mobs, until the joiner's client sends an
//! explicit `Respawn`. Every test drives a REAL 0-local-player `HostedServer`
//! over the in-process transport and reads what the joiner is actually sent.

use glam::Vec3;

use crate::block;
use crate::hosted_server::{HostedServer, RemoteTransport};
use crate::item::{Item, ItemStack, MaterialId};
use crate::protocol::{self, PlayerEventType};
use crate::transport::{ChannelClientTransport, ClientTransport};

use super::joiner_authority::{join_guest, join_guest_accept, send_guest_join, start_open_server};

pub(super) fn start_dedicated_server(tag: &str) -> HostedServer {
    let mut hs = HostedServer::start(
        0,
        format!("joiner-death-{tag}-{}", std::process::id()),
        42,
        0,
        RemoteTransport::WebSocket { port: 0 },
    )
    .expect("dedicated server starts");
    // These fixtures account for authored drops and graves, independently
    // of the world's wildlife and the products its timers now create.
    hs.server.ecs.clear();
    hs
}

/// What the joiner has been sent that these tests care about.
#[derive(Default)]
pub(super) struct Inbox {
    /// `(player_index, event)` for every PlayerEvent.
    pub(super) events: Vec<(u32, PlayerEventType)>,
    grants: usize,
    pub(super) syncs: Vec<protocol::InventorySyncPacket>,
    block_changes: Vec<protocol::BlockChange>,
}

impl Inbox {
    pub(super) fn drain(&mut self, client: &ChannelClientTransport) {
        while let Some(pkt) = client.try_recv_from_server() {
            let Some((ptype, payload)) = protocol::deserialize_header(&pkt) else { continue };
            match ptype {
                protocol::PacketType::PlayerEvent => {
                    if let Ok(e) = protocol::safe_deserialize::<protocol::PlayerEventPacket>(payload) {
                        self.events.push((e.player_index, e.event));
                    }
                }
                protocol::PacketType::InventoryGrant => self.grants += 1,
                protocol::PacketType::InventorySync => self.syncs.push(protocol::safe_deserialize(payload).unwrap()),
                protocol::PacketType::StateUpdate => {
                    if let Ok(s) = protocol::safe_deserialize::<protocol::StateUpdatePacket>(payload) {
                        self.block_changes.extend(s.block_changes);
                    }
                }
                _ => {}
            }
        }
    }

    pub(super) fn died(&self, slot: usize) -> usize {
        self.events
            .iter()
            .filter(|(i, e)| {
                *i as usize == slot
                    && matches!(e, PlayerEventType::Died | PlayerEventType::DiedOf { .. })
            })
            .count()
    }

    fn respawned(&self, slot: usize) -> Vec<Vec3> {
        self.events
            .iter()
            .filter(|(i, _)| *i as usize == slot)
            .filter_map(|(_, e)| match e {
                PlayerEventType::Respawned { x, y, z, .. } => Some(Vec3::new(*x, *y, *z)),
                _ => None,
            })
            .collect()
    }
}

pub(super) fn tick_n(hs: &mut HostedServer, client: &ChannelClientTransport, inbox: &mut Inbox, n: u32) {
    for _ in 0..n {
        hs.tick();
        inbox.drain(client);
    }
}

/// Send one ClientInput from the joiner.
pub(super) fn send_input(
    client: &ChannelClientTransport,
    tick: u64,
    at: Vec3,
    health: f32,
    move_forward: f32,
    edits: &[((i32, i32, i32), block::BlockId)],
) {
    let mut input = protocol::InputPacket {
        tick,
        x: at.x,
        y: at.y,
        z: at.z,
        health,
        move_forward,
        ..Default::default()
    };
    for &((x, y, z), b) in edits {
        input.block_changes.push(protocol::BlockChange { x, y, z, new_block: b, meta: 0 });
        input.edit_free.push(false);
    }
    client.send_to_server(&protocol::serialize_packet(protocol::PacketType::ClientInput, &input));
}

pub(super) fn send_respawn(client: &ChannelClientTransport) {
    client.send_to_server(&protocol::serialize_packet(protocol::PacketType::Respawn, &()));
}

/// Stand the joiner's server copy on a fresh stone floor far from anything,
/// so items dropped at its feet settle within pickup reach. Returns where it
/// stands.
pub(super) fn stand_on_floor(hs: &mut HostedServer, slot: usize) -> Vec3 {
    let (fx, fy, fz): (i32, i32, i32) = (40, 80, 40);
    hs.server.ensure_column_loaded(fx.div_euclid(16), fz.div_euclid(16));
    let world = &mut hs.server.world;
    for x in fx - 4..=fx + 4 {
        for z in fz - 4..=fz + 4 {
            world.set_block(x, fy - 1, z, block::STONE);
            for y in fy..=fy + 4 {
                world.set_block(x, y, z, block::AIR);
            }
        }
    }
    let at = Vec3::new(fx as f32 + 0.5, fy as f32, fz as f32 + 0.5);
    let p = &mut hs.server.players[slot].player;
    p.pos = at;
    p.velocity = Vec3::ZERO;
    p.reset_fall();
    // B2a — as if it had walked here: its client holds this column, so the
    // server's changes in it (a refused edit sent back) reach it.
    hs.hold_column_for_test(slot, crate::chunk_stream::column_of(at));
    at
}

fn scatter_bones_at(hs: &mut HostedServer, at: Vec3, stacks: u32) {
    for k in 0..stacks {
        crate::entity::spawn_item(
            &mut hs.server.ecs,
            at,
            ItemStack::new_material(MaterialId::Bone, 2),
            k.wrapping_mul(0x9E37_79B9),
        );
    }
}

fn bones_on_ground(hs: &HostedServer) -> u32 {
    hs.server
        .ecs
        .query::<&crate::entity::ItemEntity>()
        .iter()
        .filter(|(_, it)| it.stack.item == Item::Material(MaterialId::Bone))
        .map(|(_, it)| u32::from(it.stack.count))
        .sum()
}

#[test]
fn an_alive_joiner_picks_up_items_at_its_feet() {
    // The control for the next test: the rig really is within pickup reach.
    let mut hs = start_dedicated_server("alive-pickup");
    let (client, slot) = join_guest(&mut hs, "Alive");
    let mut inbox = Inbox::default();
    let at = stand_on_floor(&mut hs, slot);
    scatter_bones_at(&mut hs, at, 3);
    tick_n(&mut hs, &client, &mut inbox, 200);
    assert_eq!(bones_on_ground(&hs), 0, "a living joiner collects what lies at its feet");
    assert!(inbox.grants > 0, "and is granted it");
}

#[test]
fn a_dead_joiner_never_vacuums_up_its_scattered_items() {
    let mut hs = start_dedicated_server("dead-pickup");
    let (client, slot) = join_guest(&mut hs, "Fallen");
    let mut inbox = Inbox::default();
    let at = stand_on_floor(&mut hs, slot);
    // Killed on the server (a fall, drowning…): the server copy's own death.
    assert!(hs.server.players[slot].combat.take_damage(1000.0));
    scatter_bones_at(&mut hs, at, 3);

    tick_n(&mut hs, &client, &mut inbox, 200);

    assert!(hs.server.players[slot].combat.dead, "no revive on a timer");
    assert_eq!(bones_on_ground(&hs), 6, "the death drops stay on the ground for others");
    assert_eq!(inbox.grants, 0, "the dead joiner is granted nothing");
    assert_eq!(inbox.died(slot), 1, "the joiner is told it died — once");
    assert!(inbox.respawned(slot).is_empty(), "nobody asked to respawn");
}

#[test]
fn a_joiner_reporting_zero_health_is_dead_on_the_server_and_its_input_is_ignored() {
    let mut hs = start_dedicated_server("reported");
    let (client, slot) = join_guest(&mut hs, "Reporter");
    let mut inbox = Inbox::default();
    let at = stand_on_floor(&mut hs, slot);
    let cell = (at.x.floor() as i32 + 1, at.y as i32, at.z.floor() as i32);
    assert_eq!(hs.server.world.get_block(cell.0, cell.1, cell.2), block::AIR);

    // Killed in the joiner's own sim (a mob it runs): its input says so.
    send_input(&client, 1, at, 0.0, 0.0, &[]);
    tick_n(&mut hs, &client, &mut inbox, 1);
    assert!(hs.server.players[slot].combat.dead, "a reported death is taken");
    assert_eq!(hs.server.players[slot].combat.health, 0.0);

    // While dead: walking and building go nowhere.
    for t in 2..40 {
        let edits: &[((i32, i32, i32), block::BlockId)] =
            if t == 2 { &[(cell, block::STONE)] } else { &[] };
        send_input(&client, t, at, 0.0, 1.0, edits);
        tick_n(&mut hs, &client, &mut inbox, 1);
    }
    assert_eq!(hs.server.players[slot].player.pos, at, "a dead body doesn't walk");
    assert_eq!(hs.server.world.get_block(cell.0, cell.1, cell.2), block::AIR, "nor build");
    assert!(
        inbox
            .block_changes
            .iter()
            .any(|bc| (bc.x, bc.y, bc.z) == cell && bc.new_block == block::AIR),
        "the refused edit is sent back so the joiner's ghost block un-places"
    );

    // A reported recovery is NOT a respawn: health never comes back on the
    // client's say-so.
    send_input(&client, 50, at, 20.0, 0.0, &[]);
    tick_n(&mut hs, &client, &mut inbox, 5);
    assert!(hs.server.players[slot].combat.dead);
    assert_eq!(
        inbox.died(slot),
        1,
        "every death is handled once, including a reported death"
    );
}

#[test]
fn edits_made_in_the_tick_a_joiner_dies_still_land() {
    // The packet that reports the death also carries what the player did while
    // still alive that tick; only LATER packets are refused.
    let mut hs = start_dedicated_server("last-edit");
    let (client, slot) = join_guest(&mut hs, "LastBreath");
    let mut inbox = Inbox::default();
    let at = stand_on_floor(&mut hs, slot);
    let first = (at.x.floor() as i32 + 1, at.y as i32, at.z.floor() as i32);
    let second = (first.0, first.1 + 1, first.2);

    send_input(&client, 1, at, 0.0, 0.0, &[(first, block::STONE)]);
    tick_n(&mut hs, &client, &mut inbox, 1);
    assert!(hs.server.players[slot].combat.dead);
    assert_eq!(hs.server.world.get_block(first.0, first.1, first.2), block::STONE, "it landed");

    send_input(&client, 2, at, 0.0, 0.0, &[(second, block::STONE)]);
    tick_n(&mut hs, &client, &mut inbox, 1);
    assert_eq!(hs.server.world.get_block(second.0, second.1, second.2), block::AIR, "refused");
}

#[test]
fn a_dead_joiner_respawns_only_on_request_at_its_spawn_point() {
    let mut hs = start_dedicated_server("respawn");
    let (client, slot) = join_guest(&mut hs, "Phoenix");
    let mut inbox = Inbox::default();
    let spawn = hs.server.players[slot].spawn_pos;
    stand_on_floor(&mut hs, slot);
    send_input(&client, 1, Vec3::ZERO, 0.0, 0.0, &[]);
    tick_n(&mut hs, &client, &mut inbox, 200);
    assert!(hs.server.players[slot].combat.dead, "still dead after 200 ticks");
    assert!(inbox.respawned(slot).is_empty());

    send_respawn(&client);
    tick_n(&mut hs, &client, &mut inbox, 1);

    let sp = &hs.server.players[slot];
    assert!(!sp.combat.dead, "the request respawns them");
    assert_eq!(sp.combat.health, sp.combat.max_health);
    let at = sp.player.pos;
    assert_eq!((at.x, at.z), (spawn.x, spawn.z), "at their spawn point");
    let (bx, by, bz) = (at.x.floor() as i32, at.y as i32, at.z.floor() as i32);
    assert_eq!(hs.server.world.get_block(bx, by, bz), block::AIR, "feet in the open");
    assert_ne!(
        hs.server.world.get_block(bx, by - 1, bz),
        block::AIR,
        "standing on the ground, not dropped from the sky ({at:?})"
    );
    assert_eq!(inbox.respawned(slot), vec![at], "and the joiner is told where");
}

#[test]
fn a_respawn_request_from_a_living_joiner_is_ignored() {
    // Otherwise Respawn would be a free teleport home.
    let mut hs = start_dedicated_server("alive-respawn");
    let (client, slot) = join_guest(&mut hs, "Tourist");
    let mut inbox = Inbox::default();
    let at = stand_on_floor(&mut hs, slot);
    send_respawn(&client);
    tick_n(&mut hs, &client, &mut inbox, 1);
    assert_eq!(hs.server.players[slot].player.pos, at);
    assert!(inbox.respawned(slot).is_empty());
}

/// Creative never cancels a death that has happened. A joiner dead on the server
/// stays dead where it fell when the world switches to Creative (a host's
/// `/gamemode` reaches its server through `align_local_rules`, then
/// `GameServer::set_play_mode`); it used to stand up there, with no Respawn asked.
/// Its Respawn still brings it back.
#[test]
fn a_switch_to_creative_never_revives_a_dead_joiner() {
    let mut hs = start_dedicated_server("creative-switch");
    let (client, slot) = join_guest(&mut hs, "Fallen");
    let mut inbox = Inbox::default();
    let at = stand_on_floor(&mut hs, slot);
    assert!(hs.server.players[slot].combat.take_damage(1000.0));
    tick_n(&mut hs, &client, &mut inbox, 5);
    assert_eq!(inbox.died(slot), 1, "the joiner is told it died");

    hs.server.set_play_mode(crate::play_mode::PlayMode::Creative);
    tick_n(&mut hs, &client, &mut inbox, 30);
    let sp = &hs.server.players[slot];
    assert!(sp.combat.dead, "still dead: Creative does not revive it");
    assert_eq!(sp.player.pos, at, "the body stays where it fell");
    assert!(inbox.respawned(slot).is_empty(), "nobody asked to respawn");

    send_respawn(&client);
    tick_n(&mut hs, &client, &mut inbox, 1);
    assert!(!hs.server.players[slot].combat.dead, "its Respawn brings it back");
    assert_eq!(inbox.respawned(slot).len(), 1);
}

#[test]
fn mobs_do_not_target_a_dead_joiner() {
    let mut hs = start_dedicated_server("mobs");
    let (client, slot) = join_guest(&mut hs, "Bait");
    // Past its spawn protection (`spawn_protection`), as after 15 s in the world.
    crate::spawn_protection::disarm(&mut hs.server.players[slot]);
    let mut inbox = Inbox::default();
    let at = stand_on_floor(&mut hs, slot);
    let mob = crate::entity::spawn_mob(
        &mut hs.server.ecs,
        crate::mob::MobType::Brigand,
        at + Vec3::new(3.0, 0.0, 0.0),
    );
    let chasing = |hs: &mut HostedServer, client: &ChannelClientTransport, inbox: &mut Inbox| {
        hs.server.ecs.get::<&mut crate::mob_ai::MobAi>(mob).unwrap().state =
            crate::mob_ai::AiState::Idle { timer: 0 };
        tick_n(hs, client, inbox, 1);
        matches!(
            hs.server.ecs.get::<&crate::mob_ai::MobAi>(mob).unwrap().state,
            crate::mob_ai::AiState::Chase
        )
    };
    assert!(chasing(&mut hs, &client, &mut inbox), "control: a brigand chases a living joiner");

    send_input(&client, 1, at, 0.0, 0.0, &[]);
    assert!(!chasing(&mut hs, &client, &mut inbox), "a dead joiner is not a target");
    assert!(hs.server.players[slot].combat.dead);
}

#[test]
fn a_joiner_who_disconnects_while_dead_is_dropped_not_revived() {
    let mut hs = start_dedicated_server("dead-leave");
    let (client, slot) = join_guest(&mut hs, "Ghost");
    let mut inbox = Inbox::default();
    stand_on_floor(&mut hs, slot);
    send_input(&client, 1, Vec3::ZERO, 0.0, 0.0, &[]);
    tick_n(&mut hs, &client, &mut inbox, 1);
    assert!(hs.server.players[slot].combat.dead);

    drop(client);
    for _ in 0..200 {
        hs.tick();
    }
    assert!(hs.slot_is_free(slot), "the slot is dropped as usual");
    let sp = &hs.server.players[slot];
    assert!(!sp.connected && sp.combat.dead, "and nothing revives the body");
}

fn send_disconnect(client: &ChannelClientTransport) {
    client.send_to_server(&protocol::serialize_packet(protocol::PacketType::Disconnect, &()));
}

/// Kill the joiner by its own report and let the server hold it dead long
/// enough (>= 20 ticks) for a Respawn to be honoured.
fn die_and_wait(
    hs: &mut HostedServer,
    client: &ChannelClientTransport,
    inbox: &mut Inbox,
    at: Vec3,
) {
    send_input(client, 1, at, 0.0, 0.0, &[]);
    tick_n(hs, client, inbox, 25);
}

// ── The per-tick budget defers; it never drops (FU1) ────────────────────────

#[test]
fn a_respawn_behind_a_flood_of_packets_still_lands() {
    // The server reads at most `MAX_PACKETS_PER_TICK` (10) of a client's
    // packets a tick; the rest wait for the next, in arrival order. Respawn
    // is a control packet: it costs no budget, but it is never read ahead of
    // what was sent before it — here, inputs reporting zero health, which
    // would kill the joiner again if they were read after it. Dropped (as
    // past the budget it once was), the joiner would be dead on the server
    // for good while walking about its own respawned body.
    let mut hs = start_dedicated_server("respawn-flood");
    let (client, slot) = join_guest(&mut hs, "Flooded");
    let mut inbox = Inbox::default();
    let at = stand_on_floor(&mut hs, slot);
    die_and_wait(&mut hs, &client, &mut inbox, at);
    assert!(hs.server.players[slot].combat.dead);

    for t in 0..12 {
        send_input(&client, 100 + t, at, 0.0, 0.0, &[]);
    }
    send_respawn(&client); // the 13th packet this tick
    tick_n(&mut hs, &client, &mut inbox, 1);
    assert!(
        hs.server.players[slot].combat.dead,
        "the Respawn waits behind the two inputs the budget deferred"
    );
    tick_n(&mut hs, &client, &mut inbox, 1);

    assert!(!hs.server.players[slot].combat.dead, "the Respawn past the budget was honoured");
    assert_eq!(inbox.respawned(slot).len(), 1, "and the joiner was told");
    tick_n(&mut hs, &client, &mut inbox, 3);
    assert!(!hs.server.players[slot].combat.dead, "and nothing sent before it undid it");
}

#[test]
fn a_disconnect_behind_a_flood_of_packets_still_frees_the_slot() {
    let mut hs = start_dedicated_server("disconnect-flood");
    let (client, slot) = join_guest(&mut hs, "Leaver");
    let mut inbox = Inbox::default();
    let at = stand_on_floor(&mut hs, slot);
    for t in 0..12 {
        send_input(&client, 1 + t, at, 20.0, 0.0, &[]);
    }
    send_disconnect(&client);
    // Ten inputs this tick; the last two and the Disconnect the next.
    tick_n(&mut hs, &client, &mut inbox, 2);
    assert!(hs.slot_is_free(slot), "a Disconnect past the budget still releases the seat");
}

/// FU4a (FU3 verify L6) — control packets are free only up to
/// `FREE_CONTROL_PACKETS_PER_TICK` (8) a tick; past that each counts against
/// the read budget. A burst of 1,000 `Respawn`s in one fill used to be read
/// in a single tick; now it takes several, and what the client sent behind it
/// waits and is read after it, in order.
#[test]
fn a_burst_of_respawns_takes_several_ticks_and_what_follows_it_is_read_in_order() {
    let mut hs = start_dedicated_server("respawn-burst");
    let (client, slot) = join_guest(&mut hs, "Burster");
    let mut inbox = Inbox::default();
    let at = stand_on_floor(&mut hs, slot);
    let cell = (at.x.floor() as i32 + 1, at.y as i32, at.z.floor() as i32);
    for _ in 0..1_000 {
        send_respawn(&client);
    }
    send_input(&client, 1, at, 20.0, 0.0, &[(cell, block::STONE)]);
    send_input(&client, 2, at, 20.0, 0.0, &[(cell, block::GLASS)]);
    tick_n(&mut hs, &client, &mut inbox, 1);
    assert!(hs.inbound_len_for_test(slot) > 2, "one tick does not read the whole burst");
    assert_eq!(hs.server.players[slot].last_input_tick, 0, "and nothing behind it is read ahead of it");
    let mut ticks = 1;
    while hs.inbound_len_for_test(slot) > 0 {
        tick_n(&mut hs, &client, &mut inbox, 1);
        ticks += 1;
        assert!(ticks < 100, "the burst drains");
    }
    assert!(ticks >= 10, "the burst took several ticks, not {ticks}");
    assert_eq!(hs.server.players[slot].last_input_tick, 2, "the inputs behind it were read");
    assert_eq!(hs.server.world.get_block(cell.0, cell.1, cell.2), block::GLASS, "in order");
    assert!(!hs.slot_is_free(slot), "a burst under the byte bound is not a disconnect");
}

/// FU4a (FU3 verify L1) — edits a joiner made before it died, still waiting
/// past the edit budget when it dies, never land: not while it is dead, and
/// not after it respawns.
#[test]
fn edits_waiting_when_a_joiner_dies_never_land_even_after_it_respawns() {
    let mut hs = start_dedicated_server("dead-waiting");
    let (client, slot) = join_guest(&mut hs, "Unlucky");
    let mut inbox = Inbox::default();
    let at = stand_on_floor(&mut hs, slot);
    let (x, y, z) = (at.x.floor() as i32, at.y as i32 + 1, at.z.floor() as i32);
    let cells: Vec<(i32, i32, i32)> = (-2..=2).flat_map(|dx| [(x + dx, y, z + 1), (x + dx, y, z - 1)]).collect();
    let edits: Vec<_> = cells.iter().map(|&c| (c, block::STONE)).collect();
    let landed = |hs: &HostedServer| cells.iter().filter(|c| hs.server.world.get_block(c.0, c.1, c.2) == block::STONE).count();
    // One tick: ten edits (four land, six wait), then the input reporting the death.
    send_input(&client, 1, at, 20.0, 0.0, &edits);
    send_input(&client, 2, at, 0.0, 0.0, &[]);
    tick_n(&mut hs, &client, &mut inbox, 1);
    assert!(hs.server.players[slot].combat.dead);
    assert_eq!(landed(&hs), 4, "the budget's four landed while it was alive");
    tick_n(&mut hs, &client, &mut inbox, 25);
    send_respawn(&client);
    tick_n(&mut hs, &client, &mut inbox, 1);
    assert!(!hs.server.players[slot].combat.dead, "respawned");
    tick_n(&mut hs, &client, &mut inbox, 5);
    assert_eq!(landed(&hs), 4, "none of the waiting edits landed, dead or respawned");
    assert_eq!(hs.edit_queue_len_for_test(slot), 0);
}

/// FU4a (FU3 verify L1) — the stamp itself: each waiting edit group carries
/// the life it was made in (`ServerPlayer::respawns`, bumped when a respawn
/// is answered), and one from an earlier life is sent back, not applied.
/// (Today a joiner's waiting edits are already sent back on the first tick it
/// is dead, twenty ticks before a Respawn can be answered, so this drives the
/// stamp directly: a new life while edits wait.)
#[test]
fn a_waiting_edit_from_an_earlier_life_is_sent_back_not_applied() {
    let mut hs = start_dedicated_server("earlier-life");
    let (client, slot) = join_guest(&mut hs, "Reborn");
    let mut inbox = Inbox::default();
    let at = stand_on_floor(&mut hs, slot);
    let (x, y, z) = (at.x.floor() as i32, at.y as i32 + 1, at.z.floor() as i32);
    let cells: Vec<(i32, i32, i32)> = (-2..=2).flat_map(|dx| [(x + dx, y, z + 1), (x + dx, y, z - 1)]).collect();
    let edits: Vec<_> = cells.iter().map(|&c| (c, block::STONE)).collect();
    send_input(&client, 1, at, 20.0, 0.0, &edits);
    tick_n(&mut hs, &client, &mut inbox, 1);
    assert_eq!(hs.edit_queue_len_for_test(slot), 6, "four landed, six wait");
    hs.server.players[slot].respawns += 1; // as if a respawn were answered while they waited
    inbox.block_changes.clear();
    tick_n(&mut hs, &client, &mut inbox, 1);
    assert_eq!(hs.edit_queue_len_for_test(slot), 0);
    for c in &cells[4..] {
        assert_eq!(hs.server.world.get_block(c.0, c.1, c.2), block::AIR, "{c:?}: not applied");
        assert!(
            inbox.block_changes.iter().any(|bc| (bc.x, bc.y, bc.z) == *c && bc.new_block == block::AIR),
            "{c:?}: sent back, so the joiner's ghost goes"
        );
    }
}

#[test]
fn gameplay_packets_past_the_budget_wait_for_the_next_tick() {
    // FU1 — defer, don't drop: an edit in the 11th packet of a tick is
    // applied on the next one (it used to be thrown away).
    let mut hs = start_dedicated_server("budget-still-bites");
    let (client, slot) = join_guest(&mut hs, "Spammer");
    let mut inbox = Inbox::default();
    let at = stand_on_floor(&mut hs, slot);
    let cell = (at.x.floor() as i32 + 1, at.y as i32, at.z.floor() as i32);
    for t in 0..10 {
        send_input(&client, 1 + t, at, 20.0, 0.0, &[]);
    }
    send_input(&client, 50, at, 20.0, 0.0, &[(cell, block::STONE)]); // the 11th
    tick_n(&mut hs, &client, &mut inbox, 1);
    assert_eq!(
        hs.server.world.get_block(cell.0, cell.1, cell.2),
        block::AIR,
        "an edit in the 11th packet of a tick is not read that tick"
    );
    tick_n(&mut hs, &client, &mut inbox, 1);
    assert_eq!(
        hs.server.world.get_block(cell.0, cell.1, cell.2),
        block::STONE,
        "it waited for the next tick, and was applied then"
    );
}

/// FU1/FU3 (FU1 verify N1) — the one thing a client is disconnected for
/// sending: more than its inbound queue's hard bound, which no honest client
/// reaches. Bytes only (no packet count bound of its own), each packet charged
/// `transport::INBOUND_ENTRY_OVERHEAD` more, so a flood of tiny packets still
/// gets there.
#[test]
fn a_client_past_the_inbound_bound_is_disconnected_with_a_reason() {
    let mut hs = start_dedicated_server("inbound-bound");
    let (client, slot) = join_guest(&mut hs, "Flooder");
    let ping = protocol::serialize_packet(protocol::PacketType::Ping, &());
    let fits = crate::transport::MAX_INBOUND_BYTES / (ping.len() + crate::transport::INBOUND_ENTRY_OVERHEAD);
    for _ in 0..fits {
        client.send_to_server(&ping);
    }
    hs.tick();
    assert!(!hs.slot_is_free(slot), "a queue under the bound is kept ({fits} tiny packets)");
    // That tick read a catch-up's worth; this many more crosses the bound.
    for _ in 0..crate::hosted_server::CATCH_UP_PACKETS_PER_TICK + 2 {
        client.send_to_server(&ping);
    }
    hs.tick();
    assert!(hs.slot_is_free(slot), "past the bound the client is disconnected");
    let mut reason = None;
    while let Some(pkt) = client.try_recv_from_server() {
        if let Some((protocol::PacketType::JoinReject, payload)) = protocol::deserialize_header(&pkt) {
            reason = protocol::safe_deserialize::<protocol::JoinRejectPacket>(payload).ok().map(|r| r.reason);
        }
    }
    assert_eq!(
        reason.as_deref(),
        Some(crate::hosted_server::INBOUND_OVERFLOW_REASON),
        "and told why"
    );
}

/// FU3 (FU1 verify N6) — a closing client's last frame can land just after a
/// tick's fill, with the connection closing right behind it. The slot is
/// freed only once a fill that started after the close has run, so that
/// frame (here an input with an edit) is read, not lost.
#[test]
fn a_frame_that_lands_after_the_fill_is_read_before_its_closed_slot_is_freed() {
    let mut hs = start_dedicated_server("late-frame");
    let (client, late) = hs.attach_test_remote_late_frame();
    send_guest_join(&client, "Late");
    hs.tick();
    let slot = crate::hosted_server::tests::join_installed(&mut hs, &client, HostedServer::tick).player_index as usize;
    super::joiner_authority::settle_chunk_push(&mut hs, &client, HostedServer::tick);
    let at = stand_on_floor(&mut hs, slot);
    let cell = (at.x.floor() as i32 + 1, at.y as i32, at.z.floor() as i32);
    let mut last = protocol::InputPacket { tick: 1, x: at.x, y: at.y, z: at.z, health: 20.0, ..Default::default() };
    last.block_changes.push(protocol::BlockChange { x: cell.0, y: cell.1, z: cell.2, new_block: block::STONE, meta: 0 });
    last.edit_free.push(false);
    *late.lock().unwrap() = Some(protocol::serialize_packet(protocol::PacketType::ClientInput, &last));
    drop(client);

    hs.tick();
    assert!(!hs.slot_is_free(slot), "closed after this tick's fill: the slot waits a tick");
    assert_eq!(hs.server.world.get_block(cell.0, cell.1, cell.2), block::AIR, "its last frame came too late for it");
    hs.tick();
    assert_eq!(
        hs.server.world.get_block(cell.0, cell.1, cell.2),
        block::STONE,
        "the next tick read the frame that landed before the close"
    );
    assert!(hs.slot_is_free(slot), "and then freed the slot");
}

// ── Death and respawn belong to their owner alone ───────────────────────────

fn tick_two(
    hs: &mut HostedServer,
    a: (&ChannelClientTransport, &mut Inbox),
    b: (&ChannelClientTransport, &mut Inbox),
    n: u32,
) {
    for _ in 0..n {
        hs.tick();
        a.1.drain(a.0);
        b.1.drain(b.0);
    }
}

#[test]
fn died_and_respawned_go_only_to_the_player_they_are_about() {
    let mut hs = start_dedicated_server("owner-only");
    let (ca, a) = join_guest(&mut hs, "Alpha");
    let (cb, b) = join_guest(&mut hs, "Bravo");
    assert_ne!(a, b);
    let (mut ia, mut ib) = (Inbox::default(), Inbox::default());
    stand_on_floor(&mut hs, a);

    // A dies on the server (a fall, drowning…): its own sim didn't see it.
    assert!(hs.server.players[a].combat.take_damage(1000.0));
    tick_two(&mut hs, (&ca, &mut ia), (&cb, &mut ib), 25);
    assert_eq!(ia.died(a), 1, "A is told it died");
    assert!(
        ib.events
            .iter()
            .all(|(_, e)| !matches!(e, PlayerEventType::Died | PlayerEventType::DiedOf { .. })),
        "B is not sent A's death: {:?}",
        ib.events
    );

    send_respawn(&ca);
    tick_two(&mut hs, (&ca, &mut ia), (&cb, &mut ib), 1);
    assert_eq!(ia.respawned(a).len(), 1, "A is told where it stands");
    assert!(
        ib.events.iter().all(|(_, e)| !matches!(e, PlayerEventType::Respawned { .. })),
        "B is not sent A's respawn point: {:?}",
        ib.events
    );
}

// ── A Respawn is honoured only after 20 ticks dead ──────────────────────────

#[test]
fn a_respawn_right_after_reporting_zero_health_is_not_a_free_teleport_home() {
    // A client can report health 0, then Respawn — a teleport home with full
    // health. The server holds the body dead for 20 ticks first; the client's
    // own resend (20 ticks later) covers an honest quick click.
    let mut hs = start_dedicated_server("quick-respawn");
    let (client, slot) = join_guest(&mut hs, "Hopper");
    let mut inbox = Inbox::default();
    let at = stand_on_floor(&mut hs, slot);

    send_input(&client, 1, at, 0.0, 0.0, &[]);
    send_respawn(&client);
    tick_n(&mut hs, &client, &mut inbox, 1);
    assert!(hs.server.players[slot].combat.dead, "reported death taken");
    assert!(inbox.respawned(slot).is_empty(), "a Respawn in the same packet burst is ignored");

    for _ in 0..16 {
        send_respawn(&client);
        tick_n(&mut hs, &client, &mut inbox, 1);
    }
    assert!(hs.server.players[slot].combat.dead, "still dead 17 ticks in");
    assert!(inbox.respawned(slot).is_empty());
    assert_eq!(hs.server.players[slot].player.pos, at, "and nowhere near home");

    // The resend, once the body has been dead the minimum (17 ticks so far).
    tick_n(&mut hs, &client, &mut inbox, 3);
    send_respawn(&client);
    tick_n(&mut hs, &client, &mut inbox, 1);
    assert!(!hs.server.players[slot].combat.dead, "honoured after 20 ticks dead");
    assert_eq!(inbox.respawned(slot).len(), 1);
}

// ── Nothing happens to a body before its join completes ─────────────────────

/// A water column over the dedicated server's spawn column (0, 0) and a floor
/// under it, so a body standing at the world spawn has its head in water.
fn flood_the_spawn_column(hs: &mut HostedServer) {
    let world = &mut hs.server.world;
    world.set_block(0, 78, 0, block::STONE);
    for y in 79..=90 {
        world.set_block(0, y, 0, block::WATER);
    }
}

#[test]
fn a_slow_handshake_underwater_joins_alive() {
    // The pre-auth clock allows 600 ticks, a drowning takes about 500. A body
    // that sat in the water the whole time must not arrive dead — or even
    // hurt: the slot is not in the world until its join completes.
    let mut hs = start_dedicated_server("slow-join");
    flood_the_spawn_column(&mut hs);
    let client = hs.attach_test_remote();
    let slot = 0;
    assert!(!hs.server.players[slot].is_present_and_alive(), "not in the world yet");
    let mut inbox = Inbox::default();

    tick_n(&mut hs, &client, &mut inbox, 520);
    let sp = &hs.server.players[slot];
    assert!(!sp.combat.dead, "no drowning before the join completes");
    assert_eq!(sp.combat.health, sp.combat.max_health, "nor any damage at all");
    assert_eq!(inbox.died(slot), 0);
    assert!(!hs.slot_is_free(slot), "still inside the pre-auth window");

    // Anything that did land on the copy before the join (a fall, a stray
    // hit…) is wiped when the join completes: full health, hunger and breath.
    let sp = &mut hs.server.players[slot];
    sp.combat.health = 3.0;
    sp.combat.hunger = 2;
    sp.combat.breath.air = 10;

    send_guest_join(&client, "Slowpoke");
    tick_n(&mut hs, &client, &mut inbox, 1);
    let sp = &hs.server.players[slot];
    assert!(sp.is_present_and_alive(), "in the world once joined");
    assert!(!sp.combat.dead);
    assert_eq!(sp.combat.health, sp.combat.max_health, "joins at full health");
    assert_eq!(sp.combat.hunger, sp.combat.max_hunger, "and full hunger");
    assert!(
        sp.combat.breath.air >= crate::survival::MAX_AIR_TICKS - 2,
        "and full lungs (one tick of water at most): {:?}",
        sp.combat.breath
    );
    tick_n(&mut hs, &client, &mut inbox, 5);
    assert_eq!(inbox.died(slot), 0, "never told it died");
}

#[test]
fn a_slot_that_has_not_joined_collects_nothing() {
    // Pickups are granted only to joined clients; a pre-join body hoovering up
    // items would destroy them (the grant would be dropped).
    let mut hs = start_dedicated_server("prejoin-pickup");
    let client = hs.attach_test_remote();
    let mut inbox = Inbox::default();
    let at = stand_on_floor(&mut hs, 0);
    scatter_bones_at(&mut hs, at, 3);
    tick_n(&mut hs, &client, &mut inbox, 200);
    assert_eq!(bones_on_ground(&hs), 6, "the items are still on the ground");
}

// ── The respawn point is the world's, not whoever happens to be in slot 0 ───

#[test]
fn a_dedicated_servers_joiners_all_get_the_world_spawn_whoever_is_in_slot_0() {
    let mut hs = start_dedicated_server("world-spawn");
    let (_ca, a, accept_a) = join_guest_accept(&mut hs, "Griefer");
    let world_spawn = hs.server.world_spawn();
    assert_eq!(
        Vec3::new(accept_a.spawn_x, accept_a.spawn_y, accept_a.spawn_z),
        world_spawn
    );

    // Slot 0 wanders into a trap far away.
    hs.server.players[a].player.pos = Vec3::new(120.5, 45.0, -80.5);

    let (_cb, b, accept_b) = join_guest_accept(&mut hs, "Victim");
    assert_ne!(a, b);
    let sent = Vec3::new(accept_b.spawn_x, accept_b.spawn_y, accept_b.spawn_z);
    assert_eq!(sent, world_spawn, "JoinAccept names the world spawn, not slot 0's position");
    assert_eq!(hs.server.players[b].spawn_pos, sent, "and that is where they respawn");
    assert_eq!(hs.server.players[b].player.pos, sent);
    assert_eq!(hs.server.players[a].spawn_pos, world_spawn);
}

#[test]
fn a_hosts_joiners_still_arrive_beside_the_host() {
    // A LAN host's slot 0 is the host client's own body: joiners land beside
    // it, as they always have, and respawn at that spot — the one place player
    // 0's position is still a spawn source.
    let mut hs = start_open_server("host-spawn");
    hs.server.players[0].player.pos = Vec3::new(100.5, 50.0, 100.5);
    let (_c, j, accept) = join_guest_accept(&mut hs, "Friend");
    let sent = Vec3::new(accept.spawn_x, accept.spawn_y, accept.spawn_z);
    assert_eq!(sent, Vec3::new(103.5, 50.0, 100.5));
    assert_eq!(hs.server.players[j].spawn_pos, sent);
}
