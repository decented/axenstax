//! Tier 3 S6b-1 (B7) — a joined seat's read and take of a plaque's Plan on a LENT world (`sim_lend::LentSim`):
//! the plaque, its keep and the refused list are the host client's own world, which the server sees only inside
//! the lend window. Twins of rig D's rows (paid, free, replay, a new life, a break mid-stream, a death in the
//! poll, a disconnect and rejoin), the handover freeze, and what a save keeps (nothing of a read or an offer).

use super::lent_world::{join_guest_lent, start_lent};
use super::joiner_authority::cell_beside;
use crate::hosted_server::HostedServer;
use crate::item::{Item, ItemStack};
use crate::plan_body_wire::{NoBody, PlanBodyAck, PlanBodyReply, PlanBodyRequest};
use crate::protocol::{self, PacketType};
use crate::sim_lend::OwnedSimParts;
use crate::transport::{ChannelClientTransport, ClientTransport};

fn paper() -> Item {
    Item::Block(crate::block::BLUEPRINT_PAPER)
}

/// A two-cell Plan with `links` typed ancestors.
fn plan(links: usize) -> crate::plan::PlanData {
    use crate::plan::{CapturedCell, DerivationLink, DevelopState, PlanData, PlanKind, PlanLicense};
    PlanData {
        mark: None,
        version: 1,
        name: "A Typed Barn".into(),
        author_npub: "npub1typedauthor".into(),
        license: PlanLicense::default(),
        derivation_chain: (0..links)
            .map(|i| {
                let mut h = [0u8; 32];
                h[..8].copy_from_slice(&(i as u64).to_le_bytes());
                DerivationLink { author_npub: "npub1someone".into(), plan_name: "Old".into(), license: PlanLicense::default(), captured_at: 9, plan_hash: crate::plan_wash::link_hash(&h) }
            })
            .collect(),
        is_master: true,
        width: 2,
        depth: 1,
        height: 1,
        cells: vec![
            CapturedCell { rx: 0, ry: 0, rz: 0, block_id: crate::block::STONE, meta: 0 },
            CapturedCell { rx: 1, ry: 0, rz: 0, block_id: crate::block::OAK_PLANKS, meta: 0 },
        ],
        authored_in: "survival".into(),
        develop_state: DevelopState::Developed,
        kind: PlanKind::Building,
        marker: None,
    }
}

/// A plaque in the host's own world beside the joiner.
fn plaque(host: &mut OwnedSimParts, cell: (i32, i32, i32), p: &crate::plan::PlanData) {
    host.world.set_block(cell.0, cell.1, cell.2, crate::block::ARCHITECT_PLAQUE);
    host.world.architect_plaques.insert(cell, crate::plan::ArchitectPlaqueData::from_plan(p));
    crate::plan_keep::install_built(&mut host.world, cell, p);
    assert!(host.world.plan_keep.binding(cell).is_some(), "bound in the host's world");
}

struct Lent {
    hs: HostedServer,
    host: OwnedSimParts,
    client: ChannelClientTransport,
    slot: usize,
    cell: (i32, i32, i32),
    acks: bool,
    replies: Vec<PlanBodyReply>,
    outcomes: Vec<protocol::ItemActionOutcomePacket>,
    grants: Vec<protocol::InventoryGrantPacket>,
}

fn start(tag: &str, links: usize) -> Lent {
    let (mut hs, mut host) = start_lent(&format!("plan-{tag}"));
    let (client, slot) = join_guest_lent(&mut hs, &mut host, "Visitor");
    let cell = cell_beside(&hs, slot, 2, 1, 0);
    plaque(&mut host, cell, &plan(links));
    Lent { hs, host, client, slot, cell, acks: true, replies: Vec::new(), outcomes: Vec::new(), grants: Vec::new() }
}

