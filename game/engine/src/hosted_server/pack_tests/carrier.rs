//! Carrier narrow fix (notes 19 and 20a): a two-sided rig. The client side is
//! a `ClientModel` that applies every packet it hears through the production
//! client functions (`apply_inventory_grant`, the install decision
//! `pack_client::installs_canonical`, `apply_canonical_window`), presses with
//! the digest of its OWN window, reports unfit grants as the game loop does,
//! and acknowledges through the real `AppliedActionAck`. Every assertion names
//! exact counts per location: the client, the server's copy (shadow) and the
//! floor.
use super::*;
use crate::{action_identity::ActionFate, window_events::EffectiveWindow};

pub(in crate::hosted_server) struct ClientModel {
    pub mode: InventoryMode,
    pub w: EffectiveWindow,
    pub debt: crate::container_window::CorrectionDebt,
}

impl ClientModel {
    /// A client whose window equals the server's copy now.
    pub fn of(rig: &Rig, mode: InventoryMode) -> Self {
        let sp = &rig.hs.server.players[rig.joiner.i];
        let w = crate::window_events::effective_window(sp);
        Self { mode, w, debt: Default::default() }
    }
    pub fn digest(&self, registry: &crate::block::BlockRegistry) -> u32 {
        crate::staged_window::MarkerWindow::try_capture_parts(&self.w.inv, &self.w.armour, &self.w.offhand, &self.w.cursor, &self.w.grid, registry)
            .expect("representable client window")
            .digest_with(crate::window::Station::Player, None)
    }
    /// The production client step (`pack_client::install_result_window`):
    /// the install decision and the install, as the game runs them.
    pub fn result(&mut self, fate: ActionFate, window: &crate::pack_wire::PackWindow, registry: &crate::block::BlockRegistry) {
        let w = &mut self.w;
        crate::pack_client::install_result_window(
            &mut crate::window::WindowMut { inv: &mut w.inv, armour: &mut w.armour, offhand: &mut w.offhand, cursor: &mut w.cursor, grid: &mut w.grid, container: None },
            window, fate, registry, &Default::default(), &mut self.debt, self.mode,
        ).expect("canonical window checks");
    }
    pub fn count(&self, item: &Item) -> u32 {
        let w = &self.w;
        w.inv.slots_iter().flatten().chain(w.offhand.iter()).chain(w.cursor.iter()).chain(w.grid.iter().flatten().flatten())
            .filter(|stack| &stack.item == item).map(|stack| u32::from(stack.count)).sum()
    }
}

pub(in crate::hosted_server) enum Heard { Grant(protocol::InventoryGrantPacket), Result(Box<PackResult>), Sync(Box<protocol::InventorySyncPacket>) }