impl Lent {
    fn read(&mut self, seq: u32) {
        let req = PlanBodyRequest { seq, cell: [self.cell.0, self.cell.1, self.cell.2], shelf: None };
        self.client.send_to_server(&protocol::serialize_packet(PacketType::PlanBody, &req));
    }
    fn take(&mut self, seq: u32, read_seq: u32, marker: [u8; 32], free: bool) {
        let pkt = protocol::ItemActionPacket {
            seq,
            action: protocol::ItemAction::PlanCopy { read_seq, cell: [self.cell.0, self.cell.1, self.cell.2], marker, free, hotbar_slot: 0 },
            events_applied: 0,
            hand: crate::hands::Hand::Main,
        };
        self.client.send_to_server(&protocol::serialize_packet(PacketType::ItemAction, &pkt));
    }
    /// One lent tick, then everything the joiner got: tag-81 replies (each chunk acked when `acks`), item
    /// outcomes and grants.
    fn tick(&mut self, n: u32) {
        for _ in 0..n {
            self.host.lend_tick(&mut self.hs);
            while let Some(p) = self.client.try_recv_from_server() {
                match protocol::deserialize_header(&p) {
                    Some((PacketType::PlanBody, payload)) => {
                        let reply: PlanBodyReply = protocol::safe_deserialize(payload).expect("a reply decodes");
                        if let PlanBodyReply::Chunk { seq, index, .. } = reply
                            && self.acks
                        {
                            self.client.send_to_server(&protocol::serialize_packet(PacketType::PlanBody, &PlanBodyAck { seq, index }));
                        }
                        self.replies.push(reply);
                    }
                    Some((PacketType::ItemActionOutcome, payload)) => self.outcomes.push(protocol::safe_deserialize(payload).expect("an outcome decodes")),
                    Some((PacketType::InventoryGrant, payload)) => self.grants.push(protocol::safe_deserialize(payload).expect("a grant decodes")),
                    _ => {}
                }
            }
        }
    }
    /// Read to the offer; the head's marker and price.
    fn offered(&mut self, seq: u32) -> ([u8; 32], bool) {
        self.read(seq);
        for _ in 0..60 {
            self.tick(1);
            if self.hs.plan_offer(self.slot).is_some() {
                break;
            }
        }
        assert_eq!(self.hs.plan_offer(self.slot).map(|o| o.read_seq), Some(seq), "the offer opened on the lent world");
        let head = self.replies.iter().find_map(|r| match r {
            PlanBodyReply::Head { marker, free, .. } => Some((*marker, *free)),
            _ => None,
        });
        head.expect("a head")
    }
    fn refusals(&self) -> Vec<(u32, NoBody)> {
        self.replies.iter().filter_map(|r| if let PlanBodyReply::None { seq, why } = r { Some((*seq, NoBody::from_wire(*why))) } else { None }).collect()
    }
    fn papers(&self) -> u32 {
        let inv = crate::window_events::effective_inventory(&self.hs.server.players[self.slot]);
        inv.slots_iter().flatten().filter(|s| s.item == paper()).map(|s| u32::from(s.count)).sum()
    }
}

#[test]
fn a_lent_paid_take_pays_one_paper_and_grants_the_canonical_copy_at_the_next_event() {
    let mut l = start("paid", 3);
    l.hs.server.players[l.slot].inventory.set_slot(0, Some(ItemStack { item: paper(), count: 2 }));
    let (marker, free) = l.offered(1);
    assert!(!free);
    l.take(1, 1, marker, false);
    l.tick(1);
    let out = l.outcomes.iter().find(|o| o.seq == 1).cloned().expect("answered");
    assert!(out.accepted && out.consume_held == 1 && out.window_event > 0, "{out:?}");
    assert_eq!(l.papers(), 1, "one paper paid on the server's copy");
    let g = l.grants.iter().find(|g| g.window_event == out.window_event + 1).expect("the grant at the next event");
    assert_eq!(g.full_item, protocol::WireItem::Plan { marker, developed: true });
    assert!(l.hs.plan_offer(l.slot).is_none(), "the offer is spent");
}

#[test]
fn a_lent_free_take_pays_nothing_in_creative() {
    let mut l = start("free", 3);
    l.host.world.places.creative = true;
    let (marker, free) = l.offered(1);
    assert!(free, "free on a Creative host");
    l.take(1, 1, marker, true);
    l.tick(1);
    let out = l.outcomes.iter().find(|o| o.seq == 1).cloned().expect("answered");
    assert!(out.accepted && out.consume_held == 0, "{out:?}");
}

#[test]
fn a_lent_replayed_take_is_refused() {
    let mut l = start("replay", 3);
    l.hs.server.players[l.slot].inventory.set_slot(0, Some(ItemStack { item: paper(), count: 2 }));
    let (marker, _) = l.offered(1);
    l.take(1, 1, marker, false);
    l.take(2, 1, marker, false);
    l.tick(1);
    let second = l.outcomes.iter().find(|o| o.seq == 2).cloned().expect("answered");
    assert!(!second.accepted, "the offer was spent by the first");
    assert_eq!(l.papers(), 1);
}

#[test]
fn a_lent_new_life_or_a_broken_plaque_stops_the_stream() {
    let mut l = start("life", 13_000);
    l.acks = false;
    l.read(1);
    l.tick(3);
    assert!(l.hs.plan_sending(l.slot));
    l.hs.server.players[l.slot].respawns += 1;
    l.tick(1);
    assert!(l.refusals().contains(&(1, NoBody::NotNow)), "{:?}", l.refusals());
    assert_eq!(l.hs.plan_live_bytes(), 0);
    let mut l = start("break", 13_000);
    l.acks = false;
    l.read(1);
    l.tick(3);
    l.host.world.set_block(l.cell.0, l.cell.1, l.cell.2, crate::block::AIR);
    l.tick(1);
    assert!(l.refusals().contains(&(1, NoBody::Changed)), "{:?}", l.refusals());
    assert!(!l.hs.plan_sending(l.slot));
}