impl Rig {
    /// Everything the joiner's transport holds now, in arrival order.
    pub(in crate::hosted_server) fn heard(&mut self) -> Vec<Heard> {
        let mut out = Vec::new();
        while let Some(bytes) = self.joiner.client.try_recv_from_server() {
            match protocol::deserialize_header(&bytes) {
                Some((protocol::PacketType::InventoryGrant, payload)) => out.push(Heard::Grant(protocol::safe_deserialize(payload).unwrap())),
                Some((protocol::PacketType::PackResult, payload)) => out.push(Heard::Result(Box::new(PackResult::decode(payload).unwrap()))),
                Some((protocol::PacketType::InventorySync, payload)) => out.push(Heard::Sync(Box::new(protocol::safe_deserialize(payload).unwrap()))),
                Some((protocol::PacketType::JoinReject, payload)) => panic!("honest joiner disconnected: {:?}", protocol::safe_deserialize::<protocol::JoinRejectPacket>(payload).unwrap().reason),
                _ => {}
            }
        }
        out
    }
    /// A press built from the CLIENT's own window (digest and boundary).
    pub(in crate::hosted_server) fn press(&mut self, model: &ClientModel, operation: PackOperation) -> ActionPacket {
        self.joiner.sequence += 1;
        let sp = &self.hs.server.players[self.joiner.i];
        ActionPacket {
            action: ActionHeader { session: self.joiner.accept.action_session, epoch: 0, life: self.joiner.accept.action_life, seq: self.joiner.sequence, events_applied: self.joiner.applied },
            intent: ActionIntent::Pack(PackRequest { actor_respawns: sp.respawns, target: self.target, hotbar_slot: 0, before: model.digest(&self.hs.server.registry), operation }),
        }
    }
    /// Send `packet` and tick until its result arrives; every packet heard
    /// on the way (grants first, then the result) is returned in order.
    pub(in crate::hosted_server) fn dispatch(&mut self, packet: &ActionPacket) -> Vec<Heard> {
        self.joiner.client.send_to_server(&protocol::serialize_packet(protocol::PacketType::Action, packet));
        let mut heard = Vec::new();
        for _ in 0..16 {
            self.hs.tick();
            heard.extend(self.heard());
            if heard.iter().any(|h| matches!(h, Heard::Result(r) if r.action == packet.action)) { return heard; }
        }
        panic!("bounded wait reached no PackResult");
    }
    /// The client applies `heard` in order: a grant through the production
    /// grant function (an unfit part reported as `GrantUnfit`, as the game
    /// loop does), a result through the install decision; then the result's
    /// real acknowledgement. Returns the result.
    pub(in crate::hosted_server) fn deliver(&mut self, model: &mut ClientModel, heard: Vec<Heard>) -> PackResult {
        let result = self.absorb(model, heard).expect("a result was heard");
        self.apply(&result);
        result
    }
    /// The client applies `heard` in order (a whole-window sync through the
    /// production `inventory_sync::apply`), acknowledging nothing; returns
    /// the result heard, if any.
    pub(in crate::hosted_server) fn absorb(&mut self, model: &mut ClientModel, heard: Vec<Heard>) -> Option<PackResult> {
        let mut result = None;
        for item in heard {
            match item {
                Heard::Grant(grant) => self.client_grant(model, &grant),
                Heard::Result(r) => {
                    model.result(r.fate, &r.window, &self.hs.server.registry);
                    result = Some(*r);
                }
                Heard::Sync(sync) => {
                    let w = &mut model.w;
                    crate::inventory_sync::apply(
                        &mut crate::window::WindowMut { inv: &mut w.inv, armour: &mut w.armour, offhand: &mut w.offhand, cursor: &mut w.cursor, grid: &mut w.grid, container: None },
                        &sync, &self.hs.server.registry, &mut Default::default(), &mut model.debt, model.mode,
                    ).expect("sync installs");
                    self.joiner.applied = self.joiner.applied.max(sync.window_event);
                }
            }
        }
        result
    }
    pub(in crate::hosted_server) fn client_grant(&mut self, model: &mut ClientModel, grant: &protocol::InventoryGrantPacket) {
        let unfit = crate::remote_entities::apply_inventory_grant(&mut model.w.inv, grant, &self.hs.server.registry).expect("grant decodes");
        if unfit > 0 {
            let feedback = protocol::ItemActionPacket { seq: 0, action: protocol::ItemAction::GrantUnfit { event: grant.window_event, count: unfit }, events_applied: grant.window_event, hand: crate::hands::Hand::Main };
            self.joiner.client.send_to_server(&protocol::serialize_packet(protocol::PacketType::ItemAction, &feedback));
            self.hs.tick();
        }
        self.joiner.applied = self.joiner.applied.max(grant.window_event);
    }
    pub(in crate::hosted_server) fn shadow(&self) -> &crate::inventory::Inventory { &self.hs.server.players[self.joiner.i].inventory }
    pub(in crate::hosted_server) fn floor(&self, item: &Item) -> u32 {
        self.hs.server.ecs.query::<&crate::entity::ItemEntity>().iter().filter(|(_, drop)| &drop.stack.item == item).map(|(_, drop)| u32::from(drop.stack.count)).sum()
    }
    /// A Mirror rig with a live empty-or-filled pack already opened by both sides.
    pub(in crate::hosted_server) fn opened(tag: &str, cargo: Option<ItemStack>) -> (Self, ClientModel) {
        let mut rig = Rig::new(tag, InventoryMode::Mirror);
        let mut pack = crate::chest::ChestData::new();
        pack.slots[0] = cargo;
        rig.hs.server.ecs.get::<&mut crate::horse_ai::HorseData>(rig.entity).unwrap().pack = Some(pack);
        let mut model = ClientModel::of(&rig, InventoryMode::Mirror);
        let open = rig.press(&model, PackOperation::Open);
        let heard = rig.dispatch(&open);
        let opened = rig.deliver(&mut model, heard);
        assert_eq!((opened.fate, opened.note), (ActionFate::Accepted, PackNote::Done));
        (rig, model)
    }
}

fn bread(n: u8) -> ItemStack { ItemStack { item: Item::Material(crate::item::MaterialId::Bread), count: n } }
fn stone() -> Item { Item::Block(block::STONE) }

/// Drift for 20a: the client holds 21 bread in slot 21 the host never saw;
/// the host's copy holds 20 dirt in slot 20 the client never saw.
fn drift_20a(rig: &mut Rig, model: &mut ClientModel) {
    rig.hs.server.players[rig.joiner.i].inventory.set_slot(20, Some(ItemStack::new_block(block::DIRT, 20)));
    model.w.inv.set_slot(21, Some(bread(21)));
}

fn assert_20a_kept(rig: &Rig, model: &ClientModel) {
    assert_eq!(model.w.inv.slot(21), Some(&bread(21)), "the client keeps its own bread");
    assert_eq!(model.w.inv.slot(20), None, "the host's dirt never appears on the client");
    assert_eq!(rig.shadow().slot(20), Some(&ItemStack::new_block(block::DIRT, 20)), "the host keeps its own copy");
    assert_eq!(rig.shadow().slot(21), None);
    for at in (0..36).filter(|at| *at != 20 && *at != 21) {
        assert_eq!(model.w.inv.slot(at), None, "unrelated client slot {at} unchanged");
        assert_eq!(rig.shadow().slot(at), None, "unrelated host slot {at} unchanged");
    }
}

/// Control: with matching windows the same Remove reaches the real rule.
#[test]
fn carrier_matching_window_control_reaches_not_empty() {
    let (mut rig, mut model) = Rig::opened("carrier-match", Some(ItemStack::new_block(block::STONE, 1)));
    let session = rig.session();
    let press = rig.press(&model, PackOperation::Remove { incarnation: session.incarnation, revision: session.revision });
    let heard = rig.dispatch(&press);
    let refused = rig.deliver(&mut model, heard);
    assert_eq!((refused.fate, refused.note), (ActionFate::Refused, PackNote::NotEmpty));
}

#[test]
fn mirror_refused_pack_keeps_client_only_items() {
    let (mut rig, mut model) = Rig::opened("carrier-20a-refused", Some(ItemStack::new_block(block::STONE, 1)));
    drift_20a(&mut rig, &mut model);
    let session = rig.session();
    let press = rig.press(&model, PackOperation::Remove { incarnation: session.incarnation, revision: session.revision });
    let heard = rig.dispatch(&press);
    let refused = rig.deliver(&mut model, heard);
    assert_eq!((refused.fate, refused.note), (ActionFate::Refused, PackNote::Updated));
    assert_20a_kept(&rig, &model);
    assert!(!rig.hs.disconnected[rig.joiner.i]);
}

/// A drifted Close moves no holding: it closes the server's session and the
/// client keeps its own window.
#[test]
fn mirror_drifted_pack_close_keeps_client_only_items_and_closes_the_session() {
    let (mut rig, mut model) = Rig::opened("carrier-20a-close", Some(ItemStack::new_block(block::STONE, 1)));
    drift_20a(&mut rig, &mut model);
    let session = rig.session();
    let press = rig.press(&model, PackOperation::Close { incarnation: session.incarnation });
    let heard = rig.dispatch(&press);
    let closed = rig.deliver(&mut model, heard);
    assert_eq!(closed.note, PackNote::Done, "a drifted Close is not refused");
    assert!(closed.view.is_none());
    assert!(rig.hs.server.players[rig.joiner.i].pack_session.is_none(), "the server's session is closed");
    assert_20a_kept(&rig, &model);
}