#[test]
fn a_lent_death_in_the_poll_drops_the_read() {
    let mut l = start("death", 13_000);
    l.acks = false;
    l.read(1);
    l.tick(2);
    l.hs.server.players[l.slot].combat.dead = true;
    l.tick(1);
    assert!(!l.hs.plan_sending(l.slot), "a dead seat reads nothing");
}

#[test]
fn a_lent_disconnect_and_rejoin_starts_afresh() {
    let mut l = start("rejoin", 13_000);
    l.acks = false;
    l.read(1);
    l.tick(3);
    assert!(l.hs.plan_sending(l.slot));
    l.hs.release_slot_for_test(l.slot);
    l.tick(1);
    assert_eq!(l.hs.plan_live_bytes(), 0, "nothing of the gone connection's read stays");
    let (client, slot) = join_guest_lent(&mut l.hs, &mut l.host, "Visitor");
    l.client = client;
    l.slot = slot;
    l.cell = cell_beside(&l.hs, slot, 2, 1, 0);
    plaque(&mut l.host, l.cell, &plan(3));
    l.acks = true;
    l.replies.clear();
    let _ = l.offered(1);
}

#[test]
fn a_lent_handover_freeze_says_not_now_and_keeps_read_numbers() {
    let mut l = start("freeze", 13_000);
    l.acks = false;
    l.read(5);
    l.tick(2);
    l.hs.freeze_plan_bodies_for_test();
    l.tick(1);
    assert!(l.refusals().contains(&(5, NoBody::NotNow)), "{:?}", l.refusals());
    assert!(l.hs.plan_idle());
    l.replies.clear();
    l.read(5);
    l.tick(1);
    assert!(!l.hs.plan_sending(l.slot), "an old read number is not read again after the freeze");
}

#[test]
fn a_save_keeps_nothing_of_a_read_or_an_offer() {
    let mut l = start("save", 3);
    l.hs.server.players[l.slot].inventory.set_slot(0, Some(ItemStack { item: paper(), count: 1 }));
    let _ = l.offered(1);
    let bytes = |w: &crate::world::World| {
        crate::save_format::encode_world_save(&crate::save::build_world_save(w, &[crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(0.5, 80.0, 0.5), 1.0)], 0, &[], &[], None, None).expect("a save")).expect("encodes")
    };
    let before = bytes(&l.host.world);
    l.hs.freeze_plan_bodies_for_test();
    assert!(l.hs.plan_offer(l.slot).is_none());
    let after = bytes(&l.host.world);
    assert_eq!(before, after, "an open offer changes nothing a save writes");
}

/// Fix round (B4-B9 review, finding 9) — an accepted paid copy is the joiner's: it leaves with them in their
/// leave save (the sidecar under their npub) and is in their bag when they come back, signed in with the same key.
#[test]
fn a_lent_accepted_paid_copy_survives_the_leave_save_and_the_rejoin() {
    use super::handover_live::signed_join_lent;
    let _g = crate::save::WorldsRootGuard::new("plan-lent-rejoin-keeps");
    let (mut hs, mut host) = super::lent_world::start_prepared_lent("plan-rejoin-keeps");
    let seckey = [0x5b; 32];
    let (client, slot, _, _) = signed_join_lent(&mut hs, &mut host, seckey);
    let cell = cell_beside(&hs, slot, 2, 1, 0);
    plaque(&mut host, cell, &plan(3));
    let mut l = Lent { hs, host, client, slot, cell, acks: true, replies: Vec::new(), outcomes: Vec::new(), grants: Vec::new() };
    l.hs.server.players[l.slot].inventory.set_slot(0, Some(ItemStack { item: paper(), count: 2 }));
    let (marker, free) = l.offered(1);
    assert!(!free);
    l.take(1, 1, marker, false);
    l.tick(1);
    let out = l.outcomes.iter().find(|o| o.seq == 1).cloned().expect("answered");
    assert!(out.accepted && out.consume_held == 1, "{out:?}");
    let plans = |hs: &HostedServer, slot: usize| -> usize {
        crate::window_events::effective_inventory(&hs.server.players[slot])
            .slots_iter()
            .flatten()
            .filter(|s| matches!(&s.item, Item::Plan(p) if crate::plan::marker(p) == marker))
            .count()
    };
    assert_eq!(plans(&l.hs, l.slot), 1, "the copy is in the server's copy of the bag");
    // Leave: the connection goes, and the leave writes the joiner's save.
    let Lent { mut hs, mut host, client, .. } = l;
    drop(client);
    host.lend_tick(&mut hs);
    host.lend_tick(&mut hs);
    let (_client, slot, _, _) = signed_join_lent(&mut hs, &mut host, seckey);
    assert_eq!(plans(&hs, slot), 1, "back with the same key: the copy is still theirs");
    let inv = crate::window_events::effective_inventory(&hs.server.players[slot]);
    let papers: u32 = inv.slots_iter().flatten().filter(|s| s.item == paper()).map(|s| u32::from(s.count)).sum();
    assert_eq!(papers, 1, "and the paper it cost stays paid");
}