/// Note 19, three paths. Client and host agree with slot 0 free and slots
/// 1..36 full of dirt, until `drift` runs. One stone is granted after the
/// press is built and before it is served, so the result's canonical window
/// (numbered after the grant) carries it.
fn one_stone(tag: &str, operation: impl Fn(&Rig) -> PackOperation, drift_before_press: bool) -> (Rig, ClientModel, PackResult) {
    let (mut rig, mut model) = Rig::opened(tag, None);
    for at in 1..36 {
        rig.hs.server.players[rig.joiner.i].inventory.set_slot(at, Some(ItemStack::new_block(block::DIRT, 64)));
        model.w.inv.set_slot(at, Some(ItemStack::new_block(block::DIRT, 64)));
    }
    // The client's slot 0 is taken by one dirt moved from slot 1, a change
    // only the client knows (Mirror drift). Before the press, the press is
    // drifted (refused); after the press, it models a drift the server could
    // not see when it judged the press (accepted).
    let drift = |model: &mut ClientModel| {
        model.w.inv.set_slot(1, Some(ItemStack::new_block(block::DIRT, 63)));
        model.w.inv.set_slot(0, Some(ItemStack::new_block(block::DIRT, 1)));
    };
    if drift_before_press { drift(&mut model); }
    let op = operation(&rig);
    let press = rig.press(&model, op);
    if !drift_before_press { drift(&mut model); }
    rig.hs.grant_to_joiner(rig.joiner.i, [ItemStack::new_block(block::STONE, 1)]);
    let mut heard = rig.heard();
    assert!(matches!(heard.as_slice(), [Heard::Grant(_)]), "the grant is heard first");
    heard.extend(rig.dispatch(&press));
    let result = rig.deliver(&mut model, heard);
    (rig, model, result)
}

fn assert_one_stone(rig: &Rig, model: &ClientModel, client: u32, shadow: u32, floor: u32) {
    let shadow_count = count(rig.shadow(), block::STONE);
    assert_eq!((model.count(&stone()), shadow_count, rig.floor(&stone())), (client, shadow, floor), "(client, host copy, floor) stone");
    assert_eq!(model.count(&stone()) + rig.floor(&stone()), 1, "one stone exists: the client's bag (believed in Mirror) plus the floor");
}

#[test]
fn mirror_drifted_unfit_grant_then_refused_pack_is_one_stone() {
    let (rig, model, result) = one_stone("carrier-19-refused", |_| PackOperation::Open, true);
    assert_eq!((result.fate, result.note), (ActionFate::Refused, PackNote::Updated));
    assert_one_stone(&rig, &model, 0, 0, 1);
    assert_eq!(count(&model.w.inv, block::DIRT), 35 * 64, "the client's own dirt is untouched");
    assert_eq!(count(rig.shadow(), block::DIRT), 35 * 64);
}

#[test]
fn mirror_drifted_unfit_grant_then_accepted_pack_is_one_stone() {
    let (rig, model, result) = one_stone("carrier-19-accepted", |_| PackOperation::Open, false);
    assert_eq!((result.fate, result.note), (ActionFate::Accepted, PackNote::Done));
    // The accepted install brought the stone to the client; the deferred
    // report must not also return the landed unit.
    assert_one_stone(&rig, &model, 1, 1, 0);
}

#[test]
fn mirror_drifted_unfit_grant_then_drifted_close_is_one_stone() {
    let (rig, model, result) = one_stone("carrier-19-close", |rig| PackOperation::Close { incarnation: rig.session().incarnation }, true);
    assert_eq!(result.note, PackNote::Done);
    assert!(rig.hs.server.players[rig.joiner.i].pack_session.is_none());
    assert_one_stone(&rig, &model, 0, 0, 1);
}

/// CONTROL (not a fix target; owner call O1): the reverse overflow. The
/// client fits the grant, the host's copy overflows it; a refused press;
/// then 64 more grants evict the ledger entry, whose overflow goes to the
/// floor. Today the refusal install wipes the client's stone (total 1).
/// After the fix the client keeps it (total 2), which equals the no-carrier
/// baseline below (`window_events.rs` `remember_grant`, R1-2).
fn reverse_overflow(tag: &str, press: bool) -> (Rig, ClientModel) {
    let (mut rig, mut model) = Rig::opened(tag, None);
    for at in 0..36 { rig.hs.server.players[rig.joiner.i].inventory.set_slot(at, Some(ItemStack::new_block(block::DIRT, 64))); }
    for at in 1..36 { model.w.inv.set_slot(at, Some(ItemStack::new_block(block::DIRT, 64))); }
    rig.hs.grant_to_joiner(rig.joiner.i, [ItemStack::new_block(block::STONE, 1)]);
    for heard in rig.heard() { if let Heard::Grant(grant) = heard { rig.client_grant(&mut model, &grant); } }
    assert_eq!(model.count(&stone()), 1, "the client fitted the grant");
    if press {
        let session = rig.session();
        let packet = rig.press(&model, PackOperation::Click { incarnation: session.incarnation, revision: session.revision, click: crate::container_window::ContainerClick::TakeAll });
        let heard = rig.dispatch(&packet);
        let refused = rig.deliver(&mut model, heard);
        assert_eq!(refused.fate, ActionFate::Refused);
    }
    for _ in 0..crate::window_events::RECENT_GRANTS {
        rig.hs.grant_to_joiner(rig.joiner.i, [ItemStack::new_block(block::COBBLESTONE, 1)]);
        for heard in rig.heard() { if let Heard::Grant(grant) = heard { rig.client_grant(&mut model, &grant); } }
        let applied = rig.joiner.applied;
        crate::window_events::apply_through(&mut rig.hs.server.players[rig.joiner.i], applied, rig.hs.server.tick_counter);
    }
    rig.hs.grant_to_joiner(rig.joiner.i, [ItemStack::new_block(block::COBBLESTONE, 1)]);
    rig.hs.tick();
    (rig, model)
}

#[test]
fn mirror_reverse_overflow_refused_press_control() {
    let (rig, model) = reverse_overflow("carrier-reverse-press", true);
    let total = model.count(&stone()) + rig.floor(&stone());
    eprintln!("reverse overflow with a refused press: client {} floor {} total {total}", model.count(&stone()), rig.floor(&stone()));
    assert_eq!(rig.floor(&stone()), 1, "eviction floors the host's overflow");
    assert_eq!(total, 2, "O1 debt: the client keeps the stone it fitted; matches the no-press baseline");
}

#[test]
fn mirror_reverse_overflow_no_press_baseline() {
    let (rig, model) = reverse_overflow("carrier-reverse-baseline", false);
    assert_eq!((model.count(&stone()), rig.floor(&stone())), (1, 1), "today's no-carrier baseline: 2");
}

/// Note 21: an accepted, un-acknowledged Deposit has moved the cargo while
/// the raw bag still holds the stone. A checkpoint now would hold it twice
/// (cargo 4 + raw bag 4 = 8); it is refused instead.
#[test]
fn checkpoint_refuses_a_seat_with_an_open_carrier() {
    let (mut rig, mut model) = Rig::opened("carrier-ckpt-flight", None);
    rig.hs.server.players[rig.joiner.i].inventory.set_slot(1, Some(ItemStack::new_block(block::STONE, 4)));
    model.w.inv.set_slot(1, Some(ItemStack::new_block(block::STONE, 4)));
    let session = rig.session();
    let press = rig.press(&model, PackOperation::Click { incarnation: session.incarnation, revision: session.revision, click: crate::container_window::ContainerClick::Deposit { slot: 1, all: true } });
    let heard = rig.dispatch(&press);
    let deposited = rig.absorb(&mut model, heard).expect("the result");
    assert_eq!((deposited.fate, deposited.note), (ActionFate::Accepted, PackNote::Done));
    let cargo: u32 = rig.contents().slots.iter().flatten().filter(|s| s.item == stone()).map(|s| u32::from(s.count)).sum();
    assert_eq!(cargo + count(rig.shadow(), block::STONE), 8, "the raw copy still holds the deposited stone");
    assert!(rig.hs.server.players[rig.joiner.i].pack_flight.is_some());
    let _ = rig.hs.server.persist_authority();
    match rig.hs.server.checkpoint() {
        Err(crate::authority_checkpoint::CheckpointError::Unrestorable(why)) => assert!(why.contains("pack or quest"), "{why}"),
        other => panic!("an open carrier must refuse the checkpoint, got {:?}", other.map(|b| b.len())),
    }
    rig.apply(&deposited);
}

/// Codex carrier recheck (new issue), through the real legacy ingress: a
/// window op reporting a boundary past every event sent must not let a later
/// valve-forced grant pass the checkpoint before the client reports it. (Kept
/// here, not in `test_integration/authority_checkpoint_carrier.rs`, because
/// that file's `TestHost` has no hosted packet ingress.)
#[test]
fn checkpoint_refuses_a_forced_grant_after_a_future_window_op_report() {
    let mut rig = Rig::new("carrier-ckpt-future", InventoryMode::Mirror);
    let mut model = ClientModel::of(&rig, InventoryMode::Mirror);
    let i = rig.joiner.i;
    let on = rig.hs.server.players[i].inventory.auto_refill;
    let op = |op_seq: u32, events_applied: u32, digest: u32| protocol::WindowOpPacket { op_seq, op: protocol::WireWindowOp::SetAutoRefill { on }, digest, events_applied, touched: Vec::new(), claims: Vec::new(), client_ok: true };
    let future = rig.hs.server.players[i].window_events.last_number() + 50;
    let packet = op(1, future, model.digest(&rig.hs.server.registry));
    rig.joiner.client.send_to_server(&protocol::serialize_packet(protocol::PacketType::WindowOp, &packet));
    rig.hs.tick();
    let now = rig.hs.server.tick_counter;
    let seq = crate::window_events::queue(&mut rig.hs.server.players[i], crate::window_events::WindowEvent::Grant(ItemStack::new_block(block::STONE, 1)), now);
    assert!(seq < future, "the grant is numbered below the earlier report");
    crate::window_events::apply_overdue(&mut rig.hs.server.players[i], now + crate::window_events::EVENT_ACK_TIMEOUT_TICKS);
    assert_eq!(rig.hs.server.players[i].window_events.waiting(), 0, "the valve applied it to the server's copy");
    let _ = rig.hs.server.persist_authority();
    match rig.hs.server.checkpoint() {
        Err(crate::authority_checkpoint::CheckpointError::Unrestorable(why)) => assert!(why.contains("window events"), "{why}"),
        other => panic!("the client still owes the forced grant, got {:?}", other.map(|b| b.len())),
    }
    assert!(model.w.inv.add_item(ItemStack::new_block(block::STONE, 1)).is_none(), "the client applies the grant");
    let ack = op(2, seq, model.digest(&rig.hs.server.registry));
    rig.joiner.client.send_to_server(&protocol::serialize_packet(protocol::PacketType::WindowOp, &ack));
    rig.hs.tick();
    let _ = rig.hs.server.persist_authority();
    rig.hs.server.checkpoint().expect("once the client reports it, the seat checkpoints");
}

/// Note 22 contract (server side): the client's held refill change, flushed
/// at retirement BEFORE a press built in the same frame, is served first, so
/// the press's digest (which covers the setting) matches: `Done`.
#[test]
fn refill_change_ordered_before_a_press_in_one_frame_is_done() {
    let (mut rig, mut model) = Rig::opened("carrier-22-order", None);
    let on = !model.w.inv.auto_refill;
    model.w.inv.auto_refill = on;
    let op = protocol::WindowOpPacket { op_seq: 1, op: protocol::WireWindowOp::SetAutoRefill { on }, digest: model.digest(&rig.hs.server.registry), events_applied: rig.joiner.applied, touched: Vec::new(), claims: Vec::new(), client_ok: true };
    let press = rig.press(&model, PackOperation::Open);
    rig.joiner.client.send_to_server(&protocol::serialize_packet(protocol::PacketType::WindowOp, &op));
    let heard = rig.dispatch(&press);
    let opened = rig.deliver(&mut model, heard);
    assert_eq!((opened.fate, opened.note), (ActionFate::Accepted, PackNote::Done));
    assert_eq!(rig.hs.server.players[rig.joiner.i].inventory.auto_refill, on);
}

/// Codex diff review minor: `Superseded` on a live path, not only in the
/// matrix. A press built on a base before the join `Replace` is superseded
/// on the current life; Mirror installs nothing and the server's queued
/// canonical event is marked not installed, so neither copy moves.
#[test]
fn mirror_superseded_pack_keeps_client_only_items() {
    let (mut rig, mut model) = Rig::opened("carrier-20a-superseded", Some(ItemStack::new_block(block::STONE, 1)));
    drift_20a(&mut rig, &mut model);
    let session = rig.session();
    let mut press = rig.press(&model, PackOperation::Remove { incarnation: session.incarnation, revision: session.revision });
    press.action.events_applied = 0;
    let heard = rig.dispatch(&press);
    let superseded = rig.absorb(&mut model, heard).expect("the result");
    assert_eq!(superseded.fate, ActionFate::Superseded);
    assert_eq!(superseded.actor_respawns, rig.hs.server.players[rig.joiner.i].respawns, "the current life");
    assert!(rig.hs.server.players[rig.joiner.i].window_events.waiting_events()
        .any(|e| matches!(e, crate::window_events::WindowEvent::PackCanonical { installs: false, .. })), "the server marks it not installed");
    rig.apply(&superseded);
    assert_20a_kept(&rig, &model);
    assert!(!rig.hs.disconnected[rig.joiner.i]);
}
